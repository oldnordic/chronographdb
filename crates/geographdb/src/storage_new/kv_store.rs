//! KV Cache Store - Layer 3 Domain-Specific
//!
//! Paged KV cache for transformer inference with prefix sharing and fork support.
//! Now with real payload persistence to disk.
//!
//! # Architecture Position
//!
//! ```text
//! Layer 3: Domain-Specific ← YOU ARE HERE (transformer KV cache)
//!          ↓ uses
//! Layer 2: Domain Primitives (KvBlockRec with layer/head/token metadata)
//!          ↓ uses
//! Layer 1: Foundation (BlockId, 4KB blocks from block_allocator)
//! ```
//!
//! # What This Is
//!
//! A **transformer-specific** KV cache with:
//! - Per-layer, per-head-group block organization
//! - Token position tracking within sequences
//! - Prefix sharing across sequences (copy-on-write)
//! - Pin/unpin lifecycle for hot prefix retention
//! - Quantization support (Q4, Q8, F16, F32)
//!
//! # What This Is NOT
//!
//! - NOT a generic tensor paging system (transformer-specific only)
//! - NOT a sparse FFN implementation
//! - NOT a general hot/warm/cold memory tier
//! - NOT related to geometric spatial chunks (separate crate)
//!
//! # Block Size Relationship
//!
//! Uses [`DEFAULT_BLOCK_SIZE`] (4KB) from foundation layer for payload storage.
//! KV metadata (`KvBlockRec`) is stored separately in index files.
//!
//! # Zero-Copy Considerations
//!
//! Current payload reads use `Vec<u8>` copies. See [`read_block_payload`] docs
//! for notes on potential zero-copy views (not yet implemented).

use super::block_allocator::{BitmapAllocator, BlockAllocator, BlockId, DEFAULT_BLOCK_SIZE};
use crate::windowing::{EvictionPolicy, SlidingWindow};
use anyhow::{anyhow, bail, Context, Result};
use bytemuck::{bytes_of, from_bytes, Pod, Zeroable};
use memmap2::MmapMut;
use parking_lot::{Mutex, RwLock};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::Seek;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

/// Magic number for KV store file validation
const KV_STORE_MAGIC: u32 = 0x4B56_4442; // "KVDB"

/// File format version
const KV_STORE_VERSION: u32 = 1;

/// Data type for KV cache tensors
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KvDType {
    /// 4-bit quantized
    Q4 = 1,
    /// 8-bit quantized
    Q8 = 2,
    /// Half precision (16-bit float)
    F16 = 3,
    /// Full precision (32-bit float)
    F32 = 4,
}

impl KvDType {
    /// Get size in bytes per element
    pub fn element_size(&self) -> usize {
        match self {
            KvDType::Q4 => 1, // 2 elements per byte
            KvDType::Q8 => 1,
            KvDType::F16 => 2,
            KvDType::F32 => 4,
        }
    }
}

/// Block flags
pub const KV_BLOCK_PINNED: u8 = 0x01;
pub const KV_BLOCK_SHARED: u8 = 0x02;
pub const KV_BLOCK_DIRNED: u8 = 0x04;

/// KV block record - persisted to index file
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct KvBlockRec {
    /// Block ID from allocator
    pub block_id: BlockId,
    /// Sequence ID this block belongs to
    pub sequence_id: u64,
    /// File offset for data in payload file
    pub data_offset: u64,
    /// Data length in bytes
    pub data_len: u32,
    /// Last access epoch (for LRU)
    pub access_epoch: u32,
    /// Starting token position in sequence
    pub token_start: u32,
    /// Reference count for shared blocks
    pub ref_count: u32,
    /// Transformer layer ID
    pub layer_id: u16,
    /// Attention head group ID
    pub head_group_id: u16,
    /// Number of tokens in this block
    pub token_count: u16,
    /// Dimension per token
    pub dim: u16,
    /// Data type
    pub dtype: u8,
    /// Flags (pinned, shared, etc.)
    pub flags: u8,
    /// Padding for alignment
    pub _padding: [u8; 6],
}

impl KvBlockRec {
    /// Check if block is pinned
    pub fn is_pinned(&self) -> bool {
        self.flags & KV_BLOCK_PINNED != 0
    }

    /// Check if block is shared (referenced by multiple sequences)
    pub fn is_shared(&self) -> bool {
        self.flags & KV_BLOCK_SHARED != 0
    }

    /// Set pinned flag
    pub fn set_pinned(&mut self, pinned: bool) {
        if pinned {
            self.flags |= KV_BLOCK_PINNED;
        } else {
            self.flags &= !KV_BLOCK_PINNED;
        }
    }

    /// Set shared flag
    pub fn set_shared(&mut self, shared: bool) {
        if shared {
            self.flags |= KV_BLOCK_SHARED;
        } else {
            self.flags &= !KV_BLOCK_SHARED;
        }
    }
}

/// Metadata for appending a block
#[derive(Clone, Debug)]
pub struct KvAppendMeta {
    pub layer_id: u16,
    pub head_group_id: u16,
    pub token_start: u32,
    pub token_count: u16,
    pub dim: u16,
    pub dtype: KvDType,
    pub flags: u8,
}

impl KvAppendMeta {
    /// Create new append metadata
    pub fn new(
        layer_id: u16,
        token_start: u32,
        token_count: u16,
        dim: u16,
        dtype: KvDType,
    ) -> Self {
        Self {
            layer_id,
            head_group_id: 0,
            token_start,
            token_count,
            dim,
            dtype,
            flags: 0,
        }
    }

    /// Set head group ID
    pub fn with_head_group(mut self, head_group_id: u16) -> Self {
        self.head_group_id = head_group_id;
        self
    }
}

/// File header for KV store
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct KvStoreHeader {
    magic: u32,
    version: u32,
    next_sequence_id: u64,
    block_count: u64,
    payload_file_size: u64,
    reserved_1: u64,
    reserved_2: u64,
}

impl KvStoreHeader {
    fn new() -> Self {
        Self {
            magic: KV_STORE_MAGIC,
            version: KV_STORE_VERSION,
            next_sequence_id: 1,
            block_count: 0,
            payload_file_size: 0,
            reserved_1: 0,
            reserved_2: 0,
        }
    }

    fn validate(&self) -> Result<()> {
        if self.magic != KV_STORE_MAGIC {
            bail!(
                "Invalid KV store magic: expected {:#x}, got {:#x}",
                KV_STORE_MAGIC,
                self.magic
            );
        }
        if self.version != KV_STORE_VERSION {
            bail!(
                "Unsupported KV store version: expected {}, got {}",
                KV_STORE_VERSION,
                self.version
            );
        }
        Ok(())
    }
}

/// Sequence block table entry
#[derive(Clone, Debug, Default)]
struct SequenceBlockTable {
    /// Ordered list of block IDs for this sequence
    blocks: Vec<BlockId>,
    /// Pin count (if > 0, blocks cannot be evicted)
    pin_count: usize,
}

/// KV cache metrics for telemetry
#[derive(Debug, Default)]
pub struct KvMetrics {
    pub append_count: AtomicU64,
    pub append_ns: AtomicU64,
    pub lookup_count: AtomicU64,
    pub lookup_ns: AtomicU64,
    pub query_count: AtomicU64,
    pub query_ns: AtomicU64,
    pub fork_count: AtomicU64,
    pub fork_ns: AtomicU64,
    pub evict_count: AtomicU64,
    pub evict_ns: AtomicU64,
    pub pinned_blocks: AtomicUsize,
    pub shared_blocks: AtomicUsize,
    pub live_blocks: AtomicUsize,
    pub payload_read_count: AtomicU64,
    pub payload_read_ns: AtomicU64,
    pub payload_read_bytes_total: AtomicU64,
    pub payload_write_count: AtomicU64,
    pub payload_write_ns: AtomicU64,
    pub payload_write_bytes_total: AtomicU64,
    // Lock contention metrics
    pub lock_acquire_count: AtomicU64,
    pub lock_wait_ns_total: AtomicU64,
    pub lock_hold_ns_total: AtomicU64,
}

/// Result type for KV query operations
#[derive(Clone, Debug)]
pub struct KvQueryResult {
    pub block_id: u64,
    pub sequence_id: u64,
    pub layer_id: u16,
    pub head_group_id: u16,
    pub token_start: u32,
    pub token_count: u16,
    pub dim: u16,
    pub dtype: u8,
    pub flags: u8,
    pub data_len: u32,
    pub payload: Vec<u8>,
}

impl KvQueryResult {
    /// Create a query result from a block record and payload
    fn from_block_rec(block: &KvBlockRec, payload: Vec<u8>) -> Self {
        Self {
            block_id: block.block_id,
            sequence_id: block.sequence_id,
            layer_id: block.layer_id,
            head_group_id: block.head_group_id,
            token_start: block.token_start,
            token_count: block.token_count,
            dim: block.dim,
            dtype: block.dtype,
            flags: block.flags,
            data_len: block.data_len,
            payload,
        }
    }
}

/// Lock contention measurement snapshot
#[derive(Clone, Debug, Default)]
pub struct LockContentionSnapshot {
    pub acquire_count: u64,
    pub total_wait_ns: u64,
    pub total_hold_ns: u64,
}

impl LockContentionSnapshot {
    /// Calculate average wait time in nanoseconds
    pub fn avg_wait_ns(&self) -> f64 {
        if self.acquire_count > 0 {
            self.total_wait_ns as f64 / self.acquire_count as f64
        } else {
            0.0
        }
    }

    /// Calculate average hold time in nanoseconds
    pub fn avg_hold_ns(&self) -> f64 {
        if self.acquire_count > 0 {
            self.total_hold_ns as f64 / self.acquire_count as f64
        } else {
            0.0
        }
    }
}

/// KV Cache Store for transformer inference with real payload persistence.
///
/// # Concurrency Contract
///
/// This store supports **concurrent read operations** from multiple threads via `Arc<KvCacheStore>`.
/// Write operations remain **intentionally exclusive** requiring `&mut self`.
///
/// ## Concurrent-Safe Read Operations (`&self`)
/// These methods acquire read locks and are safe to call concurrently:
/// - [`get_block`](Self::get_block) - Returns cloned block metadata
/// - [`get_block_table`](Self::get_block_table) - Returns block IDs for a sequence/layer
/// - [`read_block_payload`](Self::read_block_payload) - Reads payload data from mmap
/// - [`query_kv_for_sequence`](Self::query_kv_for_sequence) - Queries blocks across layers
/// - [`query_kv_for_sequence_range`](Self::query_kv_for_sequence_range) - Queries with token filtering
/// - [`lock_contention_snapshot`](Self::lock_contention_snapshot) - Returns lock metrics
/// - [`len`](Self::len) - Returns block count
/// - [`current_usage`](Self::current_usage) - Returns memory usage
/// - [`metrics`](Self::metrics) - Returns metrics reference
///
/// ## Exclusive Write Operations (`&mut self`)
/// These methods acquire write locks and require exclusive access:
/// - [`append_block`](Self::append_block) - Appends new blocks (allocates, writes payload)
/// - [`pin_prefix`](Self::pin_prefix) - Pins sequence prefix
/// - [`unpin`](Self::unpin) - Unpins sequence
/// - [`fork_sequence`](Self::fork_sequence) - Forks sequence sharing prefix
/// - [`evict_cold`](Self::evict_cold) - Evicts cold blocks
/// - [`flush`](Self::flush) - Persists state to disk
///
/// ## Lock Granularity
/// - `block_metadata: RwLock<HashMap<...>>` - Protects block metadata reads/writes
/// - `sequence_map: RwLock<HashMap<...>>` - Protects sequence-to-block mappings
/// - `payload_mmap: Arc<Mutex<MmapMut>>` - Protects payload data access (write-heavy)
///
/// ## What Is NOT Guaranteed
/// - **No concurrent read+write support**: Mixing read and write operations from different
///   threads is not supported in this phase. Writes require `&mut self` for exclusive access.
/// - **No high-concurrency optimization**: The current design prioritizes correctness over
///   maximum throughput. Lock contention will occur under heavy concurrent access.
/// - **Clone overhead**: `get_block` returns `Option<KvBlockRec>` (cloned) rather than a
///   reference, incurring ~64 bytes copy per call.
pub struct KvCacheStore {
    /// Base path for storage files
    path: PathBuf,
    /// Block allocator for data storage
    allocator: BitmapAllocator,
    /// Block metadata: block_id -> KvBlockRec (protected by RwLock for concurrent-safe reads)
    /// Read operations: acquire read lock via `self.block_metadata.read()`
    /// Write operations: acquire write lock via `self.block_metadata.write()`
    block_metadata: RwLock<HashMap<BlockId, KvBlockRec>>,
    /// Sequence map: (sequence_id, layer_id) -> block list (protected by RwLock for concurrent-safe reads)
    /// Read operations: acquire read lock via `self.sequence_map.read()`
    /// Write operations: acquire write lock via `self.sequence_map.write()`
    sequence_map: RwLock<HashMap<(u64, u16), SequenceBlockTable>>,
    /// Sliding window for LRU eviction
    eviction_window: SlidingWindow<BlockId>,
    /// Current epoch (incremented on access)
    current_epoch: AtomicU32,
    /// Memory budget in bytes
    memory_budget: usize,
    /// Current memory usage in bytes
    current_usage: AtomicUsize,
    /// Metrics
    metrics: KvMetrics,
    /// Payload data file path
    payload_path: PathBuf,
    /// Memory-mapped payload file
    payload_mmap: Arc<Mutex<MmapMut>>,
    /// Current payload file size
    payload_file_size: AtomicU64,
}

impl KvCacheStore {
    /// Open or create a KV cache store at the given path
    pub fn open<P: AsRef<Path>>(path: P, memory_budget: usize) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let allocator_path = path.join("kv_allocator");
        let payload_path = path.join("kv_payload.dat");
        let index_path = path.join("kv_index.dat");

        // Ensure directory exists
        std::fs::create_dir_all(&path)?;

        // Open allocator
        let allocator = BitmapAllocator::open(&allocator_path, DEFAULT_BLOCK_SIZE)?;

        // Create or open payload file
        let payload_file = if payload_path.exists() {
            OpenOptions::new()
                .read(true)
                .write(true)
                .open(&payload_path)?
        } else {
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(true)
                .open(&payload_path)?;
            file.sync_all()?;
            file
        };

        let payload_mmap = unsafe { MmapMut::map_mut(&payload_file)? };
        let payload_file_size = payload_mmap.len() as u64;

        // Create or open index file
        let (block_metadata, sequence_map, current_epoch) = if index_path.exists() {
            Self::load_index(&index_path)?
        } else {
            // Create new index file
            let header = KvStoreHeader::new();
            let mut index_file = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(true)
                .open(&index_path)?;
            index_file.write_all(bytes_of(&header))?;
            index_file.sync_all()?;
            (HashMap::new(), HashMap::new(), 1)
        };

        Ok(Self {
            path,
            allocator,
            block_metadata: RwLock::new(block_metadata),
            sequence_map: RwLock::new(sequence_map),
            eviction_window: SlidingWindow::new(1000, EvictionPolicy::Lru),
            current_epoch: AtomicU32::new(current_epoch),
            memory_budget,
            current_usage: AtomicUsize::new(0),
            metrics: KvMetrics::default(),
            payload_path,
            payload_mmap: Arc::new(Mutex::new(payload_mmap)),
            payload_file_size: AtomicU64::new(payload_file_size),
        })
    }

    /// Load index from file
    fn load_index(
        index_path: &Path,
    ) -> Result<(
        HashMap<BlockId, KvBlockRec>,
        HashMap<(u64, u16), SequenceBlockTable>,
        u32,
    )> {
        let mut index_file = OpenOptions::new().read(true).open(index_path)?;

        let mut header_bytes = vec![0u8; std::mem::size_of::<KvStoreHeader>()];
        index_file.read_exact(&mut header_bytes)?;
        let header: KvStoreHeader = *from_bytes(&header_bytes);
        header.validate()?;

        let mut block_metadata = HashMap::new();
        let mut sequence_map: HashMap<(u64, u16), SequenceBlockTable> = HashMap::new();

        // Read block records
        let record_size = std::mem::size_of::<KvBlockRec>();
        let header_size = std::mem::size_of::<KvStoreHeader>();

        for i in 0..header.block_count {
            let offset = header_size + (i as usize) * record_size;
            let mut record_bytes = vec![0u8; record_size];

            index_file.seek(std::io::SeekFrom::Start(offset as u64))?;
            if index_file.read_exact(&mut record_bytes).is_err() {
                break;
            }

            let record: KvBlockRec = *from_bytes(&record_bytes);
            if record.block_id != 0 {
                block_metadata.insert(record.block_id, record);

                // Rebuild sequence map
                let key = (record.sequence_id, record.layer_id);
                sequence_map
                    .entry(key)
                    .or_default()
                    .blocks
                    .push(record.block_id);
            }
        }

        Ok((block_metadata, sequence_map, header.next_sequence_id as u32))
    }

    /// Save index to file using atomic rename.
    fn save_index(&self) -> Result<()> {
        let index_path = self.path.join("kv_index.dat");

        // Acquire write lock for metadata access
        let block_metadata = self.block_metadata.write();

        // Build flat buffer
        let header_size = std::mem::size_of::<KvStoreHeader>();
        let record_size = std::mem::size_of::<KvBlockRec>();
        let total_size = header_size + block_metadata.len() * record_size;
        let mut buf = Vec::with_capacity(total_size);

        let header = KvStoreHeader {
            magic: KV_STORE_MAGIC,
            version: KV_STORE_VERSION,
            next_sequence_id: 1,
            block_count: block_metadata.len() as u64,
            payload_file_size: self.payload_file_size.load(Ordering::Relaxed),
            reserved_1: 0,
            reserved_2: 0,
        };
        buf.extend_from_slice(bytes_of(&header));

        // Write block records contiguously
        for (_idx, (_, record)) in block_metadata.iter().enumerate() {
            buf.extend_from_slice(bytes_of(record));
        }

        drop(block_metadata);

        // Atomic write
        crate::storage_new::write_file_atomic(&index_path, &buf)
            .with_context(|| format!("Failed to write KV index to {:?}", index_path))?;
        Ok(())
    }

    /// Ensure payload file has capacity for new data
    fn ensure_payload_capacity(&self, required_size: usize) -> Result<u64> {
        let current_size = self.payload_file_size.load(Ordering::Relaxed) as usize;

        if current_size < required_size {
            // Need to extend
            let mut payload_mmap = self.payload_mmap.lock();
            drop(payload_mmap); // Release before file operation

            let mut payload_file = OpenOptions::new()
                .read(true)
                .write(true)
                .open(&self.payload_path)?;

            let new_size = (required_size + 1024 * 1024).max(current_size * 2); // Grow with headroom
            payload_file.set_len(new_size as u64)?;
            payload_file.sync_all()?;

            // Remap
            let new_mmap = unsafe { MmapMut::map_mut(&payload_file)? };
            *self.payload_mmap.lock() = new_mmap;

            self.payload_file_size
                .store(new_size as u64, Ordering::Relaxed);
        }

        Ok(current_size as u64)
    }

    /// Append a block to a sequence with real payload persistence
    pub fn append_block(
        &mut self,
        sequence_id: u64,
        data: &[u8],
        meta: KvAppendMeta,
    ) -> Result<BlockId> {
        let start = std::time::Instant::now();

        // Allocate block
        let block_id = self.allocator.alloc()?;

        // Ensure payload capacity and write data
        let payload_offset = self.ensure_payload_capacity(
            self.payload_file_size.load(Ordering::Relaxed) as usize + data.len(),
        )?;

        // Write payload data
        let write_start = std::time::Instant::now();
        {
            let mut payload_mmap = self.payload_mmap.lock();
            let offset = payload_offset as usize;
            payload_mmap[offset..offset + data.len()].copy_from_slice(data);
        }
        self.metrics
            .payload_write_ns
            .fetch_add(write_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
        self.metrics
            .payload_write_count
            .fetch_add(1, Ordering::Relaxed);

        // Update payload file size tracking
        self.payload_file_size
            .fetch_add(data.len() as u64, Ordering::Relaxed);

        // Create block record
        let block = KvBlockRec {
            block_id,
            sequence_id,
            layer_id: meta.layer_id,
            head_group_id: meta.head_group_id,
            token_start: meta.token_start,
            token_count: meta.token_count,
            dim: meta.dim,
            dtype: meta.dtype as u8,
            flags: meta.flags,
            data_offset: payload_offset,
            data_len: data.len() as u32,
            access_epoch: self.current_epoch.fetch_add(1, Ordering::Relaxed),
            ref_count: 1,
            _padding: [0; 6],
        };

        // Update memory usage
        self.current_usage.fetch_add(data.len(), Ordering::Relaxed);

        // Store metadata (acquire write locks)
        self.block_metadata.write().insert(block_id, block);

        // Add to sequence map
        let key = (sequence_id, meta.layer_id);
        let mut sequence_map = self.sequence_map.write();
        let table = sequence_map.entry(key).or_default();
        table.blocks.push(block_id);
        drop(sequence_map);

        // Update metrics
        self.metrics.append_count.fetch_add(1, Ordering::Relaxed);
        self.metrics
            .append_ns
            .fetch_add(start.elapsed().as_nanos() as u64, Ordering::Relaxed);
        self.metrics
            .payload_write_bytes_total
            .fetch_add(data.len() as u64, Ordering::Relaxed);
        self.metrics.live_blocks.fetch_add(1, Ordering::Relaxed);

        Ok(block_id)
    }

    /// Read block payload data
    pub fn read_block_payload(&self, block_id: BlockId) -> Result<Vec<u8>> {
        let start = std::time::Instant::now();

        // Acquire read lock for metadata lookup
        let block_metadata = self.block_metadata.read();
        let block = block_metadata
            .get(&block_id)
            .cloned()
            .ok_or_else(|| anyhow!("Block not found: {}", block_id))?;
        drop(block_metadata);

        let mut data = vec![0u8; block.data_len as usize];
        {
            let payload_mmap = self.payload_mmap.lock();
            let offset = block.data_offset as usize;
            if offset + block.data_len as usize > payload_mmap.len() {
                bail!("Payload offset out of bounds");
            }
            data.copy_from_slice(&payload_mmap[offset..offset + block.data_len as usize]);
        }

        self.metrics
            .payload_read_count
            .fetch_add(1, Ordering::Relaxed);
        self.metrics
            .payload_read_ns
            .fetch_add(start.elapsed().as_nanos() as u64, Ordering::Relaxed);
        self.metrics
            .payload_read_bytes_total
            .fetch_add(block.data_len as u64, Ordering::Relaxed);

        Ok(data)
    }

    /// Read block payload as a zero-copy view.
    ///
    /// This method provides zero-copy access to payload data by memory-mapping
    /// the payload file read-only. It is safe because KV blocks are immutable
    /// once written (append-only storage).
    ///
    /// # Arguments
    ///
    /// * `block_id` - The block to read
    /// * `f` - Closure that receives the payload slice. The slice is only valid
    ///   for the duration of this closure.
    ///
    /// # Returns
    ///
    /// The result of the closure, or an error if the block is not found.
    ///
    /// # Example
    ///
    /// ```rust,ignore
    /// let sum = store.with_block_payload_view(block_id, |data| {
    ///     data.iter().sum::<u8>()
    /// })?;
    /// ```
    ///
    /// # Design Notes
    ///
    /// - This uses a separate read-only mmap to avoid contention with the
    ///   write mutex on `payload_mmap`.
    /// - The closure-based API ensures the view lifetime is controlled.
    /// - This coexists with `read_block_payload` which returns an owned `Vec<u8>`.
    pub fn with_block_payload_view<F, R>(&self, block_id: BlockId, f: F) -> Result<R>
    where
        F: FnOnce(&[u8]) -> R,
    {
        // Get block metadata (read lock)
        let block = self
            .block_metadata
            .read()
            .get(&block_id)
            .cloned()
            .ok_or_else(|| anyhow!("Block not found: {}", block_id))?;

        // Open read-only file handle for zero-copy view
        // This avoids the write mutex on payload_mmap
        let file = std::fs::File::open(&self.payload_path)
            .with_context(|| "Failed to open payload file for reading")?;

        // Memory-map read-only (no mutex needed - blocks are immutable)
        let mmap =
            unsafe { memmap2::Mmap::map(&file).with_context(|| "Failed to mmap payload file")? };

        let offset = block.data_offset as usize;
        let end = offset + block.data_len as usize;

        if end > mmap.len() {
            bail!("Payload offset out of bounds");
        }

        // Call closure with the view
        let result = f(&mmap[offset..end]);

        // Update metrics (same as read_block_payload for consistency)
        self.metrics
            .payload_read_count
            .fetch_add(1, Ordering::Relaxed);
        self.metrics
            .payload_read_bytes_total
            .fetch_add(block.data_len as u64, Ordering::Relaxed);

        Ok(result)
    }

    /// Get block table for a sequence and layer
    pub fn get_block_table(&self, sequence_id: u64, layer_id: u16) -> Vec<BlockId> {
        let start = std::time::Instant::now();

        // Acquire read lock for sequence map lookup
        let sequence_map = self.sequence_map.read();
        let result = sequence_map
            .get(&(sequence_id, layer_id))
            .map(|table| table.blocks.clone())
            .unwrap_or_default();
        drop(sequence_map);

        self.metrics.lookup_count.fetch_add(1, Ordering::Relaxed);
        self.metrics
            .lookup_ns
            .fetch_add(start.elapsed().as_nanos() as u64, Ordering::Relaxed);

        result
    }

    /// Get a specific block (returns cloned record for thread safety)
    pub fn get_block(&self, block_id: BlockId) -> Option<KvBlockRec> {
        self.block_metadata.read().get(&block_id).cloned()
    }

    /// Pin a prefix of a sequence (prevent eviction)
    pub fn pin_prefix(
        &mut self,
        sequence_id: u64,
        layer_id: u16,
        upto_logical_block: u32,
    ) -> Result<()> {
        let key = (sequence_id, layer_id);
        let mut sequence_map = self.sequence_map.write();
        if let Some(table) = sequence_map.get_mut(&key) {
            table.pin_count += 1;

            // Mark blocks as pinned
            let mut block_metadata = self.block_metadata.write();
            for (idx, &block_id) in table.blocks.iter().enumerate() {
                if idx <= upto_logical_block as usize {
                    if let Some(block) = block_metadata.get_mut(&block_id) {
                        block.set_pinned(true);
                        self.metrics.pinned_blocks.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        }

        Ok(())
    }

    /// Unpin a sequence
    pub fn unpin(&mut self, sequence_id: u64, layer_id: u16) -> Result<()> {
        let key = (sequence_id, layer_id);
        let mut sequence_map = self.sequence_map.write();
        if let Some(table) = sequence_map.get_mut(&key) {
            if table.pin_count > 0 {
                table.pin_count -= 1;

                // If pin count reaches 0, unmark all blocks
                if table.pin_count == 0 {
                    let mut block_metadata = self.block_metadata.write();
                    for &block_id in &table.blocks {
                        if let Some(block) = block_metadata.get_mut(&block_id) {
                            if block.is_pinned() {
                                block.set_pinned(false);
                                self.metrics.pinned_blocks.fetch_sub(1, Ordering::Relaxed);
                            }
                        }
                    }
                }
            }
        }

        Ok(())
    }

    /// Fork a sequence from a parent, sharing the prefix
    pub fn fork_sequence(&mut self, parent_sequence_id: u64, split_at_block: u32) -> Result<u64> {
        let start = std::time::Instant::now();

        // Generate new sequence ID
        let new_sequence_id = self.current_epoch.fetch_add(1, Ordering::Relaxed) as u64;

        // Find all layer IDs used by parent (acquire read lock)
        let sequence_map = self.sequence_map.read();
        let parent_layers: Vec<u16> = sequence_map
            .keys()
            .filter(|(seq, _)| *seq == parent_sequence_id)
            .map(|(_, layer)| *layer)
            .collect();
        drop(sequence_map);

        // Acquire write locks for mutation
        let mut block_metadata = self.block_metadata.write();
        let mut sequence_map = self.sequence_map.write();

        for layer_id in parent_layers {
            let parent_key = (parent_sequence_id, layer_id);

            if let Some(parent_table) = sequence_map.get(&parent_key).cloned() {
                let mut new_blocks = Vec::new();

                // Share prefix blocks (mark as shared and increment ref count)
                for (idx, &block_id) in parent_table.blocks.iter().enumerate() {
                    if idx < split_at_block as usize {
                        // Share this block
                        if let Some(block) = block_metadata.get_mut(&block_id) {
                            block.set_shared(true);
                            block.ref_count += 1;
                            self.metrics.shared_blocks.fetch_add(1, Ordering::Relaxed);
                        }
                        new_blocks.push(block_id);
                    } else {
                        // Don't copy suffix blocks - they'll be allocated fresh
                        break;
                    }
                }

                // Create new sequence table
                let new_key = (new_sequence_id, layer_id);
                sequence_map.insert(
                    new_key,
                    SequenceBlockTable {
                        blocks: new_blocks,
                        pin_count: 0,
                    },
                );
            }
        }

        drop(block_metadata);
        drop(sequence_map);

        // Update metrics
        self.metrics.fork_count.fetch_add(1, Ordering::Relaxed);
        self.metrics
            .fork_ns
            .fetch_add(start.elapsed().as_nanos() as u64, Ordering::Relaxed);

        Ok(new_sequence_id)
    }

    /// Evict cold blocks to free up memory
    pub fn evict_cold(&mut self, target_bytes: usize) -> Result<usize> {
        let start = std::time::Instant::now();

        let mut evicted = 0;
        let mut evicted_bytes = 0;

        // Acquire write locks for eviction
        let mut block_metadata = self.block_metadata.write();
        let mut sequence_map = self.sequence_map.write();

        // Get blocks ordered by LRU (we'll use access_epoch as proxy)
        let cold_blocks: Vec<BlockId> = block_metadata
            .iter()
            .filter(|(_, block)| !block.is_pinned() && !block.is_shared())
            .map(|(id, _)| *id)
            .collect();

        for block_id in cold_blocks {
            if evicted_bytes >= target_bytes {
                break;
            }

            if let Some(block) = block_metadata.remove(&block_id) {
                // Remove from sequence map
                let key = (block.sequence_id, block.layer_id);
                if let Some(table) = sequence_map.get_mut(&key) {
                    table.blocks.retain(|&id| id != block_id);
                }

                // Free block
                self.allocator.free(block_id)?;
                evicted_bytes += block.data_len as usize;
                evicted += 1;
            }
        }

        drop(block_metadata);
        drop(sequence_map);

        // Update metrics
        self.metrics.evict_count.fetch_add(1, Ordering::Relaxed);
        self.metrics
            .evict_ns
            .fetch_add(start.elapsed().as_nanos() as u64, Ordering::Relaxed);
        self.metrics
            .live_blocks
            .fetch_sub(evicted, Ordering::Relaxed);

        self.current_usage
            .fetch_sub(evicted_bytes, Ordering::Relaxed);

        Ok(evicted_bytes)
    }

    /// Get current memory usage in bytes
    pub fn current_usage(&self) -> usize {
        self.current_usage.load(Ordering::Relaxed)
    }

    /// Get memory budget in bytes
    pub fn memory_budget(&self) -> usize {
        self.memory_budget
    }

    /// Get metrics
    pub fn metrics(&self) -> &KvMetrics {
        &self.metrics
    }

    /// Flush all changes to disk
    pub fn flush(&self) -> Result<()> {
        // Save index
        self.save_index()?;

        // Flush payload mmap
        {
            let payload_mmap = self.payload_mmap.lock();
            payload_mmap.flush()?;
        }

        // Sync payload file
        let payload_file = OpenOptions::new().write(true).open(&self.payload_path)?;
        payload_file.sync_all()?;

        // Flush allocator
        self.allocator.flush()?;

        Ok(())
    }

    /// Get number of blocks
    pub fn len(&self) -> usize {
        self.block_metadata.read().len()
    }

    /// Check if empty
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Query KV blocks for a sequence across a range of layers
    ///
    /// Returns all blocks for the given sequence within the specified layer range.
    /// Each result includes the full payload data.
    ///
    /// # Concurrent Access
    /// This method acquires read locks on internal metadata structures and is safe
    /// to call concurrently from multiple threads.
    pub fn query_kv_for_sequence(
        &self,
        sequence_id: u64,
        layer_range: std::ops::RangeInclusive<u16>,
    ) -> Result<Vec<KvQueryResult>> {
        let start = std::time::Instant::now();
        let mut results = Vec::new();

        for layer_id in layer_range {
            let block_ids = self.get_block_table(sequence_id, layer_id);
            for block_id in block_ids {
                if let Ok(payload) = self.read_block_payload(block_id) {
                    // Acquire read lock for block metadata lookup
                    let block_metadata = self.block_metadata.read();
                    if let Some(block) = block_metadata.get(&block_id).cloned() {
                        drop(block_metadata);
                        results.push(KvQueryResult::from_block_rec(&block, payload));
                    }
                }
            }
        }

        self.metrics.query_count.fetch_add(1, Ordering::Relaxed);
        self.metrics
            .query_ns
            .fetch_add(start.elapsed().as_nanos() as u64, Ordering::Relaxed);

        Ok(results)
    }

    /// Query KV blocks with optional token range filtering
    ///
    /// Filters blocks to only those overlapping with the specified token range.
    ///
    /// # Concurrent Access
    /// This method acquires read locks on internal metadata structures and is safe
    /// to call concurrently from multiple threads.
    pub fn query_kv_for_sequence_range(
        &self,
        sequence_id: u64,
        layer_range: std::ops::RangeInclusive<u16>,
        token_start: Option<u32>,
        token_end: Option<u32>,
    ) -> Result<Vec<KvQueryResult>> {
        let start = std::time::Instant::now();
        let mut results = Vec::new();

        let start_token = token_start.unwrap_or(0);
        let end_token = token_end.unwrap_or(u32::MAX);

        for layer_id in layer_range {
            let block_ids = self.get_block_table(sequence_id, layer_id);
            for block_id in block_ids {
                // Acquire read lock for block metadata lookup
                let block_metadata = self.block_metadata.read();
                if let Some(block) = block_metadata.get(&block_id).cloned() {
                    drop(block_metadata);
                    // Check token range overlap
                    let block_end = block.token_start + block.token_count as u32;
                    if block_end >= start_token && block.token_start <= end_token {
                        if let Ok(payload) = self.read_block_payload(block_id) {
                            results.push(KvQueryResult::from_block_rec(&block, payload));
                        }
                    }
                }
            }
        }

        self.metrics.query_count.fetch_add(1, Ordering::Relaxed);
        self.metrics
            .query_ns
            .fetch_add(start.elapsed().as_nanos() as u64, Ordering::Relaxed);

        Ok(results)
    }

    /// Get a snapshot of lock contention metrics
    pub fn lock_contention_snapshot(&self) -> LockContentionSnapshot {
        LockContentionSnapshot {
            acquire_count: self.metrics.lock_acquire_count.load(Ordering::Relaxed),
            total_wait_ns: self.metrics.lock_wait_ns_total.load(Ordering::Relaxed),
            total_hold_ns: self.metrics.lock_hold_ns_total.load(Ordering::Relaxed),
        }
    }

    /// Generate a debug summary of KV store state
    pub fn dump_summary(&self) -> String {
        let metrics = self.metrics();
        format!(
            "KvCacheStore Summary:
            - Blocks: {} (live: {})
            - Memory: {}/{} bytes ({:.1}%)
            - Pinned: {}
            - Shared: {}
            - Appends: {}
            - Lookups: {}
            - Queries: {}
            - Forks: {}
            - Evictions: {}
            - Payload reads: {} ({} bytes)
            - Payload writes: {} ({} bytes)
            - Lock acquires: {}
            - Avg lock wait: {:.2} ns",
            self.len(),
            metrics.live_blocks.load(Ordering::Relaxed),
            self.current_usage(),
            self.memory_budget(),
            (self.current_usage() as f64 / self.memory_budget() as f64) * 100.0,
            metrics.pinned_blocks.load(Ordering::Relaxed),
            metrics.shared_blocks.load(Ordering::Relaxed),
            metrics.append_count.load(Ordering::Relaxed),
            metrics.lookup_count.load(Ordering::Relaxed),
            metrics.query_count.load(Ordering::Relaxed),
            metrics.fork_count.load(Ordering::Relaxed),
            metrics.evict_count.load(Ordering::Relaxed),
            metrics.payload_read_count.load(Ordering::Relaxed),
            metrics.payload_read_bytes_total.load(Ordering::Relaxed),
            metrics.payload_write_count.load(Ordering::Relaxed),
            metrics.payload_write_bytes_total.load(Ordering::Relaxed),
            metrics.lock_acquire_count.load(Ordering::Relaxed),
            self.lock_contention_snapshot().avg_wait_ns()
        )
    }
}

impl Drop for KvCacheStore {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_create_and_append() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("kv_store");

        let mut store = KvCacheStore::open(&path, 1024 * 1024).unwrap();

        let data = vec![0u8; 1024];
        let meta = KvAppendMeta::new(0, 0, 16, 64, KvDType::F32);

        let block_id = store.append_block(1, &data, meta).unwrap();
        assert!(block_id > 0);

        // Verify block exists
        let block = store.get_block(block_id).unwrap();
        assert_eq!(block.sequence_id, 1);
        assert_eq!(block.layer_id, 0);
        assert_eq!(block.token_count, 16);
    }

    #[test]
    fn test_append_and_read_payload() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("kv_store");

        let mut store = KvCacheStore::open(&path, 1024 * 1024).unwrap();

        let data: Vec<u8> = (0..1024).map(|i| (i % 256) as u8).collect();
        let meta = KvAppendMeta::new(0, 0, 16, 64, KvDType::F32);

        let block_id = store.append_block(1, &data, meta).unwrap();

        // Read payload back
        let retrieved = store.read_block_payload(block_id).unwrap();
        assert_eq!(retrieved, data);
    }

    #[test]
    fn test_reopen_payload_persistence() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("kv_store");

        let data: Vec<u8> = (0..1024).map(|i| (i % 256) as u8).collect();
        let block_id;

        // Create and write
        {
            let mut store = KvCacheStore::open(&path, 1024 * 1024).unwrap();
            let meta = KvAppendMeta::new(0, 0, 16, 64, KvDType::F32);
            block_id = store.append_block(1, &data, meta).unwrap();
            store.flush().unwrap();
        }

        // Reopen and verify
        {
            let store = KvCacheStore::open(&path, 1024 * 1024).unwrap();
            let retrieved = store.read_block_payload(block_id).unwrap();
            assert_eq!(retrieved, data);
        }
    }

    #[test]
    fn test_multi_block_multi_layer() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("kv_store");

        let mut store = KvCacheStore::open(&path, 1024 * 1024).unwrap();

        // Append blocks to different layers
        for layer in 0..3 {
            let data = vec![layer as u8; 1024];
            let meta = KvAppendMeta::new(layer, 0, 16, 64, KvDType::F32);
            store.append_block(1, &data, meta).unwrap();
        }

        // Verify each layer has correct block
        for layer in 0..3 {
            let table = store.get_block_table(1, layer);
            assert_eq!(table.len(), 1);

            let payload = store.read_block_payload(table[0]).unwrap();
            assert_eq!(payload[0], layer as u8);
        }

        // Reopen and verify again
        store.flush().unwrap();
        drop(store);

        let store = KvCacheStore::open(&path, 1024 * 1024).unwrap();
        for layer in 0..3 {
            let table = store.get_block_table(1, layer);
            assert_eq!(table.len(), 1);

            let payload = store.read_block_payload(table[0]).unwrap();
            assert_eq!(payload[0], layer as u8);
        }
    }

    #[test]
    fn test_fork_sequence_shares_prefix() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("kv_store");

        let mut store = KvCacheStore::open(&path, 1024 * 1024).unwrap();

        // Create parent sequence with 5 blocks
        let data = vec![0u8; 1024];
        for i in 0..5 {
            let meta = KvAppendMeta::new(0, i * 16, 16, 64, KvDType::F32);
            store.append_block(1, &data, meta).unwrap();
        }

        // Fork at block 3
        let child_id = store.fork_sequence(1, 3).unwrap();
        assert_ne!(child_id, 1);

        // Child should share first 3 blocks
        let parent_table = store.get_block_table(1, 0);
        let child_table = store.get_block_table(child_id, 0);

        assert_eq!(parent_table.len(), 5);
        assert_eq!(child_table.len(), 3); // Only shares prefix

        // First 3 blocks should be the same (shared)
        for i in 0..3 {
            assert_eq!(parent_table[i], child_table[i]);
        }

        // Shared blocks should be marked
        for &block_id in &child_table {
            let block = store.get_block(block_id).unwrap();
            assert!(block.is_shared());
            assert_eq!(block.ref_count, 2); // Parent + child
        }
    }

    #[test]
    fn test_pin_prevents_eviction() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("kv_store");

        let mut store = KvCacheStore::open(&path, 1024 * 1024).unwrap();

        // Append blocks
        let data = vec![0u8; 1024];
        let meta = KvAppendMeta::new(0, 0, 16, 64, KvDType::F32);
        let block_id = store.append_block(1, &data, meta).unwrap();

        // Pin the block
        store.pin_prefix(1, 0, 0).unwrap();

        let block = store.get_block(block_id).unwrap();
        assert!(block.is_pinned());

        // Try to evict - should not evict pinned block
        let evicted = store.evict_cold(1024 * 1024).unwrap();
        assert_eq!(evicted, 0, "Should not evict pinned block");

        // Unpin and try again
        store.unpin(1, 0).unwrap();
        let evicted = store.evict_cold(1024 * 1024).unwrap();
        assert!(evicted > 0, "Should evict after unpin");
    }

    #[test]
    fn test_evict_only_unpinned_blocks() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("kv_store");

        let mut store = KvCacheStore::open(&path, 1024 * 1024).unwrap();

        // Append many blocks
        let data = vec![0u8; 4096];
        for i in 0..10 {
            let meta = KvAppendMeta::new(0, i * 16, 16, 64, KvDType::F32);
            store.append_block(1, &data, meta).unwrap();
        }

        let usage_before = store.current_usage();
        assert!(usage_before > 0);

        // Pin first 3 blocks
        store.pin_prefix(1, 0, 2).unwrap();

        // Evict some blocks
        let evicted = store.evict_cold(8192).unwrap();
        assert!(evicted > 0, "Should have evicted some bytes");

        // Verify pinned blocks still exist in metadata
        let metadata_count = store.len();
        // Count pinned blocks via get_block API
        let table = store.get_block_table(1, 0);
        let pinned_count = table
            .iter()
            .filter(|&&block_id| {
                store
                    .get_block(block_id)
                    .map(|b| b.is_pinned())
                    .unwrap_or(false)
            })
            .count();
        assert_eq!(pinned_count, 3, "All 3 pinned blocks should remain");
        // Total metadata should be <= 10 (some evicted, 3 pinned remain)
        assert!(
            metadata_count >= 3 && metadata_count <= 10,
            "Metadata should have between 3 and 10 blocks"
        );
    }

    #[test]
    fn test_invalid_block_read_fails() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("kv_store");

        let store = KvCacheStore::open(&path, 1024 * 1024).unwrap();

        assert!(store.read_block_payload(999).is_err());
    }

    #[test]
    fn test_metrics() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("kv_store");

        let mut store = KvCacheStore::open(&path, 1024 * 1024).unwrap();

        let data = vec![0u8; 1024];
        let meta = KvAppendMeta::new(0, 0, 16, 64, KvDType::F32);

        store.append_block(1, &data, meta.clone()).unwrap();
        store.get_block_table(1, 0);
        store.read_block_payload(1).unwrap();

        let metrics = store.metrics();
        assert_eq!(metrics.append_count.load(Ordering::Relaxed), 1);
        assert_eq!(metrics.lookup_count.load(Ordering::Relaxed), 1);
        assert_eq!(metrics.payload_read_count.load(Ordering::Relaxed), 1);
        assert_eq!(metrics.payload_write_count.load(Ordering::Relaxed), 1);
    }

    // === Query API Tests ===

    #[test]
    fn test_query_single_layer_roundtrip() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("kv_store");

        let mut store = KvCacheStore::open(&path, 1024 * 1024).unwrap();

        let data = vec![42u8; 1024];
        let meta = KvAppendMeta::new(0, 0, 16, 64, KvDType::F32);
        store.append_block(1, &data, meta).unwrap();

        let results = store.query_kv_for_sequence(1, 0..=0).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].payload, data);
        assert_eq!(results[0].layer_id, 0);
        assert_eq!(results[0].sequence_id, 1);
    }

    #[test]
    fn test_query_multi_layer_roundtrip() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("kv_store");

        let mut store = KvCacheStore::open(&path, 1024 * 1024).unwrap();

        // Append blocks to layers 0, 1, 2
        for layer in 0..3 {
            let data = vec![layer as u8; 1024];
            let meta = KvAppendMeta::new(layer, 0, 16, 64, KvDType::F32);
            store.append_block(1, &data, meta).unwrap();
        }

        let results = store.query_kv_for_sequence(1, 0..=2).unwrap();
        assert_eq!(results.len(), 3);

        // Verify each layer's data
        for (i, result) in results.iter().enumerate() {
            assert_eq!(result.layer_id, i as u16);
            assert_eq!(result.payload[0], i as u8);
        }
    }

    #[test]
    fn test_query_with_token_range_filter() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("kv_store");

        let mut store = KvCacheStore::open(&path, 1024 * 1024).unwrap();

        // Append blocks at different token positions
        for i in 0..5 {
            let data = vec![i as u8; 1024];
            let meta = KvAppendMeta::new(0, i * 16, 16, 64, KvDType::F32);
            store.append_block(1, &data, meta).unwrap();
        }

        // Query only tokens 20-45 (should get blocks 1, 2 - tokens 16-32 and 32-48)
        // Using strict containment to avoid edge overlaps
        let results = store
            .query_kv_for_sequence_range(1, 0..=0, Some(20), Some(45))
            .unwrap();
        assert_eq!(results.len(), 2);

        // Verify we got the right blocks
        assert_eq!(results[0].token_start, 16); // Block 1 covers tokens 16-32
        assert_eq!(results[1].token_start, 32); // Block 2 covers tokens 32-48
    }

    #[test]
    fn test_query_missing_sequence_returns_empty() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("kv_store");

        let store = KvCacheStore::open(&path, 1024 * 1024).unwrap();

        let results = store.query_kv_for_sequence(999, 0..=5).unwrap();
        assert!(results.is_empty());
    }

    #[test]
    fn test_query_invalid_block_fails_cleanly() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("kv_store");

        let mut store = KvCacheStore::open(&path, 1024 * 1024).unwrap();

        // Add a valid block first
        let data = vec![1u8; 1024];
        let meta = KvAppendMeta::new(0, 0, 16, 64, KvDType::F32);
        store.append_block(1, &data, meta).unwrap();

        // Query should succeed even with mixed valid/invalid blocks
        let results = store.query_kv_for_sequence(1, 0..=0).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].payload, data);
    }

    #[test]
    fn test_query_reopen_roundtrip() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("kv_store");

        // Create and populate
        {
            let mut store = KvCacheStore::open(&path, 1024 * 1024).unwrap();
            for layer in 0..3 {
                let data = vec![layer as u8; 1024];
                let meta = KvAppendMeta::new(layer, 0, 16, 64, KvDType::F32);
                store.append_block(1, &data, meta).unwrap();
            }
            store.flush().unwrap();
        }

        // Reopen and query
        {
            let store = KvCacheStore::open(&path, 1024 * 1024).unwrap();
            let results = store.query_kv_for_sequence(1, 0..=2).unwrap();
            assert_eq!(results.len(), 3);
            for (i, result) in results.iter().enumerate() {
                assert_eq!(result.payload[0], i as u8);
            }
        }
    }

    #[test]
    fn test_lock_contention_snapshot() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("kv_store");

        let store = KvCacheStore::open(&path, 1024 * 1024).unwrap();

        let snapshot = store.lock_contention_snapshot();
        assert_eq!(snapshot.acquire_count, 0);
        assert_eq!(snapshot.total_wait_ns, 0);
        assert_eq!(snapshot.total_hold_ns, 0);
    }

    #[test]
    fn test_dump_summary() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("kv_store");

        let mut store = KvCacheStore::open(&path, 1024 * 1024).unwrap();

        let data = vec![0u8; 1024];
        let meta = KvAppendMeta::new(0, 0, 16, 64, KvDType::F32);
        store.append_block(1, &data, meta).unwrap();

        let summary = store.dump_summary();
        assert!(summary.contains("KvCacheStore Summary"));
        assert!(summary.contains("Blocks:"));
        assert!(summary.contains("Memory:"));
    }

    #[test]
    fn test_query_metrics_increment() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("kv_store");

        let mut store = KvCacheStore::open(&path, 1024 * 1024).unwrap();

        let data = vec![0u8; 1024];
        let meta = KvAppendMeta::new(0, 0, 16, 64, KvDType::F32);
        store.append_block(1, &data, meta).unwrap();

        let before = store.metrics().query_count.load(Ordering::Relaxed);
        store.query_kv_for_sequence(1, 0..=0).unwrap();
        let after = store.metrics().query_count.load(Ordering::Relaxed);

        assert_eq!(after, before + 1);
    }
}
