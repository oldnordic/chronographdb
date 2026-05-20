//! Symbol Store
//!
//! Code symbol side subsystem without touching graph hot layout.
//! Stores symbol metadata with blob references for name/signature/docs/body.
//!
//! # Concurrency
//!
//! `SymbolStore` is `Send + Sync` and supports concurrent operations:
//! - `create_symbol()` - Thread-safe via atomic `symbol_id` allocation and `cached_header` lock
//! - `get_symbol()` - Read-only, concurrent safe via `record_cache`
//! - `update_symbol()` - Serialized via `record_cache` lock
//!
//! ## Offset Calculation Safety
//!
//! Unlike length-based offset calculation (which has race conditions), SymbolStore uses
//! ID-based offsets: `offset = header_size + (symbol_id-1) * record_size`. Since `symbol_id`
//! is allocated atomically under `cached_header` lock, each thread gets a unique offset.
//! The check-then-extend pattern in `append_record` cannot cause data corruption because
//! no two threads can compute the same offset.

use super::blob_store::BlobStore;
use super::node_side_table::{NodeSideTable, NodeStorageRef};
use anyhow::{anyhow, bail, Context, Result};
use bytemuck::{bytes_of, from_bytes, Pod, Zeroable};
use memmap2::MmapMut;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Magic number for symbol store file validation
const SYMBOL_STORE_MAGIC: u32 = 0x5359_4D42; // "SYMB"

/// File format version
const SYMBOL_STORE_VERSION: u32 = 1;

/// Manifest filename for fast index restoration
const MANIFEST_FILENAME: &str = "symbol_store_manifest.bin";

/// Lightweight serializable version of SymbolRec for manifest
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct SymbolRecLite {
    pub symbol_id: u64,
    pub node_id: u64,
    pub name_hash: u64,
    pub kind: u8,
    pub visibility: u8,
    pub file_blob_id: u64,
    pub line: u32,
    pub column: u32,
    pub signature_blob_id: u64,
    pub docs_blob_id: u64,
    pub body_blob_id: u64,
}

impl SymbolRecLite {
    pub fn from_symbol_rec(rec: &SymbolRec) -> Self {
        Self {
            symbol_id: rec.symbol_id,
            node_id: rec.node_id,
            name_hash: rec.name_hash,
            kind: rec.kind,
            visibility: rec.visibility,
            file_blob_id: rec.file_blob_id,
            line: rec.line,
            column: rec.column,
            signature_blob_id: rec.signature_blob_id,
            docs_blob_id: rec.docs_blob_id,
            body_blob_id: rec.body_blob_id,
        }
    }

    pub fn to_symbol_rec(&self) -> SymbolRec {
        SymbolRec {
            symbol_id: self.symbol_id,
            node_id: self.node_id,
            name_hash: self.name_hash,
            kind: self.kind,
            visibility: self.visibility,
            _padding: [0; 6],
            file_blob_id: self.file_blob_id,
            line: self.line,
            column: self.column,
            signature_blob_id: self.signature_blob_id,
            docs_blob_id: self.docs_blob_id,
            body_blob_id: self.body_blob_id,
        }
    }
}

/// Manifest for SymbolStore HashMap indexes persistence.
/// Eliminates O(N) symbol_cache, name_index, and node_index rebuilding on startup.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SymbolStoreManifest {
    /// Format version for backward compatibility
    pub version: u32,
    /// (symbol_id, SymbolRecLite) pairs for symbol_cache
    pub symbol_cache_entries: Vec<(u64, SymbolRecLite)>,
    /// (name_hash, Vec<symbol_id>) pairs for name_index
    pub name_index_entries: Vec<(u64, Vec<u64>)>,
    /// (node_id, Vec<symbol_id>) pairs for node_index
    pub node_index_entries: Vec<(u64, Vec<u64>)>,
    /// Checksum for integrity verification
    pub checksum: u64,
}

impl SymbolStoreManifest {
    pub const CURRENT_VERSION: u32 = 1;

    /// Create new manifest from HashMap indexes
    pub fn new(
        symbol_cache: &HashMap<u64, SymbolRec>,
        name_index: &HashMap<u64, Vec<u64>>,
        node_index: &HashMap<u64, Vec<u64>>,
    ) -> Self {
        let mut symbol_cache_entries: Vec<(u64, SymbolRecLite)> = symbol_cache
            .iter()
            .map(|(&k, v)| (k, SymbolRecLite::from_symbol_rec(v)))
            .collect();
        symbol_cache_entries.sort_by_key(|(k, _)| *k);

        let mut name_index_entries: Vec<(u64, Vec<u64>)> =
            name_index.iter().map(|(&k, v)| (k, v.clone())).collect();
        name_index_entries.sort_by_key(|(k, _)| *k);

        let mut node_index_entries: Vec<(u64, Vec<u64>)> =
            node_index.iter().map(|(&k, v)| (k, v.clone())).collect();
        node_index_entries.sort_by_key(|(k, _)| *k);

        let checksum = Self::compute_checksum(
            &symbol_cache_entries,
            &name_index_entries,
            &node_index_entries,
        );

        Self {
            version: Self::CURRENT_VERSION,
            symbol_cache_entries,
            name_index_entries,
            node_index_entries,
            checksum,
        }
    }

    /// Convert manifest back to symbol_cache
    pub fn symbol_cache_to_map(&self) -> HashMap<u64, SymbolRec> {
        self.symbol_cache_entries
            .iter()
            .map(|(k, v)| (*k, v.to_symbol_rec()))
            .collect()
    }

    /// Convert manifest back to name_index
    pub fn name_index_to_map(&self) -> HashMap<u64, Vec<u64>> {
        self.name_index_entries
            .iter()
            .map(|(k, v)| (*k, v.clone()))
            .collect()
    }

    /// Convert manifest back to node_index
    pub fn node_index_to_map(&self) -> HashMap<u64, Vec<u64>> {
        self.node_index_entries
            .iter()
            .map(|(k, v)| (*k, v.clone()))
            .collect()
    }

    /// Compute deterministic checksum
    fn compute_checksum(
        cache: &[(u64, SymbolRecLite)],
        name_idx: &[(u64, Vec<u64>)],
        node_idx: &[(u64, Vec<u64>)],
    ) -> u64 {
        let mut hash: u64 = 0x9e3779b97f4a7c15;

        for (k, rec) in cache {
            hash = hash.wrapping_add(*k);
            hash = hash.wrapping_mul(0x9e3779b97f4a7c15);
            hash = hash.wrapping_add(rec.symbol_id);
            hash = hash.wrapping_mul(0x9e3779b97f4a7c15);
            hash = hash.wrapping_add(rec.node_id);
        }

        for (k, v) in name_idx {
            hash = hash.wrapping_add(*k);
            hash = hash.wrapping_mul(0x9e3779b97f4a7c15);
            hash = hash.wrapping_add(v.len() as u64);
        }

        for (k, v) in node_idx {
            hash = hash.wrapping_add(*k);
            hash = hash.wrapping_mul(0x9e3779b97f4a7c15);
            hash = hash.wrapping_add(v.len() as u64);
        }

        hash
    }

    /// Validate manifest integrity
    pub fn validate(&self) -> bool {
        self.version == Self::CURRENT_VERSION
            && self.checksum
                == Self::compute_checksum(
                    &self.symbol_cache_entries,
                    &self.name_index_entries,
                    &self.node_index_entries,
                )
    }

    /// Serialize to bytes
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        bincode::serialize(self).context("Failed to serialize symbol store manifest")
    }

    /// Deserialize from bytes
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        bincode::deserialize(bytes).context("Failed to deserialize symbol store manifest")
    }

    /// Save to disk using atomic rename for durability.
    pub fn save_to(&self, path: &Path) -> Result<()> {
        let bytes = self.to_bytes()?;
        crate::storage_new::write_file_atomic(path, &bytes)
            .with_context(|| format!("Failed to write symbol store manifest to {:?}", path))?;
        Ok(())
    }

    /// Load from disk
    pub fn load_from(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)
            .with_context(|| format!("Failed to read symbol store manifest from {:?}", path))?;
        Self::from_bytes(&bytes)
    }
}

/// Symbol kind enum
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolKind {
    /// Function/method
    Function = 1,
    /// Struct type
    Struct = 2,
    /// Enum type
    Enum = 3,
    /// Trait definition
    Trait = 4,
    /// Module
    Module = 5,
    /// Constant
    Const = 6,
    /// Static variable
    Static = 7,
    /// Type alias
    TypeAlias = 8,
    /// Macro
    Macro = 9,
    /// Unknown/other
    Unknown = 0,
}

impl SymbolKind {
    /// Convert from u8
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => SymbolKind::Function,
            2 => SymbolKind::Struct,
            3 => SymbolKind::Enum,
            4 => SymbolKind::Trait,
            5 => SymbolKind::Module,
            6 => SymbolKind::Const,
            7 => SymbolKind::Static,
            8 => SymbolKind::TypeAlias,
            9 => SymbolKind::Macro,
            _ => SymbolKind::Unknown,
        }
    }
}

/// Visibility levels
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    /// Private (default)
    Private = 0,
    /// pub(crate)
    Crate = 1,
    /// pub(super)
    Super = 2,
    /// pub
    Public = 3,
    /// pub(in path)
    Restricted = 4,
}

impl Visibility {
    /// Convert from u8
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Visibility::Crate,
            2 => Visibility::Super,
            3 => Visibility::Public,
            4 => Visibility::Restricted,
            _ => Visibility::Private,
        }
    }
}

/// Symbol record stored in the index
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SymbolRec {
    /// Unique symbol ID
    pub symbol_id: u64,
    /// Associated node ID (0 if none)
    pub node_id: u64,
    /// Hash of symbol name (for lookup)
    pub name_hash: u64,
    /// Symbol kind (function, struct, etc.)
    pub kind: u8,
    /// Visibility level
    pub visibility: u8,
    /// Padding for alignment
    pub _padding: [u8; 6],
    /// Blob ID for file path
    pub file_blob_id: u64,
    /// Line number in file
    pub line: u32,
    /// Column number in file
    pub column: u32,
    /// Blob ID for signature (0 if none)
    pub signature_blob_id: u64,
    /// Blob ID for documentation (0 if none)
    pub docs_blob_id: u64,
    /// Blob ID for body/implementation (0 if none)
    pub body_blob_id: u64,
}

impl SymbolRec {
    /// Check if this symbol has a body
    pub fn has_body(&self) -> bool {
        self.body_blob_id != 0
    }

    /// Check if this symbol has documentation
    pub fn has_docs(&self) -> bool {
        self.docs_blob_id != 0
    }

    /// Check if this symbol has a signature
    pub fn has_signature(&self) -> bool {
        self.signature_blob_id != 0
    }

    /// Get the symbol kind
    pub fn symbol_kind(&self) -> SymbolKind {
        SymbolKind::from_u8(self.kind)
    }

    /// Get the visibility
    pub fn symbol_visibility(&self) -> Visibility {
        Visibility::from_u8(self.visibility)
    }
}

/// Hash function for symbol names using FNV-1a
pub fn hash_symbol_name(name: &str) -> u64 {
    const FNV_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
    const FNV_PRIME: u64 = 0x00000100000001b3;

    let mut hash = FNV_OFFSET_BASIS;
    for byte in name.bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// File header for symbol store
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct SymbolStoreHeader {
    magic: u32,
    version: u32,
    next_symbol_id: u64,
    record_count: u64,
    reserved_1: u64,
    reserved_2: u64,
}

impl SymbolStoreHeader {
    fn new() -> Self {
        Self {
            magic: SYMBOL_STORE_MAGIC,
            version: SYMBOL_STORE_VERSION,
            next_symbol_id: 1, // Start at 1 (0 is invalid)
            record_count: 0,
            reserved_1: 0,
            reserved_2: 0,
        }
    }

    fn validate(&self) -> Result<()> {
        if self.magic != SYMBOL_STORE_MAGIC {
            bail!(
                "Invalid symbol store magic: expected {:#x}, got {:#x}",
                SYMBOL_STORE_MAGIC,
                self.magic
            );
        }
        if self.version != SYMBOL_STORE_VERSION {
            bail!(
                "Unsupported symbol store version: expected {}, got {}",
                SYMBOL_STORE_VERSION,
                self.version
            );
        }
        Ok(())
    }
}

/// Symbol store metrics
#[derive(Debug, Default)]
pub struct SymbolStoreMetrics {
    pub insert_total: AtomicU64,
    pub get_total: AtomicU64,
    pub find_by_name_total: AtomicU64,
    pub insert_ns: AtomicU64,
    pub get_ns: AtomicU64,
    pub find_by_name_ns: AtomicU64,
}

/// Symbol store for code symbols
pub struct SymbolStore {
    /// Base path for storage
    path: PathBuf,
    /// Index file path
    index_path: PathBuf,
    /// Memory-mapped index file
    index_mmap: Arc<Mutex<MmapMut>>,
    /// In-memory symbol cache: symbol_id -> SymbolRec
    symbol_cache: Arc<Mutex<HashMap<u64, SymbolRec>>>,
    /// Name hash index: name_hash -> Vec<symbol_id>
    name_index: Arc<Mutex<HashMap<u64, Vec<u64>>>>,
    /// Node index: node_id -> Vec<symbol_id>
    node_index: Arc<Mutex<HashMap<u64, Vec<u64>>>>,
    /// Cached header
    cached_header: Mutex<SymbolStoreHeader>,
    /// Blob store for content
    blob_store: Arc<BlobStore>,
    /// Side table for linking to nodes
    side_table: Arc<NodeSideTable>,
    /// Metrics
    metrics: SymbolStoreMetrics,
}

impl SymbolStore {
    /// Open or create a symbol store.
    /// If opening existing, tries manifest first for fast index restoration.
    pub fn open<P: AsRef<Path>>(
        path: P,
        blob_store: Arc<BlobStore>,
        side_table: Arc<NodeSideTable>,
    ) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let index_path = path.join("symbol_index.dat");

        if index_path.exists() {
            Self::open_with_manifest(path, blob_store, side_table)
        } else {
            Self::create_new(path, blob_store, side_table)
        }
    }

    /// Create a new empty symbol store
    fn create_new(
        path: PathBuf,
        blob_store: Arc<BlobStore>,
        side_table: Arc<NodeSideTable>,
    ) -> Result<Self> {
        let header = SymbolStoreHeader::new();
        let header_bytes = bytes_of(&header);

        let index_path = path.join("symbol_index.dat");
        let mut index_file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&index_path)
            .with_context(|| format!("Failed to create symbol index at {:?}", index_path))?;
        index_file.write_all(header_bytes)?;
        index_file.sync_all()?;

        let index_mmap = unsafe { MmapMut::map_mut(&index_file)? };

        Ok(Self {
            path,
            index_path,
            index_mmap: Arc::new(Mutex::new(index_mmap)),
            symbol_cache: Arc::new(Mutex::new(HashMap::new())),
            name_index: Arc::new(Mutex::new(HashMap::new())),
            node_index: Arc::new(Mutex::new(HashMap::new())),
            cached_header: Mutex::new(header),
            blob_store,
            side_table,
            metrics: SymbolStoreMetrics::default(),
        })
    }

    /// Open existing symbol store and rebuild indices
    fn open_existing(
        path: PathBuf,
        blob_store: Arc<BlobStore>,
        side_table: Arc<NodeSideTable>,
    ) -> Result<Self> {
        let index_path = path.join("symbol_index.dat");

        let mut index_file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&index_path)
            .with_context(|| format!("Failed to open symbol index at {:?}", index_path))?;

        let mut header_bytes = vec![0u8; std::mem::size_of::<SymbolStoreHeader>()];
        index_file.read_exact(&mut header_bytes)?;
        let header: SymbolStoreHeader = *from_bytes(&header_bytes);
        header.validate()?;

        let index_mmap = unsafe { MmapMut::map_mut(&index_file)? };

        // Rebuild indices from records
        let mut symbol_cache = HashMap::new();
        let mut name_index: HashMap<u64, Vec<u64>> = HashMap::new();
        let mut node_index: HashMap<u64, Vec<u64>> = HashMap::new();
        let header_size = std::mem::size_of::<SymbolStoreHeader>();
        let record_size = std::mem::size_of::<SymbolRec>();

        for i in 0..header.record_count {
            let offset = header_size + (i as usize) * record_size;
            if offset + record_size <= index_mmap.len() {
                let record: &SymbolRec = from_bytes(&index_mmap[offset..offset + record_size]);
                if record.symbol_id != 0 {
                    symbol_cache.insert(record.symbol_id, *record);
                    name_index
                        .entry(record.name_hash)
                        .or_default()
                        .push(record.symbol_id);
                    if record.node_id != 0 {
                        node_index
                            .entry(record.node_id)
                            .or_default()
                            .push(record.symbol_id);
                    }
                }
            }
        }

        Ok(Self {
            path,
            index_path,
            index_mmap: Arc::new(Mutex::new(index_mmap)),
            symbol_cache: Arc::new(Mutex::new(symbol_cache)),
            name_index: Arc::new(Mutex::new(name_index)),
            node_index: Arc::new(Mutex::new(node_index)),
            cached_header: Mutex::new(header),
            blob_store,
            side_table,
            metrics: SymbolStoreMetrics::default(),
        })
    }

    /// Open symbol store using manifest for fast index restoration.
    /// Falls back to O(N) scan if manifest is missing or invalid.
    fn open_with_manifest(
        path: PathBuf,
        blob_store: Arc<BlobStore>,
        side_table: Arc<NodeSideTable>,
    ) -> Result<Self> {
        let manifest_path = path.join(MANIFEST_FILENAME);

        // Try to load from manifest first
        if manifest_path.exists() {
            match Self::load_from_manifest(
                &path,
                &manifest_path,
                blob_store.clone(),
                side_table.clone(),
            ) {
                Ok(store) => {
                    eprintln!("[SymbolStore] Loaded from manifest (fast path)");
                    return Ok(store);
                }
                Err(e) => {
                    eprintln!(
                        "[SymbolStore] Manifest load failed ({}), using O(N) scan",
                        e
                    );
                    // Fall through to slow path
                }
            }
        }

        // Fall back to O(N) scan
        Self::open_existing(path, blob_store, side_table)
    }

    /// Load symbol store using manifest file
    fn load_from_manifest(
        path: &Path,
        manifest_path: &Path,
        blob_store: Arc<BlobStore>,
        side_table: Arc<NodeSideTable>,
    ) -> Result<Self> {
        let manifest = SymbolStoreManifest::load_from(manifest_path)?;

        if !manifest.validate() {
            return Err(anyhow!("Symbol store manifest validation failed"));
        }

        let index_path = path.join("symbol_index.dat");

        let mut index_file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&index_path)
            .with_context(|| format!("Failed to open symbol index at {:?}", index_path))?;

        let mut header_bytes = vec![0u8; std::mem::size_of::<SymbolStoreHeader>()];
        index_file.read_exact(&mut header_bytes)?;
        let header: SymbolStoreHeader = *from_bytes(&header_bytes);
        header.validate()?;

        let index_mmap = unsafe { MmapMut::map_mut(&index_file)? };

        // Restore indices from manifest (O(1) instead of O(N))
        let symbol_cache = manifest.symbol_cache_to_map();
        let name_index = manifest.name_index_to_map();
        let node_index = manifest.node_index_to_map();

        eprintln!(
            "[SymbolStore] Restored {} symbols, {} name entries, {} node entries from manifest",
            symbol_cache.len(),
            name_index.len(),
            node_index.len()
        );

        Ok(Self {
            path: path.to_path_buf(),
            index_path,
            index_mmap: Arc::new(Mutex::new(index_mmap)),
            symbol_cache: Arc::new(Mutex::new(symbol_cache)),
            name_index: Arc::new(Mutex::new(name_index)),
            node_index: Arc::new(Mutex::new(node_index)),
            cached_header: Mutex::new(header),
            blob_store,
            side_table,
            metrics: SymbolStoreMetrics::default(),
        })
    }

    /// Save the current indices to manifest for fast restoration.
    /// Call this during shutdown to persist the indices.
    pub fn save_manifest(&self) -> Result<()> {
        let manifest_path = self.path.join(MANIFEST_FILENAME);
        let symbol_cache = self.symbol_cache.lock();
        let name_index = self.name_index.lock();
        let node_index = self.node_index.lock();
        let manifest = SymbolStoreManifest::new(&*symbol_cache, &*name_index, &*node_index);
        drop(node_index);
        drop(name_index);
        drop(symbol_cache);

        manifest.save_to(&manifest_path)?;
        eprintln!(
            "[SymbolStore] Saved manifest: {} symbols, {} name entries, {} node entries to {:?}",
            manifest.symbol_cache_entries.len(),
            manifest.name_index_entries.len(),
            manifest.node_index_entries.len(),
            manifest_path
        );
        Ok(())
    }

    /// Insert a new symbol
    ///
    /// # Arguments
    /// * `node_id` - Associated node ID (0 if none)
    /// * `name` - Symbol name
    /// * `kind` - Symbol kind
    /// * `visibility` - Visibility level
    /// * `file_path` - Source file path
    /// * `line` - Line number
    /// * `column` - Column number
    /// * `signature` - Optional signature text
    /// * `docs` - Optional documentation text
    /// * `body` - Optional body/implementation text
    ///
    /// # Returns
    /// * Symbol ID
    pub fn insert_symbol(
        &self,
        node_id: u64,
        name: &str,
        kind: SymbolKind,
        visibility: Visibility,
        file_path: &str,
        line: u32,
        column: u32,
        signature: Option<&str>,
        docs: Option<&str>,
        body: Option<&str>,
    ) -> Result<u64> {
        let start = std::time::Instant::now();

        // Compute name hash
        let name_hash = hash_symbol_name(name);

        // Store file path as blob
        let file_blob_id = self.blob_store.store(file_path.as_bytes(), true)?;

        // Store optional content as blobs
        let signature_blob_id = signature
            .map(|s| self.blob_store.store(s.as_bytes(), true))
            .transpose()?
            .unwrap_or(0);

        let docs_blob_id = docs
            .map(|s| self.blob_store.store(s.as_bytes(), true))
            .transpose()?
            .unwrap_or(0);

        let body_blob_id = body
            .map(|s| self.blob_store.store(s.as_bytes(), true))
            .transpose()?
            .unwrap_or(0);

        // Allocate symbol ID
        let mut header = self.cached_header.lock();
        let symbol_id = header.next_symbol_id;
        header.next_symbol_id += 1;
        drop(header);

        // Create symbol record
        let record = SymbolRec {
            symbol_id,
            node_id,
            name_hash,
            kind: kind as u8,
            visibility: visibility as u8,
            _padding: [0; 6],
            file_blob_id,
            line,
            column,
            signature_blob_id,
            docs_blob_id,
            body_blob_id,
        };

        // Write to index
        self.append_record(record)?;

        // Update indices
        {
            let mut symbol_cache = self.symbol_cache.lock();
            symbol_cache.insert(symbol_id, record);
        }
        {
            let mut name_index = self.name_index.lock();
            name_index.entry(name_hash).or_default().push(symbol_id);
        }
        if node_id != 0 {
            let mut node_index = self.node_index.lock();
            node_index.entry(node_id).or_default().push(symbol_id);

            // Update side table
            let storage_ref = match self.side_table.get(node_id) {
                Some(existing) => NodeStorageRef {
                    node_id,
                    blob_id: existing.blob_id,
                    property_blob_id: existing.property_blob_id,
                    symbol_id,
                    tensor_id: existing.tensor_id,
                },
                None => NodeStorageRef {
                    node_id,
                    blob_id: 0,
                    property_blob_id: 0,
                    symbol_id,
                    tensor_id: 0,
                },
            };
            self.side_table.upsert(storage_ref)?;
        }

        // Update header
        let mut header = self.cached_header.lock();
        header.record_count += 1;
        drop(header);
        self.write_header()?;

        // Update metrics
        self.metrics.insert_total.fetch_add(1, Ordering::Relaxed);
        self.metrics
            .insert_ns
            .fetch_add(start.elapsed().as_nanos() as u64, Ordering::Relaxed);

        Ok(symbol_id)
    }

    /// Get a symbol by ID
    pub fn get_symbol(&self, symbol_id: u64) -> Result<SymbolRec> {
        let start = std::time::Instant::now();

        let symbol_cache = self.symbol_cache.lock();
        let result = symbol_cache
            .get(&symbol_id)
            .copied()
            .ok_or_else(|| anyhow!("Symbol not found: {}", symbol_id));

        self.metrics.get_total.fetch_add(1, Ordering::Relaxed);
        self.metrics
            .get_ns
            .fetch_add(start.elapsed().as_nanos() as u64, Ordering::Relaxed);

        result
    }

    /// Find symbols by name hash
    ///
    /// Note: This returns all symbols with matching name hash.
    /// The caller should verify exact name matches if needed.
    pub fn find_by_name_hash(&self, hash: u64) -> Vec<SymbolRec> {
        let start = std::time::Instant::now();

        let name_index = self.name_index.lock();
        let symbol_cache = self.symbol_cache.lock();

        let result: Vec<SymbolRec> = name_index
            .get(&hash)
            .map(|ids| {
                ids.iter()
                    .filter_map(|id| symbol_cache.get(id).copied())
                    .collect()
            })
            .unwrap_or_default();

        self.metrics
            .find_by_name_total
            .fetch_add(1, Ordering::Relaxed);
        self.metrics
            .find_by_name_ns
            .fetch_add(start.elapsed().as_nanos() as u64, Ordering::Relaxed);

        result
    }

    /// Find symbols by exact name
    pub fn find_by_name(&self, name: &str) -> Vec<SymbolRec> {
        let hash = hash_symbol_name(name);
        self.find_by_name_hash(hash)
    }

    /// Find symbols by node ID
    pub fn find_by_node(&self, node_id: u64) -> Vec<SymbolRec> {
        let node_index = self.node_index.lock();
        let symbol_cache = self.symbol_cache.lock();

        node_index
            .get(&node_id)
            .map(|ids| {
                ids.iter()
                    .filter_map(|id| symbol_cache.get(id).copied())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Get the full name of a symbol by reading its file blob
    pub fn get_symbol_file(&self, symbol: &SymbolRec) -> Result<String> {
        let data = self.blob_store.get(symbol.file_blob_id)?;
        String::from_utf8(data).context("File path is not valid UTF-8")
    }

    /// Get the signature of a symbol
    pub fn get_symbol_signature(&self, symbol: &SymbolRec) -> Result<Option<String>> {
        if symbol.signature_blob_id == 0 {
            return Ok(None);
        }
        let data = self.blob_store.get(symbol.signature_blob_id)?;
        Ok(Some(
            String::from_utf8(data).context("Signature is not valid UTF-8")?,
        ))
    }

    /// Get the documentation of a symbol
    pub fn get_symbol_docs(&self, symbol: &SymbolRec) -> Result<Option<String>> {
        if symbol.docs_blob_id == 0 {
            return Ok(None);
        }
        let data = self.blob_store.get(symbol.docs_blob_id)?;
        Ok(Some(
            String::from_utf8(data).context("Docs are not valid UTF-8")?,
        ))
    }

    /// Get the body of a symbol
    pub fn get_symbol_body(&self, symbol: &SymbolRec) -> Result<Option<String>> {
        if symbol.body_blob_id == 0 {
            return Ok(None);
        }
        let data = self.blob_store.get(symbol.body_blob_id)?;
        Ok(Some(
            String::from_utf8(data).context("Body is not valid UTF-8")?,
        ))
    }

    /// Get metrics
    pub fn metrics(&self) -> &SymbolStoreMetrics {
        &self.metrics
    }

    /// Get number of symbols
    pub fn len(&self) -> usize {
        self.symbol_cache.lock().len()
    }

    /// Check if empty
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Append a record to the index file
    ///
    /// # Concurrency Safety
    /// This method is thread-safe because:
    /// 1. Each record has a unique symbol_id allocated atomically under `cached_header` lock
    /// 2. Offset is computed as `header_size + (symbol_id-1) * record_size` - no two threads
    ///    can compute the same offset because symbol_ids are unique and monotonic
    /// 3. The check-then-extend pattern is safe because even with redundant extensions,
    ///    each thread writes to a unique offset
    fn append_record(&self, record: SymbolRec) -> Result<()> {
        let header_size = std::mem::size_of::<SymbolStoreHeader>();
        let record_size = std::mem::size_of::<SymbolRec>();
        let record_index = (record.symbol_id - 1) as usize;
        let offset = header_size + record_index * record_size;

        // Ensure index file has capacity
        // Note: This check-then-extend pattern is safe because:
        // - symbol_id is unique per record (allocated under lock in insert_symbol)
        // - Even if multiple threads extend the file, they write to different offsets
        // - The worst case is redundant file extension, not data corruption
        let current_len = self.index_mmap.lock().len();
        if offset + record_size > current_len {
            self.extend_index((offset + record_size - current_len).max(record_size * 10))?;
        }

        let mut index_mmap = self.index_mmap.lock();
        let record_bytes = bytes_of(&record);
        index_mmap[offset..offset + record_size].copy_from_slice(record_bytes);

        Ok(())
    }

    /// Extend index file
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

    /// Flush all changes to disk
    pub fn flush(&self) -> Result<()> {
        self.write_header()?;
        {
            let index_mmap = self.index_mmap.lock();
            index_mmap.flush()?;
        }
        self.blob_store.flush()?;
        self.side_table.flush()?;

        // Sync file
        let index_file = OpenOptions::new().write(true).open(&self.index_path)?;
        index_file.sync_all()?;

        Ok(())
    }
}

impl Drop for SymbolStore {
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

    fn create_test_stores(temp_dir: &std::path::Path) -> (Arc<BlobStore>, Arc<NodeSideTable>) {
        let blob_store = Arc::new(BlobStore::open(temp_dir.join("blobs")).unwrap());
        let side_table = Arc::new(NodeSideTable::open(temp_dir.join("side_table.dat")).unwrap());
        (blob_store, side_table)
    }

    #[test]
    fn test_insert_and_get_symbol() {
        let temp = tempdir().unwrap();
        let (blob_store, side_table) = create_test_stores(temp.path());
        let store = SymbolStore::open(temp.path(), blob_store, side_table).unwrap();

        let symbol_id = store
            .insert_symbol(
                1, // node_id
                "test_function",
                SymbolKind::Function,
                Visibility::Public,
                "/src/lib.rs",
                42,
                10,
                Some("fn test_function(x: i32) -> i32"),
                Some("A test function"),
                Some("{ x + 1 }"),
            )
            .unwrap();

        assert!(symbol_id > 0);

        // Retrieve symbol
        let symbol = store.get_symbol(symbol_id).unwrap();
        assert_eq!(symbol.symbol_id, symbol_id);
        assert_eq!(symbol.node_id, 1);
        assert_eq!(symbol.symbol_kind(), SymbolKind::Function);
        assert_eq!(symbol.symbol_visibility(), Visibility::Public);
        assert_eq!(symbol.line, 42);
        assert_eq!(symbol.column, 10);
        assert!(symbol.has_signature());
        assert!(symbol.has_docs());
        assert!(symbol.has_body());
    }

    #[test]
    fn test_find_by_name() {
        let temp = tempdir().unwrap();
        let (blob_store, side_table) = create_test_stores(temp.path());
        let store = SymbolStore::open(temp.path(), blob_store, side_table).unwrap();

        // Insert multiple symbols
        store
            .insert_symbol(
                1,
                "foo",
                SymbolKind::Function,
                Visibility::Public,
                "/src/lib.rs",
                1,
                0,
                None,
                None,
                None,
            )
            .unwrap();
        store
            .insert_symbol(
                2,
                "bar",
                SymbolKind::Struct,
                Visibility::Public,
                "/src/lib.rs",
                10,
                0,
                None,
                None,
                None,
            )
            .unwrap();
        store
            .insert_symbol(
                3,
                "foo", // Same name, different location
                SymbolKind::Function,
                Visibility::Private,
                "/src/other.rs",
                5,
                0,
                None,
                None,
                None,
            )
            .unwrap();

        // Find by name
        let results = store.find_by_name("foo");
        assert_eq!(results.len(), 2);

        // Both should have hash collision (same name)
        for symbol in &results {
            assert_eq!(symbol.name_hash, hash_symbol_name("foo"));
        }
    }

    #[test]
    fn test_find_by_node() {
        let temp = tempdir().unwrap();
        let (blob_store, side_table) = create_test_stores(temp.path());
        let store = SymbolStore::open(temp.path(), blob_store, side_table).unwrap();

        // Insert symbols for same node
        store
            .insert_symbol(
                1,
                "method1",
                SymbolKind::Function,
                Visibility::Public,
                "/src/lib.rs",
                1,
                0,
                None,
                None,
                None,
            )
            .unwrap();
        store
            .insert_symbol(
                1, // Same node
                "method2",
                SymbolKind::Function,
                Visibility::Public,
                "/src/lib.rs",
                10,
                0,
                None,
                None,
                None,
            )
            .unwrap();
        store
            .insert_symbol(
                2, // Different node
                "other",
                SymbolKind::Function,
                Visibility::Public,
                "/src/lib.rs",
                20,
                0,
                None,
                None,
                None,
            )
            .unwrap();

        // Find by node
        let results = store.find_by_node(1);
        assert_eq!(results.len(), 2);

        let results = store.find_by_node(2);
        assert_eq!(results.len(), 1);
    }

    #[test]
    fn test_blob_linkage() {
        let temp = tempdir().unwrap();
        let (blob_store, side_table) = create_test_stores(temp.path());
        let store = SymbolStore::open(temp.path(), blob_store, side_table).unwrap();

        let symbol_id = store
            .insert_symbol(
                1,
                "test",
                SymbolKind::Function,
                Visibility::Public,
                "/path/to/file.rs",
                1,
                0,
                Some("fn test()"),
                Some("Documentation"),
                Some("{ body }"),
            )
            .unwrap();

        let symbol = store.get_symbol(symbol_id).unwrap();

        // Retrieve content
        let file = store.get_symbol_file(&symbol).unwrap();
        assert_eq!(file, "/path/to/file.rs");

        let sig = store.get_symbol_signature(&symbol).unwrap();
        assert_eq!(sig, Some("fn test()".to_string()));

        let docs = store.get_symbol_docs(&symbol).unwrap();
        assert_eq!(docs, Some("Documentation".to_string()));

        let body = store.get_symbol_body(&symbol).unwrap();
        assert_eq!(body, Some("{ body }".to_string()));
    }

    #[test]
    fn test_symbol_kinds() {
        let temp = tempdir().unwrap();
        let (blob_store, side_table) = create_test_stores(temp.path());
        let store = SymbolStore::open(temp.path(), blob_store, side_table).unwrap();

        let kinds = vec![
            SymbolKind::Function,
            SymbolKind::Struct,
            SymbolKind::Enum,
            SymbolKind::Trait,
            SymbolKind::Module,
            SymbolKind::Const,
            SymbolKind::Static,
            SymbolKind::TypeAlias,
            SymbolKind::Macro,
        ];

        for (i, kind) in kinds.iter().enumerate() {
            let id = store
                .insert_symbol(
                    i as u64 + 1,
                    &format!("symbol_{}", i),
                    *kind,
                    Visibility::Public,
                    "/src/lib.rs",
                    i as u32,
                    0,
                    None,
                    None,
                    None,
                )
                .unwrap();

            let symbol = store.get_symbol(id).unwrap();
            assert_eq!(symbol.symbol_kind(), *kind);
        }
    }

    #[test]
    fn test_visibility_levels() {
        let temp = tempdir().unwrap();
        let (blob_store, side_table) = create_test_stores(temp.path());
        let store = SymbolStore::open(temp.path(), blob_store, side_table).unwrap();

        let visibilities = vec![
            Visibility::Private,
            Visibility::Crate,
            Visibility::Super,
            Visibility::Public,
            Visibility::Restricted,
        ];

        for (i, vis) in visibilities.iter().enumerate() {
            let id = store
                .insert_symbol(
                    i as u64 + 1,
                    &format!("symbol_{}", i),
                    SymbolKind::Function,
                    *vis,
                    "/src/lib.rs",
                    i as u32,
                    0,
                    None,
                    None,
                    None,
                )
                .unwrap();

            let symbol = store.get_symbol(id).unwrap();
            assert_eq!(symbol.symbol_visibility(), *vis);
        }
    }

    #[test]
    fn test_optional_content() {
        let temp = tempdir().unwrap();
        let (blob_store, side_table) = create_test_stores(temp.path());
        let store = SymbolStore::open(temp.path(), blob_store, side_table).unwrap();

        // Symbol with no optional content
        let id = store
            .insert_symbol(
                1,
                "minimal",
                SymbolKind::Function,
                Visibility::Public,
                "/src/lib.rs",
                1,
                0,
                None,
                None,
                None,
            )
            .unwrap();

        let symbol = store.get_symbol(id).unwrap();
        assert!(!symbol.has_signature());
        assert!(!symbol.has_docs());
        assert!(!symbol.has_body());

        assert!(store.get_symbol_signature(&symbol).unwrap().is_none());
        assert!(store.get_symbol_docs(&symbol).unwrap().is_none());
        assert!(store.get_symbol_body(&symbol).unwrap().is_none());
    }

    #[test]
    fn test_metrics() {
        let temp = tempdir().unwrap();
        let (blob_store, side_table) = create_test_stores(temp.path());
        let store = SymbolStore::open(temp.path(), blob_store, side_table).unwrap();

        store
            .insert_symbol(
                1,
                "test",
                SymbolKind::Function,
                Visibility::Public,
                "/src/lib.rs",
                1,
                0,
                None,
                None,
                None,
            )
            .unwrap();

        store.get_symbol(1).unwrap();
        store.find_by_name_hash(hash_symbol_name("test"));

        assert_eq!(store.metrics.insert_total.load(Ordering::Relaxed), 1);
        assert_eq!(store.metrics.get_total.load(Ordering::Relaxed), 1);
        assert_eq!(store.metrics.find_by_name_total.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn test_hash_symbol_name() {
        // Same name should produce same hash
        let hash1 = hash_symbol_name("foo");
        let hash2 = hash_symbol_name("foo");
        assert_eq!(hash1, hash2);

        // Different names should (likely) produce different hashes
        let hash3 = hash_symbol_name("bar");
        assert_ne!(hash1, hash3);
    }
}
