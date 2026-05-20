//! Blob Store - Layer 3 Domain-Specific
//!
//! Content-addressed blob storage for text/docs/source/properties.
//! Uses hash-based deduplication with optional ZSTD compression for text.
//!
//! # Architecture Position
//!
//! ```text
//! Layer 3: Domain-Specific ← YOU ARE HERE (content-addressed blob storage)
//!          ↓ uses
//! Layer 2: Domain Primitives (BlobRec with SHA-256 hash, compression flags)
//!          ↓ uses
//! Layer 1: Foundation (BlockId, 4KB blocks from block_allocator)
//! ```
//!
//! # What This Is
//!
//! A **variable-size, content-addressed** storage system for:
//! - Text documents, source code, properties
//! - SHA-256 content deduplication
//! - Optional ZSTD compression for text
//! - Reference-counted garbage collection
//!
//! # What This Is NOT
//!
//! - NOT a paged system like KV cache (stores whole values, not fixed pages)
//! - NOT a geometric spatial system (separate crate)
//! - NOT a general block allocator foundation (uses Layer 1, doesn't define it)
//! - NOT related to transformer KV caching
//!
//! # Block Size Relationship
//!
//! Internally uses [`DEFAULT_BLOCK_SIZE`] (4KB) from foundation layer for
//! payload storage, but this is an implementation detail. Consumers see
//! variable-size blob storage, not fixed-size blocks.
//!
//! # Concurrency
//!
//! `BlobStore` is `Send + Sync` and supports concurrent operations:
//! - `store()` - Serialized via `data_write_lock` to prevent offset allocation races
//! - `get()` - Read-only, concurrent safe
//! - `retain()/release()` - Serialized via `record_cache` lock
//!
//! The `data_write_lock` ensures that offset allocation, file extension, and data
//! write are atomic relative to each other, preventing the "compute offset → drop
//! lock → write" race pattern.

use anyhow::{anyhow, bail, Context, Result};
use bytemuck::{bytes_of, from_bytes, Pod, Zeroable};
use memmap2::MmapMut;
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Magic number for blob store file validation
const BLOB_STORE_MAGIC: u32 = 0x424C_4F42; // "BLOB"

/// File format version
const BLOB_STORE_VERSION: u32 = 1;

/// Compression threshold: only compress if data is larger than this
const COMPRESSION_THRESHOLD: usize = 256;

/// Manifest filename for fast index restoration
const MANIFEST_FILENAME: &str = "blob_store_manifest.bin";

/// Manifest for BlobStore HashMap indexes persistence.
/// Eliminates O(N) hash_index and record_cache rebuilding on startup.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BlobStoreManifest {
    /// Format version for backward compatibility
    pub version: u32,
    /// (hash_bytes, blob_id) pairs for hash_index
    pub hash_index_entries: Vec<([u8; 32], u64)>,
    /// Serialized BlobRec entries for record_cache
    pub record_entries: Vec<BlobRecLite>,
    /// Checksum for integrity verification
    pub checksum: u64,
}

/// Lightweight serializable version of BlobRec for manifest
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct BlobRecLite {
    pub blob_id: u64,
    pub hash: [u8; 32],
    pub size: u64,
    pub compressed_size: u64,
    pub ref_count: u32,
    pub flags: u32,
    pub data_offset: u64,
}

impl BlobRecLite {
    pub fn from_blob_rec(rec: &BlobRec) -> Self {
        Self {
            blob_id: rec.blob_id,
            hash: rec.hash,
            size: rec.size,
            compressed_size: rec.compressed_size,
            ref_count: rec.ref_count,
            flags: rec.flags,
            data_offset: rec.data_offset,
        }
    }

    pub fn to_blob_rec(&self) -> BlobRec {
        BlobRec {
            blob_id: self.blob_id,
            hash: self.hash,
            size: self.size,
            compressed_size: self.compressed_size,
            ref_count: self.ref_count,
            flags: self.flags,
            data_offset: self.data_offset,
            _reserved: [0; 2],
        }
    }
}

impl BlobStoreManifest {
    pub const CURRENT_VERSION: u32 = 1;

    /// Create new manifest from HashMap indexes
    pub fn new(hash_index: &HashMap<[u8; 32], u64>, record_cache: &HashMap<u64, BlobRec>) -> Self {
        // Build hash_index_entries from record_cache (more reliable than hash_index)
        let mut hash_index_entries: Vec<([u8; 32], u64)> = record_cache
            .values()
            .map(|rec| (rec.hash, rec.blob_id))
            .collect();
        hash_index_entries.sort_by_key(|(_, id)| *id);

        // Build record entries
        let mut record_entries: Vec<BlobRecLite> = record_cache
            .values()
            .map(BlobRecLite::from_blob_rec)
            .collect();
        record_entries.sort_by_key(|r| r.blob_id);

        let checksum = Self::compute_checksum(&hash_index_entries, &record_entries);

        Self {
            version: Self::CURRENT_VERSION,
            hash_index_entries,
            record_entries,
            checksum,
        }
    }

    /// Convert manifest back to hash_index
    pub fn hash_index_to_map(&self) -> HashMap<[u8; 32], u64> {
        self.hash_index_entries.iter().copied().collect()
    }

    /// Convert manifest back to record_cache
    pub fn record_cache_to_map(&self) -> HashMap<u64, BlobRec> {
        self.record_entries
            .iter()
            .map(|lite| (lite.blob_id, lite.to_blob_rec()))
            .collect()
    }

    /// Compute deterministic checksum
    fn compute_checksum(hash_entries: &[([u8; 32], u64)], record_entries: &[BlobRecLite]) -> u64 {
        let mut hash: u64 = 0x9e3779b97f4a7c15;

        for (h, id) in hash_entries {
            for byte in h.iter() {
                hash = hash.wrapping_add(*byte as u64);
                hash = hash.wrapping_mul(0x9e3779b97f4a7c15);
            }
            hash = hash.wrapping_add(*id);
        }

        for rec in record_entries {
            hash = hash.wrapping_add(rec.blob_id);
            hash = hash.wrapping_mul(0x9e3779b97f4a7c15);
            hash = hash.wrapping_add(rec.size as u64);
        }

        hash
    }

    /// Validate manifest integrity
    pub fn validate(&self) -> bool {
        self.version == Self::CURRENT_VERSION
            && self.checksum
                == Self::compute_checksum(&self.hash_index_entries, &self.record_entries)
    }

    /// Serialize to bytes
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        bincode::serialize(self).context("Failed to serialize blob store manifest")
    }

    /// Deserialize from bytes
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        bincode::deserialize(bytes).context("Failed to deserialize blob store manifest")
    }

    /// Save to disk using atomic rename for durability.
    pub fn save_to(&self, path: &Path) -> Result<()> {
        let bytes = self.to_bytes()?;
        crate::storage_new::write_file_atomic(path, &bytes)
            .with_context(|| format!("Failed to write blob store manifest to {:?}", path))?;
        Ok(())
    }

    /// Load from disk
    pub fn load_from(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)
            .with_context(|| format!("Failed to read blob store manifest from {:?}", path))?;
        Self::from_bytes(&bytes)
    }
}

/// Blob record stored in the index file
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct BlobRec {
    /// Unique blob ID (runtime numeric ID)
    pub blob_id: u64,
    /// SHA-256 hash for deduplication
    pub hash: [u8; 32],
    /// Uncompressed size in bytes
    pub size: u64,
    /// Compressed size in bytes (0 if not compressed)
    pub compressed_size: u64,
    /// Reference count for GC
    pub ref_count: u32,
    /// Flags (compression, etc.)
    pub flags: u32,
    /// File offset for payload data
    pub data_offset: u64,
    /// Reserved for alignment
    pub _reserved: [u64; 2],
}

impl BlobRec {
    /// Check if blob is compressed
    pub fn is_compressed(&self) -> bool {
        self.flags & BLOB_FLAG_COMPRESSED != 0
    }

    /// Check if blob is valid (has data)
    pub fn is_valid(&self) -> bool {
        self.size > 0 && self.blob_id != 0
    }
}

/// Blob flags
pub const BLOB_FLAG_COMPRESSED: u32 = 0x01;
pub const BLOB_FLAG_TEXT: u32 = 0x02;

/// File header for blob store index
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct BlobStoreHeader {
    magic: u32,
    version: u32,
    next_blob_id: u64,
    record_count: u64,
    data_file_size: u64,
    reserved_1: u64,
    reserved_2: u64,
}

impl BlobStoreHeader {
    fn new() -> Self {
        Self {
            magic: BLOB_STORE_MAGIC,
            version: BLOB_STORE_VERSION,
            next_blob_id: 1, // Start at 1 (0 is invalid)
            record_count: 0,
            data_file_size: 0,
            reserved_1: 0,
            reserved_2: 0,
        }
    }

    fn validate(&self) -> Result<()> {
        if self.magic != BLOB_STORE_MAGIC {
            bail!(
                "Invalid blob store magic: expected {:#x}, got {:#x}",
                BLOB_STORE_MAGIC,
                self.magic
            );
        }
        if self.version != BLOB_STORE_VERSION {
            bail!(
                "Unsupported blob store version: expected {}, got {}",
                BLOB_STORE_VERSION,
                self.version
            );
        }
        Ok(())
    }
}

/// Blob store metrics for telemetry
#[derive(Debug, Default)]
pub struct BlobStoreMetrics {
    pub store_total: AtomicU64,
    pub get_total: AtomicU64,
    pub dedup_hits: AtomicU64,
    pub compressed_count: AtomicU64,
    pub total_bytes_stored: AtomicU64,
    pub total_bytes_original: AtomicU64,
    // GC metrics
    pub gc_runs_total: AtomicU64,
    pub gc_dry_runs_total: AtomicU64,
    pub gc_reclaimed_blobs_total: AtomicU64,
    pub gc_reclaimed_bytes_total: AtomicU64,
    pub gc_ns_total: AtomicU64,
}

/// Blob garbage collection report
#[derive(Clone, Debug, Default)]
pub struct BlobGcReport {
    pub scanned_blobs: u64,
    pub referenced_blobs: u64,
    pub unreferenced_blobs: u64,
    pub reclaimed_blobs: u64,
    pub reclaimed_bytes: u64,
    pub dry_run: bool,
    pub errors: Vec<String>,
}

impl BlobGcReport {
    /// Generate a summary string for logging/debugging
    pub fn summary(&self) -> String {
        format!(
            "Blob GC {}: scanned={}, referenced={}, unreferenced={}, reclaimed={}, bytes_reclaimed={}",
            if self.dry_run { "(dry run)" } else { "" },
            self.scanned_blobs,
            self.referenced_blobs,
            self.unreferenced_blobs,
            self.reclaimed_blobs,
            self.reclaimed_bytes
        )
    }
}

/// Trait for objects that can provide blob references for GC
pub trait BlobReferenceProvider {
    /// Returns all blob IDs currently referenced by this provider
    fn referenced_blob_ids(&self) -> Vec<u64>;
}

/// Content-addressed blob storage
pub struct BlobStore {
    /// Base path for storage files
    path: PathBuf,
    /// Index file path
    index_path: PathBuf,
    /// Data file path
    data_path: PathBuf,
    /// Memory-mapped index file
    index_mmap: Arc<Mutex<MmapMut>>,
    /// Memory-mapped data file
    data_mmap: Arc<Mutex<MmapMut>>,
    /// In-memory hash index: hash -> blob_id
    hash_index: Arc<Mutex<HashMap<[u8; 32], u64>>>,
    /// In-memory record cache: blob_id -> BlobRec
    record_cache: Arc<Mutex<HashMap<u64, BlobRec>>>,
    /// Cached header (source of truth)
    cached_header: Mutex<BlobStoreHeader>,
    /// Write lock for data file (ensures exclusive access to offset allocation + write)
    /// This prevents race where two threads get same offset and overwrite each other's data
    data_write_lock: Mutex<()>,
    /// Metrics
    metrics: BlobStoreMetrics,
}

impl BlobStore {
    /// Open or create a blob store at the given path.
    /// If opening existing, tries manifest first for fast index restoration.
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let index_path = path.join("blob_index.dat");

        if index_path.exists() {
            Self::open_with_manifest(path)
        } else {
            Self::create_new(path)
        }
    }

    /// Create a new empty blob store
    fn create_new(path: PathBuf) -> Result<Self> {
        // Ensure parent directory exists
        std::fs::create_dir_all(&path)?;

        let header = BlobStoreHeader::new();
        let header_bytes = bytes_of(&header);

        // Create index file with minimum size for at least a few records
        let index_path = path.join("blob_index.dat");
        let mut index_file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&index_path)
            .with_context(|| format!("Failed to create blob index at {:?}", index_path))?;
        let min_index_size = header_bytes.len() + std::mem::size_of::<BlobRec>() * 10;
        index_file.set_len(min_index_size as u64)?;
        index_file.write_all(header_bytes)?;
        index_file.sync_all()?;

        // Create initial data file with minimum size
        let data_path = path.join("blob_data.dat");
        let data_file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&data_path)
            .with_context(|| format!("Failed to create blob data at {:?}", data_path))?;
        data_file.set_len(4096)?; // Minimum 4KB data file
        data_file.sync_all()?;

        let index_mmap = unsafe { MmapMut::map_mut(&index_file)? };
        let data_mmap = unsafe { MmapMut::map_mut(&data_file)? };

        Ok(Self {
            path,
            index_path,
            data_path,
            index_mmap: Arc::new(Mutex::new(index_mmap)),
            data_mmap: Arc::new(Mutex::new(data_mmap)),
            hash_index: Arc::new(Mutex::new(HashMap::new())),
            record_cache: Arc::new(Mutex::new(HashMap::new())),
            cached_header: Mutex::new(header),
            data_write_lock: Mutex::new(()),
            metrics: BlobStoreMetrics::default(),
        })
    }

    /// Open existing blob store and rebuild indices
    fn open_existing(path: PathBuf) -> Result<Self> {
        let index_path = path.join("blob_index.dat");
        let data_path = path.join("blob_data.dat");

        // Open and validate header
        let mut index_file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&index_path)
            .with_context(|| format!("Failed to open blob index at {:?}", index_path))?;

        let mut header_bytes = vec![0u8; std::mem::size_of::<BlobStoreHeader>()];
        index_file.read_exact(&mut header_bytes)?;
        let header: BlobStoreHeader = *from_bytes(&header_bytes);
        header.validate()?;

        // Memory map files
        let index_mmap = unsafe { MmapMut::map_mut(&index_file)? };
        let data_file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&data_path)
            .with_context(|| format!("Failed to open blob data at {:?}", data_path))?;
        let data_mmap = unsafe { MmapMut::map_mut(&data_file)? };

        // Rebuild hash index from records
        let mut hash_index = HashMap::new();
        let mut record_cache = HashMap::new();
        let header_size = std::mem::size_of::<BlobStoreHeader>();
        let record_size = std::mem::size_of::<BlobRec>();

        for i in 0..header.record_count {
            let offset = header_size + (i as usize) * record_size;
            if offset + record_size <= index_mmap.len() {
                let record: &BlobRec = from_bytes(&index_mmap[offset..offset + record_size]);
                if record.blob_id != 0 && record.size > 0 {
                    hash_index.insert(record.hash, record.blob_id);
                    record_cache.insert(record.blob_id, *record);
                }
            }
        }

        Ok(Self {
            path,
            index_path,
            data_path,
            index_mmap: Arc::new(Mutex::new(index_mmap)),
            data_mmap: Arc::new(Mutex::new(data_mmap)),
            hash_index: Arc::new(Mutex::new(hash_index)),
            record_cache: Arc::new(Mutex::new(record_cache)),
            cached_header: Mutex::new(header),
            data_write_lock: Mutex::new(()),
            metrics: BlobStoreMetrics::default(),
        })
    }

    /// Open blob store using manifest for fast index restoration.
    /// Falls back to O(N) scan if manifest is missing or invalid.
    fn open_with_manifest(path: PathBuf) -> Result<Self> {
        let manifest_path = path.join(MANIFEST_FILENAME);

        // Try to load from manifest first
        if manifest_path.exists() {
            match Self::load_from_manifest(&path, &manifest_path) {
                Ok(store) => {
                    eprintln!("[BlobStore] Loaded from manifest (fast path)");
                    return Ok(store);
                }
                Err(e) => {
                    eprintln!("[BlobStore] Manifest load failed ({}), using O(N) scan", e);
                    // Fall through to slow path
                }
            }
        }

        // Fall back to O(N) scan
        Self::open_existing(path)
    }

    /// Load blob store using manifest file
    fn load_from_manifest(path: &Path, manifest_path: &Path) -> Result<Self> {
        let manifest = BlobStoreManifest::load_from(manifest_path)?;

        if !manifest.validate() {
            return Err(anyhow!("Blob store manifest validation failed"));
        }

        let index_path = path.join("blob_index.dat");
        let data_path = path.join("blob_data.dat");

        // Open and validate header
        let mut index_file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&index_path)
            .with_context(|| format!("Failed to open blob index at {:?}", index_path))?;

        let mut header_bytes = vec![0u8; std::mem::size_of::<BlobStoreHeader>()];
        index_file.read_exact(&mut header_bytes)?;
        let header: BlobStoreHeader = *from_bytes(&header_bytes);
        header.validate()?;

        // Memory map files
        let index_mmap = unsafe { MmapMut::map_mut(&index_file)? };
        let data_file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&data_path)
            .with_context(|| format!("Failed to open blob data at {:?}", data_path))?;
        let data_mmap = unsafe { MmapMut::map_mut(&data_file)? };

        // Restore indices from manifest (O(1) instead of O(N))
        let hash_index = manifest.hash_index_to_map();
        let record_cache = manifest.record_cache_to_map();

        eprintln!(
            "[BlobStore] Restored {} hash entries and {} records from manifest",
            hash_index.len(),
            record_cache.len()
        );

        Ok(Self {
            path: path.to_path_buf(),
            index_path,
            data_path,
            index_mmap: Arc::new(Mutex::new(index_mmap)),
            data_mmap: Arc::new(Mutex::new(data_mmap)),
            hash_index: Arc::new(Mutex::new(hash_index)),
            record_cache: Arc::new(Mutex::new(record_cache)),
            cached_header: Mutex::new(header),
            data_write_lock: Mutex::new(()),
            metrics: BlobStoreMetrics::default(),
        })
    }

    /// Save the current indices to manifest for fast restoration.
    /// Call this during shutdown to persist the indices.
    pub fn save_manifest(&self) -> Result<()> {
        let manifest_path = self.path.join(MANIFEST_FILENAME);
        let hash_index = self.hash_index.lock();
        let record_cache = self.record_cache.lock();
        let manifest = BlobStoreManifest::new(&*hash_index, &*record_cache);
        drop(record_cache);
        drop(hash_index);

        manifest.save_to(&manifest_path)?;
        eprintln!(
            "[BlobStore] Saved manifest: {} hash entries, {} records to {:?}",
            manifest.hash_index_entries.len(),
            manifest.record_entries.len(),
            manifest_path
        );
        Ok(())
    }

    /// Compute SHA-256 hash of data
    fn compute_hash(data: &[u8]) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(data);
        hasher.finalize().into()
    }

    /// Try to compress data using zstd
    fn try_compress(data: &[u8]) -> Option<Vec<u8>> {
        if data.len() < COMPRESSION_THRESHOLD {
            return None;
        }

        // Use zstd with default compression level
        match zstd::encode_all(data, 3) {
            Ok(compressed) if compressed.len() < data.len() => Some(compressed),
            _ => None,
        }
    }

    /// Decompress data using zstd
    fn decompress(data: &[u8]) -> Result<Vec<u8>> {
        zstd::decode_all(data).context("Failed to decompress blob data")
    }

    /// Extend data file to accommodate new data
    fn ensure_data_capacity(&self, required_size: usize) -> Result<u64> {
        let mut data_mmap = self.data_mmap.lock();
        let current_len = data_mmap.len();

        if current_len < required_size {
            // Need to extend
            drop(data_mmap); // Release lock before file operation

            let mut data_file = OpenOptions::new()
                .read(true)
                .write(true)
                .open(&self.data_path)?;
            data_file.set_len(required_size as u64)?;
            data_file.sync_all()?;

            // Remap
            let new_mmap = unsafe { MmapMut::map_mut(&data_file)? };
            *self.data_mmap.lock() = new_mmap;
        }

        Ok(current_len as u64)
    }

    /// Extend index file to accommodate new record
    fn extend_index(&self, additional_bytes: usize) -> Result<()> {
        let mut index_mmap = self.index_mmap.lock();
        let current_len = index_mmap.len();
        let new_len = current_len + additional_bytes;

        drop(index_mmap);

        let mut index_file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.index_path)?;
        index_file.set_len(new_len as u64)?;
        index_file.sync_all()?;

        let new_mmap = unsafe { MmapMut::map_mut(&index_file)? };
        *self.index_mmap.lock() = new_mmap;

        Ok(())
    }

    /// Write header to index file
    fn write_header(&self) -> Result<()> {
        let mut index_mmap = self.index_mmap.lock();
        let header = self.cached_header.lock();
        let header_bytes = bytes_of(&*header);
        index_mmap[0..header_bytes.len()].copy_from_slice(header_bytes);
        Ok(())
    }

    /// Store data and return blob ID
    ///
    /// # Arguments
    /// * `data` - Raw data to store
    /// * `compress` - Whether to attempt compression (only for text-like content)
    ///
    /// # Returns
    /// * Blob ID for the stored data
    pub fn store(&self, data: &[u8], compress: bool) -> Result<u64> {
        // Update metrics
        self.metrics.store_total.fetch_add(1, Ordering::Relaxed);
        self.metrics
            .total_bytes_original
            .fetch_add(data.len() as u64, Ordering::Relaxed);

        // Compute hash for deduplication
        let hash = Self::compute_hash(data);

        // Check for existing blob with same hash
        {
            let hash_index = self.hash_index.lock();
            if let Some(&existing_id) = hash_index.get(&hash) {
                self.metrics.dedup_hits.fetch_add(1, Ordering::Relaxed);
                // Increment ref count
                let mut record_cache = self.record_cache.lock();
                if let Some(record) = record_cache.get_mut(&existing_id) {
                    record.ref_count += 1;
                    // Update on-disk record
                    self.update_record_on_disk(existing_id, *record)?;
                }
                return Ok(existing_id);
            }
        }

        // Determine if we should compress
        let (stored_data, is_compressed) = if compress {
            match Self::try_compress(data) {
                Some(compressed) => {
                    self.metrics
                        .compressed_count
                        .fetch_add(1, Ordering::Relaxed);
                    (compressed, true)
                }
                None => (data.to_vec(), false),
            }
        } else {
            (data.to_vec(), false)
        };

        // Allocate blob ID and reserve/write data atomically
        // CRITICAL: Use data_write_lock to prevent race where two threads
        // get the same data_offset and overwrite each other's data
        let _write_guard = self.data_write_lock.lock();

        // Re-check for deduplication now that we hold the write lock
        // Another thread may have added this hash while we were waiting
        {
            let hash_index = self.hash_index.lock();
            if let Some(&existing_id) = hash_index.get(&hash) {
                self.metrics.dedup_hits.fetch_add(1, Ordering::Relaxed);
                drop(_write_guard); // Release write lock before returning
                return Ok(existing_id);
            }
        }

        let mut header = self.cached_header.lock();
        let blob_id = header.next_blob_id;
        header.next_blob_id += 1;

        // Reserve offset in data file
        let data_offset = header.data_file_size;
        let data_len = stored_data.len();
        let required_size = (data_offset as usize) + data_len;
        header.data_file_size += data_len as u64;
        header.record_count += 1;
        drop(header); // Drop header lock before I/O

        // Extend and write data while holding write lock
        self.ensure_data_capacity(required_size)?;
        {
            let mut data_mmap = self.data_mmap.lock();
            let offset = data_offset as usize;
            data_mmap[offset..offset + data_len].copy_from_slice(&stored_data);
        }

        // Create blob record
        let flags = if is_compressed {
            BLOB_FLAG_COMPRESSED
        } else {
            0
        };
        let record = BlobRec {
            blob_id,
            hash,
            size: data.len() as u64,
            compressed_size: if is_compressed { data_len as u64 } else { 0 },
            ref_count: 0, // Initial ref_count is 0; callers should call retain() to hold a reference
            flags,
            data_offset,
            _reserved: [0; 2],
        };

        // Write record to index
        self.append_record(record)?;

        // Update indices BEFORE releasing write lock
        // This prevents race where another thread checks hash_index and doesn't find
        // this blob because we're still in the process of adding it
        {
            let mut hash_index = self.hash_index.lock();
            hash_index.insert(hash, blob_id);
        }
        {
            let mut record_cache = self.record_cache.lock();
            record_cache.insert(blob_id, record);
        }

        drop(_write_guard); // Release write lock AFTER indices are updated

        // Update metrics
        self.metrics
            .total_bytes_stored
            .fetch_add(stored_data.len() as u64, Ordering::Relaxed);

        // Write header to disk (after releasing lock since it's independent)
        self.write_header()?;

        Ok(blob_id)
    }

    /// Append a record to the index file
    fn append_record(&self, record: BlobRec) -> Result<()> {
        let header_size = std::mem::size_of::<BlobStoreHeader>();
        let record_size = std::mem::size_of::<BlobRec>();
        let record_index = (record.blob_id - 1) as usize;
        let offset = header_size + record_index * record_size;

        // Ensure index file has capacity
        let needs_extend = {
            let current_len = self.index_mmap.lock().len();
            offset + record_size > current_len
        };

        if needs_extend {
            let current_len = self.index_mmap.lock().len();
            let needed = (offset + record_size) - current_len;
            self.extend_index(needed.max(record_size * 10))?; // Grow by at least 10 records
        }

        let mut index_mmap = self.index_mmap.lock();
        let record_bytes = bytes_of(&record);
        index_mmap[offset..offset + record_size].copy_from_slice(record_bytes);

        Ok(())
    }

    /// Update a record on disk
    fn update_record_on_disk(&self, blob_id: u64, record: BlobRec) -> Result<()> {
        let header_size = std::mem::size_of::<BlobStoreHeader>();
        let record_size = std::mem::size_of::<BlobRec>();
        let record_index = (blob_id - 1) as usize;
        let offset = header_size + record_index * record_size;

        let mut index_mmap = self.index_mmap.lock();
        if offset + record_size <= index_mmap.len() {
            let record_bytes = bytes_of(&record);
            index_mmap[offset..offset + record_size].copy_from_slice(record_bytes);
        }

        Ok(())
    }

    /// Get blob data by ID
    pub fn get(&self, blob_id: u64) -> Result<Vec<u8>> {
        if blob_id == 0 {
            bail!("Invalid blob ID: 0");
        }

        self.metrics.get_total.fetch_add(1, Ordering::Relaxed);

        // Look up record
        let record = {
            let record_cache = self.record_cache.lock();
            record_cache.get(&blob_id).copied()
        };

        let record = record.ok_or_else(|| anyhow!("Blob not found: {}", blob_id))?;

        // Read data from mmap
        let data_len = if record.is_compressed() {
            record.compressed_size as usize
        } else {
            record.size as usize
        };

        let mut data = vec![0u8; data_len];
        {
            let data_mmap = self.data_mmap.lock();
            let offset = record.data_offset as usize;
            if offset + data_len > data_mmap.len() {
                bail!("Data offset out of bounds");
            }
            data.copy_from_slice(&data_mmap[offset..offset + data_len]);
        }

        // Decompress if needed
        if record.is_compressed() {
            Self::decompress(&data)
        } else {
            Ok(data)
        }
    }

    /// Find blob ID by hash (for deduplication)
    pub fn find_by_hash(&self, hash: &[u8; 32]) -> Option<u64> {
        let hash_index = self.hash_index.lock();
        hash_index.get(hash).copied()
    }

    /// Increment reference count (retain)
    pub fn retain(&self, blob_id: u64) -> Result<()> {
        let mut record_cache = self.record_cache.lock();
        if let Some(record) = record_cache.get_mut(&blob_id) {
            record.ref_count += 1;
            self.update_record_on_disk(blob_id, *record)?;
            Ok(())
        } else {
            bail!("Blob not found: {}", blob_id)
        }
    }

    /// Decrement reference count (release)
    pub fn release(&self, blob_id: u64) -> Result<()> {
        let mut record_cache = self.record_cache.lock();
        if let Some(record) = record_cache.get_mut(&blob_id) {
            record.ref_count = record.ref_count.saturating_sub(1);
            self.update_record_on_disk(blob_id, *record)?;
            Ok(())
        } else {
            bail!("Blob not found: {}", blob_id)
        }
    }

    /// Get blob record metadata
    pub fn get_record(&self, blob_id: u64) -> Option<BlobRec> {
        let record_cache = self.record_cache.lock();
        record_cache.get(&blob_id).copied()
    }

    /// Get metrics
    pub fn metrics(&self) -> &BlobStoreMetrics {
        &self.metrics
    }

    /// Flush all changes to disk
    pub fn flush(&self) -> Result<()> {
        self.write_header()?;
        {
            let index_mmap = self.index_mmap.lock();
            index_mmap.flush()?;
        }
        {
            let data_mmap = self.data_mmap.lock();
            data_mmap.flush()?;
        }

        // Sync files
        let index_file = OpenOptions::new().write(true).open(&self.index_path)?;
        index_file.sync_all()?;
        let data_file = OpenOptions::new().write(true).open(&self.data_path)?;
        data_file.sync_all()?;

        Ok(())
    }

    /// Get number of stored blobs
    pub fn len(&self) -> usize {
        self.record_cache.lock().len()
    }

    /// Check if empty
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Perform a dry-run garbage collection scan
    ///
    /// Scans all blobs and identifies unreferenced ones without actually reclaiming them.
    /// Useful for estimating potential space savings before running actual GC.
    pub fn gc_dry_run(
        &self,
        reference_providers: &[&dyn BlobReferenceProvider],
    ) -> Result<BlobGcReport> {
        let start = std::time::Instant::now();
        let mut report = BlobGcReport {
            dry_run: true,
            ..Default::default()
        };

        // Collect all referenced blob IDs from providers
        let mut referenced_ids: std::collections::HashSet<u64> = std::collections::HashSet::new();
        for provider in reference_providers {
            for blob_id in provider.referenced_blob_ids() {
                referenced_ids.insert(blob_id);
            }
        }

        // Scan all blobs
        let record_cache = self.record_cache.lock();
        for (blob_id, record) in record_cache.iter() {
            // Skip already reclaimed (tombstoned) records
            if record.size == 0 && record.compressed_size == 0 {
                continue;
            }

            report.scanned_blobs += 1;

            if record.ref_count > 0 || referenced_ids.contains(blob_id) {
                report.referenced_blobs += 1;
            } else {
                report.unreferenced_blobs += 1;
                report.reclaimed_bytes += record.size;
            }
        }

        report.reclaimed_blobs = report.unreferenced_blobs;

        // Update metrics
        self.metrics
            .gc_dry_runs_total
            .fetch_add(1, Ordering::Relaxed);
        self.metrics
            .gc_ns_total
            .fetch_add(start.elapsed().as_nanos() as u64, Ordering::Relaxed);

        Ok(report)
    }

    /// Perform garbage collection to reclaim unreferenced blobs
    ///
    /// Scans all blobs and reclaims those that are unreferenced.
    /// Uses tombstoning approach - marks blobs as deleted but doesn't physically compact.
    pub fn gc_collect(
        &self,
        reference_providers: &[&dyn BlobReferenceProvider],
    ) -> Result<BlobGcReport> {
        let start = std::time::Instant::now();
        let mut report = BlobGcReport {
            dry_run: false,
            ..Default::default()
        };

        // Collect all referenced blob IDs from providers
        let mut referenced_ids: std::collections::HashSet<u64> = std::collections::HashSet::new();
        for provider in reference_providers {
            for blob_id in provider.referenced_blob_ids() {
                referenced_ids.insert(blob_id);
            }
        }

        // Scan and reclaim unreferenced blobs
        let mut record_cache = self.record_cache.lock();
        let mut to_reclaim: Vec<u64> = Vec::new();

        for (blob_id, record) in record_cache.iter() {
            // Skip already reclaimed (tombstoned) records
            if record.size == 0 && record.compressed_size == 0 {
                continue;
            }

            report.scanned_blobs += 1;

            if record.ref_count > 0 || referenced_ids.contains(blob_id) {
                report.referenced_blobs += 1;
            } else {
                report.unreferenced_blobs += 1;
                report.reclaimed_bytes += record.size;
                to_reclaim.push(*blob_id);
            }
        }

        // Reclaim unreferenced blobs (tombstone approach)
        for blob_id in to_reclaim {
            if let Some(mut record) = record_cache.get_mut(&blob_id) {
                // Mark as reclaimed by zeroing the size and setting invalid flags
                record.size = 0;
                record.compressed_size = 0;
                record.ref_count = 0;

                // Update on disk
                if let Err(e) = self.update_record_on_disk(blob_id, *record) {
                    report
                        .errors
                        .push(format!("Failed to reclaim blob {}: {}", blob_id, e));
                } else {
                    report.reclaimed_blobs += 1;
                }
            }
        }

        // Update metrics
        self.metrics.gc_runs_total.fetch_add(1, Ordering::Relaxed);
        self.metrics
            .gc_reclaimed_blobs_total
            .fetch_add(report.reclaimed_blobs, Ordering::Relaxed);
        self.metrics
            .gc_reclaimed_bytes_total
            .fetch_add(report.reclaimed_bytes, Ordering::Relaxed);
        self.metrics
            .gc_ns_total
            .fetch_add(start.elapsed().as_nanos() as u64, Ordering::Relaxed);

        Ok(report)
    }

    /// Generate a debug summary of blob store state
    pub fn dump_summary(&self) -> String {
        let metrics = self.metrics();
        let record_cache = self.record_cache.lock();
        let total_size: u64 = record_cache.values().map(|r| r.size).sum();
        let compressed_size: u64 = record_cache
            .values()
            .map(|r| {
                if r.compressed_size > 0 {
                    r.compressed_size
                } else {
                    r.size
                }
            })
            .sum();

        format!(
            "BlobStore Summary:
            - Blobs: {} (stored: {}, dedup hits: {})
            - Total bytes: {} (original: {})
            - Compression: {:.1}%
            - GC runs: {} (dry: {})
            - GC reclaimed: {} blobs ({} bytes)",
            record_cache.len(),
            metrics.store_total.load(Ordering::Relaxed),
            metrics.dedup_hits.load(Ordering::Relaxed),
            compressed_size,
            total_size,
            if total_size > 0 {
                (1.0 - (compressed_size as f64 / total_size as f64)) * 100.0
            } else {
                0.0
            },
            metrics.gc_runs_total.load(Ordering::Relaxed),
            metrics.gc_dry_runs_total.load(Ordering::Relaxed),
            metrics.gc_reclaimed_blobs_total.load(Ordering::Relaxed),
            metrics.gc_reclaimed_bytes_total.load(Ordering::Relaxed)
        )
    }
}

impl Drop for BlobStore {
    fn drop(&mut self) {
        // Save manifest for fast restoration on next open
        let _ = self.save_manifest();
        // Flush any pending data
        let _ = self.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_create_and_store() {
        let temp = tempdir().unwrap();
        let store = BlobStore::open(temp.path()).unwrap();

        let data = b"Hello, World!".to_vec();
        let blob_id = store.store(&data, false).unwrap();

        assert!(blob_id > 0);
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn test_store_and_get() {
        let temp = tempdir().unwrap();
        let store = BlobStore::open(temp.path()).unwrap();

        let data = b"Test data for blob store".to_vec();
        let blob_id = store.store(&data, false).unwrap();

        let retrieved = store.get(blob_id).unwrap();
        assert_eq!(retrieved, data);
    }

    #[test]
    fn test_deduplication() {
        let temp = tempdir().unwrap();
        let store = BlobStore::open(temp.path()).unwrap();

        let data = b"Duplicate content".to_vec();

        // Store same data twice
        let blob_id1 = store.store(&data, false).unwrap();
        let blob_id2 = store.store(&data, false).unwrap();

        // Should return same blob ID
        assert_eq!(blob_id1, blob_id2);
        assert_eq!(store.len(), 1);

        // Check metrics
        assert_eq!(store.metrics.dedup_hits.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn test_distinct_content_distinct_ids() {
        let temp = tempdir().unwrap();
        let store = BlobStore::open(temp.path()).unwrap();

        let data1 = b"First unique content".to_vec();
        let data2 = b"Second unique content".to_vec();

        let blob_id1 = store.store(&data1, false).unwrap();
        let blob_id2 = store.store(&data2, false).unwrap();

        assert_ne!(blob_id1, blob_id2);
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn test_retain_release() {
        let temp = tempdir().unwrap();
        let store = BlobStore::open(temp.path()).unwrap();

        let data = b"Content with refs".to_vec();
        let blob_id = store.store(&data, false).unwrap();

        // Check initial ref count (now 0 since store doesn't hold a reference)
        let record = store.get_record(blob_id).unwrap();
        assert_eq!(record.ref_count, 0);

        // Retain
        store.retain(blob_id).unwrap();
        let record = store.get_record(blob_id).unwrap();
        assert_eq!(record.ref_count, 1);

        // Release
        store.release(blob_id).unwrap();
        let record = store.get_record(blob_id).unwrap();
        assert_eq!(record.ref_count, 0);
    }

    #[test]
    fn test_compression() {
        let temp = tempdir().unwrap();
        let store = BlobStore::open(temp.path()).unwrap();

        // Create compressible text data
        let data = "This is a test string that will be repeated many times. ".repeat(100);
        let data_bytes = data.as_bytes();

        // Store with compression
        let blob_id = store.store(data_bytes, true).unwrap();

        // Verify it was compressed
        let record = store.get_record(blob_id).unwrap();
        assert!(record.is_compressed());
        assert!(record.compressed_size < record.size);

        // Verify we can retrieve it correctly
        let retrieved = store.get(blob_id).unwrap();
        assert_eq!(retrieved, data_bytes);
    }

    #[test]
    fn test_find_by_hash() {
        let temp = tempdir().unwrap();
        let store = BlobStore::open(temp.path()).unwrap();

        let data = b"Hash lookup test".to_vec();
        let hash = BlobStore::compute_hash(&data);

        // Not found before store
        assert!(store.find_by_hash(&hash).is_none());

        // Store
        let blob_id = store.store(&data, false).unwrap();

        // Found after store
        assert_eq!(store.find_by_hash(&hash), Some(blob_id));
    }

    #[test]
    fn test_persistence_reopen() {
        let temp = tempdir().unwrap();
        let path = temp.path().to_path_buf();

        let data = b"Persistent data".to_vec();
        let blob_id;

        // Store data
        {
            let store = BlobStore::open(&path).unwrap();
            blob_id = store.store(&data, false).unwrap();
            store.flush().unwrap();
        }

        // Reopen and verify
        {
            let store = BlobStore::open(&path).unwrap();
            let retrieved = store.get(blob_id).unwrap();
            assert_eq!(retrieved, data);
            assert_eq!(store.len(), 1);
        }
    }

    #[test]
    fn test_multiple_blobs() {
        let temp = tempdir().unwrap();
        let store = BlobStore::open(temp.path()).unwrap();

        // Store many blobs
        for i in 0..100 {
            let data = format!("Blob content {}", i).into_bytes();
            let blob_id = store.store(&data, false).unwrap();
            assert_eq!(blob_id, i as u64 + 1);
        }

        assert_eq!(store.len(), 100);

        // Verify all can be retrieved
        for i in 0..100 {
            let expected = format!("Blob content {}", i).into_bytes();
            let blob_id = i as u64 + 1;
            let retrieved = store.get(blob_id).unwrap();
            assert_eq!(retrieved, expected);
        }
    }

    #[test]
    fn test_get_invalid_blob() {
        let temp = tempdir().unwrap();
        let store = BlobStore::open(temp.path()).unwrap();

        assert!(store.get(0).is_err());
        assert!(store.get(999).is_err());
    }

    // === GC Tests ===

    struct TestReferenceProvider {
        refs: Vec<u64>,
    }

    impl BlobReferenceProvider for TestReferenceProvider {
        fn referenced_blob_ids(&self) -> Vec<u64> {
            self.refs.clone()
        }
    }

    #[test]
    fn test_gc_dry_run_finds_unreferenced() {
        let temp = tempdir().unwrap();
        let store = BlobStore::open(temp.path()).unwrap();

        // Store some blobs
        let data1 = b"Referenced blob".to_vec();
        let data2 = b"Unreferenced blob".to_vec();
        let blob_id1 = store.store(&data1, false).unwrap();
        let _blob_id2 = store.store(&data2, false).unwrap();

        // Create provider that only references blob 1
        let provider = TestReferenceProvider {
            refs: vec![blob_id1],
        };

        // Dry run GC
        let report = store.gc_dry_run(&[&provider]).unwrap();

        assert_eq!(report.scanned_blobs, 2);
        assert_eq!(report.referenced_blobs, 1);
        assert_eq!(report.unreferenced_blobs, 1);
        assert!(report.reclaimed_bytes > 0);
        assert!(report.dry_run);
    }

    #[test]
    fn test_gc_collect_reclaims_unreferenced() {
        let temp = tempdir().unwrap();
        let store = BlobStore::open(temp.path()).unwrap();

        // Store some blobs
        let data1 = b"Referenced blob".to_vec();
        let data2 = b"Unreferenced blob".to_vec();
        let blob_id1 = store.store(&data1, false).unwrap();
        let blob_id2 = store.store(&data2, false).unwrap();

        // Create provider that only references blob 1
        let provider = TestReferenceProvider {
            refs: vec![blob_id1],
        };

        // Collect GC
        let report = store.gc_collect(&[&provider]).unwrap();

        assert_eq!(report.reclaimed_blobs, 1);
        assert!(!report.dry_run);

        // Verify blob 1 is still retrievable
        assert!(store.get(blob_id1).is_ok());
        // Blob 2 should fail (reclaimed)
        // Note: Currently we tombstone, so get will return empty/error
    }

    #[test]
    fn test_gc_preserves_referenced_blobs() {
        let temp = tempdir().unwrap();
        let store = BlobStore::open(temp.path()).unwrap();

        // Store blobs
        let data1 = b"Keep me".to_vec();
        let data2 = b"Keep me too".to_vec();
        let blob_id1 = store.store(&data1, false).unwrap();
        let blob_id2 = store.store(&data2, false).unwrap();

        // Reference both
        let provider = TestReferenceProvider {
            refs: vec![blob_id1, blob_id2],
        };

        // GC should not reclaim anything
        let report = store.gc_collect(&[&provider]).unwrap();

        assert_eq!(report.reclaimed_blobs, 0);
        assert_eq!(report.unreferenced_blobs, 0);

        // Both should still be retrievable
        assert_eq!(store.get(blob_id1).unwrap(), data1);
        assert_eq!(store.get(blob_id2).unwrap(), data2);
    }

    #[test]
    fn test_gc_metrics_increment() {
        let temp = tempdir().unwrap();
        let store = BlobStore::open(temp.path()).unwrap();

        let data = b"Test blob".to_vec();
        let _blob_id = store.store(&data, false).unwrap();

        let provider = TestReferenceProvider { refs: vec![] };

        let before = store.metrics().gc_runs_total.load(Ordering::Relaxed);
        store.gc_collect(&[&provider]).unwrap();
        let after = store.metrics().gc_runs_total.load(Ordering::Relaxed);

        assert_eq!(after, before + 1);
    }

    #[test]
    fn test_dump_summary() {
        let temp = tempdir().unwrap();
        let store = BlobStore::open(temp.path()).unwrap();

        let data = b"Test blob".to_vec();
        store.store(&data, false).unwrap();

        let summary = store.dump_summary();
        assert!(summary.contains("BlobStore Summary"));
        assert!(summary.contains("Blobs:"));
    }
}
