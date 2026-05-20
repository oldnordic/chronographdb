//! Node Storage Side Table
//!
//! Provides optional storage references for nodes without modifying NodeRec.
//! Uses node_id as primary key. Zero values mean "none".
//!
//! # Concurrency
//!
//! `NodeSideTable` is `Send + Sync` and supports concurrent operations:
//! - `get()` - Read-only, concurrent safe via `index` lock
//! - `upsert()` - For existing records: update under lock. For new records:
//!   serialized via `append_lock` to prevent "compute offset → extend → write" races
//! - `remove()` - Serialized via `index` and `mmap` locks
//!
//! The `append_lock` ensures that new record appends (which require file extension)
//! are serialized, preventing two threads from computing the same file offset.

use anyhow::{anyhow, bail, Context, Result};
use bytemuck::{bytes_of, from_bytes, Pod, Zeroable};
use memmap2::{MmapMut, MmapOptions};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Magic number for side table file validation
const SIDE_TABLE_MAGIC: u32 = 0x5354_4442; // "STDB"

/// File format version
const SIDE_TABLE_VERSION: u32 = 1;

/// Size of each record in bytes
const RECORD_SIZE: usize = std::mem::size_of::<NodeStorageRef>();

/// Manifest filename for fast index restoration
const MANIFEST_FILENAME: &str = "node_side_table_manifest.bin";

/// Manifest for NodeSideTable HashMap index persistence.
/// Eliminates O(N) index rebuilding on startup.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct NodeSideTableManifest {
    /// Format version for backward compatibility
    pub version: u32,
    /// (node_id, file_offset) pairs
    pub index_entries: Vec<(u64, usize)>,
    /// Checksum for integrity verification
    pub checksum: u64,
}

impl NodeSideTableManifest {
    pub const CURRENT_VERSION: u32 = 1;

    /// Create new manifest from HashMap index
    pub fn new(index: &HashMap<u64, usize>) -> Self {
        let mut index_entries: Vec<(u64, usize)> = index.iter().map(|(&k, &v)| (k, v)).collect();
        // Sort for deterministic serialization
        index_entries.sort_by_key(|(k, _)| *k);

        let checksum = Self::compute_checksum(&index_entries);
        Self {
            version: Self::CURRENT_VERSION,
            index_entries,
            checksum,
        }
    }

    /// Convert manifest back to HashMap
    pub fn to_hashmap(&self) -> HashMap<u64, usize> {
        self.index_entries.iter().copied().collect()
    }

    /// Compute deterministic checksum
    fn compute_checksum(entries: &[(u64, usize)]) -> u64 {
        let mut hash: u64 = 0x9e3779b97f4a7c15;
        for (k, v) in entries {
            hash = hash.wrapping_add(*k);
            hash = hash.wrapping_mul(0x9e3779b97f4a7c15);
            hash = hash.wrapping_add(*v as u64);
        }
        hash
    }

    /// Validate manifest integrity
    pub fn validate(&self) -> bool {
        self.version == Self::CURRENT_VERSION
            && self.checksum == Self::compute_checksum(&self.index_entries)
    }

    /// Serialize to bytes
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        bincode::serialize(self).context("Failed to serialize side table manifest")
    }

    /// Deserialize from bytes
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        bincode::deserialize(bytes).context("Failed to deserialize side table manifest")
    }

    /// Save to disk using atomic rename for durability.
    pub fn save_to(&self, path: &Path) -> Result<()> {
        let bytes = self.to_bytes()?;
        crate::storage_new::write_file_atomic(path, &bytes)
            .with_context(|| format!("Failed to write side table manifest to {:?}", path))?;
        Ok(())
    }

    /// Load from disk
    pub fn load_from(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)
            .with_context(|| format!("Failed to read side table manifest from {:?}", path))?;
        Self::from_bytes(&bytes)
    }
}

/// Minimum growth chunk size (4KB) to amortize file extension/remap cost
/// This reduces system calls and remap operations for append-heavy workloads
const MIN_GROWTH_CHUNK: usize = 4096;

/// Storage reference record for a node
/// Primary key is node_id. All ID fields use 0 to mean "none".
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct NodeStorageRef {
    /// Node ID (primary key, matches NodeRec.id)
    pub node_id: u64,
    /// Blob ID for text/source content (0 = none)
    pub blob_id: u64,
    /// Blob ID for properties (0 = none)
    /// Previously named json_blob_id, renamed to reflect binary format support
    pub property_blob_id: u64,
    /// Symbol ID for code symbols (0 = none)
    pub symbol_id: u64,
    /// Tensor ID for KV cache (0 = none)
    pub tensor_id: u64,
}

impl NodeStorageRef {
    /// Create a new storage ref for a node with all references unset
    pub fn new(node_id: u64) -> Self {
        Self {
            node_id,
            blob_id: 0,
            property_blob_id: 0,
            symbol_id: 0,
            tensor_id: 0,
        }
    }

    /// Check if this storage ref has any references set
    pub fn is_empty(&self) -> bool {
        self.blob_id == 0
            && self.property_blob_id == 0
            && self.symbol_id == 0
            && self.tensor_id == 0
    }
}

/// File header for side table
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct SideTableHeader {
    magic: u32,
    version: u32,
    record_count: u64,
    next_node_id: u64,
    reserved_1: u64,
    reserved_2: u64,
    reserved_3: u64,
    reserved_4: u64,
    reserved_5: u64,
}

impl SideTableHeader {
    fn new() -> Self {
        Self {
            magic: SIDE_TABLE_MAGIC,
            version: SIDE_TABLE_VERSION,
            record_count: 0,
            next_node_id: 1,
            reserved_1: 0,
            reserved_2: 0,
            reserved_3: 0,
            reserved_4: 0,
            reserved_5: 0,
        }
    }

    fn validate(&self) -> Result<()> {
        if self.magic != SIDE_TABLE_MAGIC {
            bail!(
                "Invalid side table magic: expected {:#x}, got {:#x}",
                SIDE_TABLE_MAGIC,
                self.magic
            );
        }
        if self.version != SIDE_TABLE_VERSION {
            bail!(
                "Unsupported side table version: expected {}, got {}",
                SIDE_TABLE_VERSION,
                self.version
            );
        }
        Ok(())
    }
}

/// Side table providing storage references for nodes
pub struct NodeSideTable {
    path: PathBuf,
    mmap: Arc<Mutex<MmapMut>>,
    index: Arc<Mutex<HashMap<u64, usize>>>, // node_id -> file offset
    /// Write lock for append operations (ensures exclusive access to offset allocation + write)
    /// This prevents race where two threads get the same offset and overwrite each other's data
    append_lock: Mutex<()>,
}

impl NodeSideTable {
    /// Open or create a side table at the given path.
    /// If opening existing, tries manifest first for fast index restoration.
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        let path = path.as_ref().to_path_buf();

        if path.exists() {
            Self::open_with_manifest(path)
        } else {
            Self::create_new(path)
        }
    }

    /// Create a new empty side table
    fn create_new(path: PathBuf) -> Result<Self> {
        let header = SideTableHeader::new();
        let header_bytes = bytes_of(&header);

        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .with_context(|| format!("Failed to create side table at {:?}", path))?;

        file.write_all(header_bytes)?;
        file.sync_all()?;

        let mmap = unsafe { MmapMut::map_mut(&file)? };

        Ok(Self {
            path,
            mmap: Arc::new(Mutex::new(mmap)),
            index: Arc::new(Mutex::new(HashMap::new())),
            append_lock: Mutex::new(()),
        })
    }

    /// Open an existing side table and rebuild index
    fn open_existing(path: PathBuf) -> Result<Self> {
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .with_context(|| format!("Failed to open side table at {:?}", path))?;

        let mut header_bytes = vec![0u8; std::mem::size_of::<SideTableHeader>()];
        file.read_exact(&mut header_bytes)?;
        let header: SideTableHeader = *from_bytes(&header_bytes);
        header.validate()?;

        let mmap = unsafe { MmapMut::map_mut(&file)? };

        // Rebuild index from existing records
        let mut index = HashMap::new();
        let header_size = std::mem::size_of::<SideTableHeader>();

        for i in 0..header.record_count {
            let offset = header_size + (i as usize) * RECORD_SIZE;
            if offset + RECORD_SIZE <= mmap.len() {
                let record: &NodeStorageRef = from_bytes(&mmap[offset..offset + RECORD_SIZE]);
                if record.node_id != 0 {
                    index.insert(record.node_id, offset);
                }
            }
        }

        Ok(Self {
            path,
            mmap: Arc::new(Mutex::new(mmap)),
            index: Arc::new(Mutex::new(index)),
            append_lock: Mutex::new(()),
        })
    }

    /// Open an existing side table using manifest for fast index restoration.
    /// Falls back to O(N) scan if manifest is missing or invalid.
    fn open_with_manifest(path: PathBuf) -> Result<Self> {
        let manifest_path = path.with_extension("manifest.bin");

        // Try to load from manifest first
        if manifest_path.exists() {
            match Self::load_from_manifest(&path, &manifest_path) {
                Ok(table) => {
                    eprintln!("[NodeSideTable] Loaded from manifest (fast path)");
                    return Ok(table);
                }
                Err(e) => {
                    eprintln!(
                        "[NodeSideTable] Manifest load failed ({}), using O(N) scan",
                        e
                    );
                    // Fall through to slow path
                }
            }
        }

        // Fall back to O(N) scan
        Self::open_existing(path)
    }

    /// Load side table using manifest file
    fn load_from_manifest(table_path: &Path, manifest_path: &Path) -> Result<Self> {
        let manifest = NodeSideTableManifest::load_from(manifest_path)?;

        if !manifest.validate() {
            return Err(anyhow!("Side table manifest validation failed"));
        }

        // Open the table file
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(table_path)
            .with_context(|| format!("Failed to open side table at {:?}", table_path))?;

        let mmap = unsafe { MmapMut::map_mut(&file)? };

        // Restore index from manifest (O(1) instead of O(N))
        let index = manifest.to_hashmap();

        eprintln!(
            "[NodeSideTable] Restored {} index entries from manifest",
            index.len()
        );

        Ok(Self {
            path: table_path.to_path_buf(),
            mmap: Arc::new(Mutex::new(mmap)),
            index: Arc::new(Mutex::new(index)),
            append_lock: Mutex::new(()),
        })
    }

    /// Save the current index to manifest for fast restoration.
    /// Call this during shutdown to persist the index.
    pub fn save_manifest(&self) -> Result<()> {
        let manifest_path = self.path.with_extension("manifest.bin");
        let index = self.index.lock();
        let manifest = NodeSideTableManifest::new(&*index);
        drop(index);

        manifest.save_to(&manifest_path)?;
        eprintln!(
            "[NodeSideTable] Saved manifest: {} entries to {:?}",
            manifest.index_entries.len(),
            manifest_path
        );
        Ok(())
    }

    /// Get storage reference for a node
    pub fn get(&self, node_id: u64) -> Option<NodeStorageRef> {
        let index = self.index.lock();

        if let Some(&offset) = index.get(&node_id) {
            let mmap = self.mmap.lock();
            if offset + RECORD_SIZE <= mmap.len() {
                let record: &NodeStorageRef = from_bytes(&mmap[offset..offset + RECORD_SIZE]);
                return Some(*record);
            }
        }

        None
    }

    /// Insert or update a storage reference
    pub fn upsert(&self, record: NodeStorageRef) -> Result<()> {
        if record.node_id == 0 {
            bail!("Cannot upsert record with node_id=0");
        }

        let mut index = self.index.lock();
        let mut mmap = self.mmap.lock();

        if let Some(&offset) = index.get(&record.node_id) {
            // Update existing record - can do this without append_lock
            // since we're not changing the file structure
            if offset + RECORD_SIZE <= mmap.len() {
                mmap[offset..offset + RECORD_SIZE].copy_from_slice(bytes_of(&record));
                return Ok(());
            }
        }

        // Need to append new record
        // CRITICAL: Use append_lock to prevent race where two threads
        // get the same offset and overwrite each other's data
        drop(mmap); // Release locks before acquiring append_lock
        drop(index);

        let _append_guard = self.append_lock.lock();

        // Now safe to compute offset and write
        let header_size = std::mem::size_of::<SideTableHeader>();
        let (new_offset, needs_extend) = {
            let mmap = self.mmap.lock();
            // Read current record count from header to compute logical data end
            let header: SideTableHeader = *from_bytes(&mmap[0..header_size]);
            let logical_data_end = header_size + (header.record_count as usize) * RECORD_SIZE;
            let required = logical_data_end + RECORD_SIZE;
            (logical_data_end, required > mmap.len())
        };

        // Extend file only if needed while holding append_lock
        if needs_extend {
            self.extend_file(RECORD_SIZE)?;
        }

        // Write record
        {
            let mut mmap = self.mmap.lock();
            let mut index = self.index.lock();

            mmap[new_offset..new_offset + RECORD_SIZE].copy_from_slice(bytes_of(&record));
            index.insert(record.node_id, new_offset);

            // Update header record count
            let header_offset = 0;
            let mut header: SideTableHeader = *from_bytes(&mmap[header_offset..header_size]);
            header.record_count += 1;
            mmap[header_offset..header_size].copy_from_slice(bytes_of(&header));
        }

        Ok(())
    }

    /// Remove a storage reference
    pub fn remove(&self, node_id: u64) -> Result<()> {
        let mut index = self.index.lock();

        if let Some(&offset) = index.get(&node_id) {
            let mut mmap = self.mmap.lock();

            // Zero out the record (mark as deleted)
            let empty = NodeStorageRef::default();
            mmap[offset..offset + RECORD_SIZE].copy_from_slice(bytes_of(&empty));

            index.remove(&node_id);

            // Update header record count
            let header_size = std::mem::size_of::<SideTableHeader>();
            let mut header: SideTableHeader = *from_bytes(&mmap[0..header_size]);
            header.record_count = header.record_count.saturating_sub(1);
            mmap[0..header_size].copy_from_slice(bytes_of(&header));
        }

        Ok(())
    }

    /// Flush changes to disk
    pub fn flush(&self) -> Result<()> {
        let mmap = self.mmap.lock();
        mmap.flush()?;
        Ok(())
    }

    /// Get the number of stored references
    pub fn len(&self) -> usize {
        self.index.lock().len()
    }

    /// Check if empty
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Extend the underlying file by at least the given number of bytes
    ///
    /// Uses chunked growth (minimum 4KB) to amortize file extension and remap costs.
    /// This preserves the file format while reducing system calls for append-heavy workloads.
    fn extend_file(&self, additional_bytes: usize) -> Result<()> {
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.path)
            .with_context(|| {
                format!("Failed to open side table for extension at {:?}", self.path)
            })?;

        let current_len = file.metadata()?.len() as usize;
        // Grow by at least MIN_GROWTH_CHUNK to amortize extension/remap cost
        let growth_amount = additional_bytes.max(MIN_GROWTH_CHUNK);
        let new_len = current_len + growth_amount;
        file.set_len(new_len as u64)?;
        file.sync_all()?;

        // Remap with new size
        let new_mmap = unsafe { MmapMut::map_mut(&file)? };

        let mut mmap = self.mmap.lock();
        *mmap = new_mmap;

        Ok(())
    }
}

impl Drop for NodeSideTable {
    fn drop(&mut self) {
        // Save manifest for fast restoration on next open
        let _ = self.save_manifest();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_create_and_get_empty() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("side_table.dat");

        let table = NodeSideTable::open(&path).unwrap();
        assert!(table.is_empty());
        assert_eq!(table.get(1), None);
    }

    #[test]
    fn test_upsert_and_get() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("side_table.dat");

        let table = NodeSideTable::open(&path).unwrap();

        let record = NodeStorageRef {
            node_id: 42,
            blob_id: 100,
            property_blob_id: 200,
            symbol_id: 300,
            tensor_id: 400,
        };

        table.upsert(record).unwrap();

        let retrieved = table.get(42).unwrap();
        assert_eq!(retrieved.node_id, 42);
        assert_eq!(retrieved.blob_id, 100);
        assert_eq!(retrieved.property_blob_id, 200);
        assert_eq!(retrieved.symbol_id, 300);
        assert_eq!(retrieved.tensor_id, 400);
    }

    #[test]
    fn test_upsert_overwrite() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("side_table.dat");

        let table = NodeSideTable::open(&path).unwrap();

        let record1 = NodeStorageRef {
            node_id: 42,
            blob_id: 100,
            property_blob_id: 0,
            symbol_id: 0,
            tensor_id: 0,
        };
        table.upsert(record1).unwrap();

        let record2 = NodeStorageRef {
            node_id: 42,
            blob_id: 999, // Changed
            property_blob_id: 200,
            symbol_id: 300,
            tensor_id: 400,
        };
        table.upsert(record2).unwrap();

        let retrieved = table.get(42).unwrap();
        assert_eq!(retrieved.blob_id, 999);
        assert_eq!(retrieved.property_blob_id, 200);
    }

    #[test]
    fn test_remove() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("side_table.dat");

        let table = NodeSideTable::open(&path).unwrap();

        let record = NodeStorageRef::new(42);
        table.upsert(record).unwrap();
        assert!(table.get(42).is_some());

        table.remove(42).unwrap();
        assert!(table.get(42).is_none());
    }

    #[test]
    fn test_persistence_reopen() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("side_table.dat");

        // Create and populate
        {
            let table = NodeSideTable::open(&path).unwrap();
            let record = NodeStorageRef {
                node_id: 42,
                blob_id: 100,
                property_blob_id: 200,
                symbol_id: 300,
                tensor_id: 400,
            };
            table.upsert(record).unwrap();
            table.flush().unwrap();
        }

        // Reopen and verify
        {
            let table = NodeSideTable::open(&path).unwrap();
            let retrieved = table.get(42).unwrap();
            assert_eq!(retrieved.node_id, 42);
            assert_eq!(retrieved.blob_id, 100);
            assert_eq!(retrieved.property_blob_id, 200);
            assert_eq!(retrieved.symbol_id, 300);
            assert_eq!(retrieved.tensor_id, 400);
        }
    }

    #[test]
    fn test_multiple_records() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("side_table.dat");

        let table = NodeSideTable::open(&path).unwrap();

        for i in 1..=100 {
            let record = NodeStorageRef {
                node_id: i,
                blob_id: i * 10,
                property_blob_id: i * 100,
                symbol_id: 0,
                tensor_id: 0,
            };
            table.upsert(record).unwrap();
        }

        assert_eq!(table.len(), 100);

        for i in 1..=100 {
            let retrieved = table.get(i).unwrap();
            assert_eq!(retrieved.node_id, i);
            assert_eq!(retrieved.blob_id, i * 10);
        }
    }

    #[test]
    fn test_upsert_zero_node_id_fails() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("side_table.dat");

        let table = NodeSideTable::open(&path).unwrap();
        let record = NodeStorageRef::new(0);

        assert!(table.upsert(record).is_err());
    }

    #[test]
    fn test_is_empty_check() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("side_table.dat");

        let table = NodeSideTable::open(&path).unwrap();
        assert!(table.is_empty());

        let record = NodeStorageRef::new(1);
        table.upsert(record).unwrap();
        assert!(!table.is_empty());

        table.remove(1).unwrap();
        assert!(table.is_empty());
    }

    #[test]
    fn test_save_to_uses_atomic_rename() {
        let temp = tempdir().unwrap();
        let path = temp.path().join("manifest.dat");

        let manifest = NodeSideTableManifest {
            version: NodeSideTableManifest::CURRENT_VERSION,
            index_entries: vec![(42u64, 100usize)],
            checksum: 0,
        };
        manifest.save_to(&path).unwrap();

        // Verify atomic rename: no temp file left behind
        let tmp_path = path.with_extension("tmp");
        assert!(!tmp_path.exists(), "temp file leaked after atomic rename");

        // Roundtrip
        let loaded = NodeSideTableManifest::load_from(&path).unwrap();
        assert_eq!(loaded.index_entries.len(), 1);
        assert_eq!(loaded.index_entries[0], (42, 100));
    }
}
