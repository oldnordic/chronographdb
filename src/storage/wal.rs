// Write-Ahead Log (WAL) Module
//
// Provides durable, crash-safe transaction logging with:
// - Batch fsync operations for performance
// - CRC32 integrity checking for corruption detection
// - Replay logic for crash recovery
// - Truncation after checkpoint
//
// Architecture:
// - Append-only log file
// - Each entry has CRC32 checksum
// - Batch multiple writes before fsync
// - Directory fsync for metadata durability

use std::fs::{File, OpenOptions};
use std::io::{Error, ErrorKind, Read, Result as IoResult, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use parking_lot::Mutex;
use anyhow::{Result, Context};
use bytemuck::{Pod, Zeroable, bytes_of, from_bytes};
use crc32fast::Hasher;

use crate::storage::data_structures::{
    WalEntry, NodeRec, EdgeRec,
    WAL_ENTRY_NODE_CREATE, WAL_ENTRY_NODE_DELETE,
    WAL_ENTRY_EDGE_CREATE, WAL_ENTRY_EDGE_DELETE,
    WAL_ENTRY_PROPERTY_UPDATE,
    WAL_ENTRY_BEGIN_TX, WAL_ENTRY_COMMIT_TX, WAL_ENTRY_ABORT_TX,
};

/// WAL magic number for validation
const WAL_MAGIC: u32 = 0x57414C47; // "WALG"

/// WAL version for backward compatibility
const WAL_VERSION: u32 = 2;  // Incremented for tx_id/lsn schema change

/// WAL file header
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct WalFileHeader {
    magic: u32,
    version: u32,
    entry_count: u64,
    last_checkpoint_lsn: u64,  // Log Sequence Number of last checkpoint
    _padding: [u8; 32],
}

/// WAL entry with CRC32 checksum
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct WalEntryWithCrc {
    entry: WalEntry,
    crc32: u32,
    _padding: u32,  // Alignment
}

impl WalEntryWithCrc {
    /// Create new WAL entry with computed CRC
    fn new(entry: WalEntry) -> Self {
        let crc32 = Self::compute_crc(&entry);
        Self {
            entry,
            crc32,
            _padding: 0,
        }
    }

    /// Compute CRC32 checksum for entry
    fn compute_crc(entry: &WalEntry) -> u32 {
        let mut hasher = Hasher::new();
        hasher.update(bytes_of(entry));
        hasher.finalize()
    }

    /// Verify CRC32 checksum
    fn verify_crc(&self) -> bool {
        Self::compute_crc(&self.entry) == self.crc32
    }
}

/// Write-Ahead Log for durable transaction logging
pub struct Wal {
    file: Arc<Mutex<File>>,
    path: PathBuf,
    dir_path: PathBuf,
    entry_count: Arc<Mutex<u64>>,
    pending_entries: Arc<Mutex<Vec<WalEntryWithCrc>>>,
    batch_size: usize,
}

impl Wal {
    /// Open or create WAL file
    ///
    /// # Arguments
    /// * `path` - Path to WAL file
    /// * `batch_size` - Number of entries to batch before fsync
    pub fn open<P: AsRef<Path>>(path: P, batch_size: usize) -> Result<Self> {
        let path_buf = path.as_ref().to_path_buf();
        let dir_path = path_buf.parent()
            .ok_or_else(|| anyhow::anyhow!("WAL path has no parent directory"))?
            .to_path_buf();

        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .open(&path_buf)
            .context("Failed to open WAL file")?;

        // Check if file is new (size == 0)
        let metadata = file.metadata()
            .context("Failed to get WAL file metadata")?;

        let entry_count = if metadata.len() == 0 {
            // New file - write header
            Self::write_header(&mut file, 0, 0)?;
            0
        } else {
            // Existing file - read header
            let header = Self::read_header(&mut file)?;
            if header.magic != WAL_MAGIC {
                anyhow::bail!("Invalid WAL magic number: expected {:#x}, got {:#x}", WAL_MAGIC, header.magic);
            }
            if header.version != WAL_VERSION {
                anyhow::bail!("Incompatible WAL version: expected {}, got {}", WAL_VERSION, header.version);
            }
            header.entry_count
        };

        Ok(Self {
            file: Arc::new(Mutex::new(file)),
            path: path_buf,
            dir_path,
            entry_count: Arc::new(Mutex::new(entry_count)),
            pending_entries: Arc::new(Mutex::new(Vec::new())),
            batch_size,
        })
    }

    /// Append entry to WAL
    ///
    /// Entry is buffered until batch_size entries are accumulated or flush() is called.
    pub fn append(&self, entry: WalEntry) -> Result<()> {
        let entry_with_crc = WalEntryWithCrc::new(entry);

        let mut pending = self.pending_entries.lock();
        pending.push(entry_with_crc);

        // Auto-flush if batch size reached
        if pending.len() >= self.batch_size {
            drop(pending);
            self.flush()?;
        }

        Ok(())
    }

    /// Flush pending entries to disk with fsync
    ///
    /// Ensures all pending entries are durably written to storage.
    pub fn flush(&self) -> Result<()> {
        let mut pending = self.pending_entries.lock();
        if pending.is_empty() {
            return Ok(());
        }

        let mut file = self.file.lock();
        let mut count = self.entry_count.lock();

        // Seek to end of file
        file.seek(SeekFrom::End(0))
            .context("Failed to seek to end of WAL")?;

        // Write all pending entries
        for entry_with_crc in pending.iter() {
            file.write_all(bytes_of(entry_with_crc))
                .context("Failed to write WAL entry")?;
        }

        // Fsync file data
        file.sync_data()
            .context("Failed to fsync WAL file")?;

        // Update entry count
        *count += pending.len() as u64;

        // Update header with new count
        Self::update_header_entry_count(&mut file, *count)?;

        // Fsync directory to ensure metadata is durable
        Self::fsync_directory(&self.dir_path)?;

        // Clear pending entries
        pending.clear();

        Ok(())
    }

    /// Replay WAL entries from disk
    ///
    /// Returns all valid entries in log sequence order.
    /// Stops at first corrupted entry (partial write or checksum mismatch).
    pub fn replay(&self) -> Result<Vec<WalEntry>> {
        let mut file = self.file.lock();

        // Read header
        let header = Self::read_header(&mut file)?;

        // Calculate expected file size
        let entry_size = std::mem::size_of::<WalEntryWithCrc>();
        let header_size = std::mem::size_of::<WalFileHeader>();
        let expected_size = header_size + (header.entry_count as usize * entry_size);

        // Get actual file size
        let actual_size = file.metadata()
            .context("Failed to get WAL metadata")?
            .len() as usize;

        // Read all entries
        let mut entries = Vec::new();
        file.seek(SeekFrom::Start(header_size as u64))
            .context("Failed to seek past WAL header")?;

        let mut buffer = vec![0u8; entry_size];
        let mut valid_count = 0;

        while let Ok(()) = file.read_exact(&mut buffer) {
            let entry_with_crc: WalEntryWithCrc = *from_bytes(&buffer);

            // Verify CRC
            if !entry_with_crc.verify_crc() {
                // Corruption detected - stop replay
                eprintln!(
                    "WAL corruption detected at entry {}: CRC mismatch (expected {:#x}, got {:#x})",
                    valid_count,
                    WalEntryWithCrc::compute_crc(&entry_with_crc.entry),
                    entry_with_crc.crc32
                );
                break;
            }

            entries.push(entry_with_crc.entry);
            valid_count += 1;
        }

        // Check if we recovered expected number of entries
        if valid_count < header.entry_count {
            eprintln!(
                "WAL replay recovered {} of {} entries (file size: {} bytes, expected: {} bytes)",
                valid_count,
                header.entry_count,
                actual_size,
                expected_size
            );
        }

        Ok(entries)
    }

    /// Truncate WAL after checkpoint
    ///
    /// Removes all entries before checkpoint_lsn and resets file.
    pub fn truncate_after_checkpoint(&self, checkpoint_lsn: u64) -> Result<()> {
        // Flush any pending entries first
        self.flush()?;

        let mut file = self.file.lock();
        let mut count = self.entry_count.lock();

        // For simplicity, we truncate entire file and reset
        // In production, you might keep recent entries
        file.set_len(std::mem::size_of::<WalFileHeader>() as u64)
            .context("Failed to truncate WAL")?;

        file.seek(SeekFrom::Start(0))
            .context("Failed to seek to WAL start")?;

        Self::write_header(&mut file, 0, checkpoint_lsn)?;

        *count = 0;

        // Fsync directory
        Self::fsync_directory(&self.dir_path)?;

        Ok(())
    }

    /// Get current entry count
    pub fn entry_count(&self) -> u64 {
        *self.entry_count.lock()
    }

    /// Get WAL file path
    pub fn path(&self) -> &Path {
        &self.path
    }

    // --- Private Helper Methods ---

    fn write_header(file: &mut File, entry_count: u64, last_checkpoint_lsn: u64) -> Result<()> {
        let header = WalFileHeader {
            magic: WAL_MAGIC,
            version: WAL_VERSION,
            entry_count,
            last_checkpoint_lsn,
            _padding: [0; 32],
        };

        file.seek(SeekFrom::Start(0))
            .context("Failed to seek to WAL start")?;

        file.write_all(bytes_of(&header))
            .context("Failed to write WAL header")?;

        file.sync_data()
            .context("Failed to fsync WAL header")?;

        Ok(())
    }

    fn read_header(file: &mut File) -> Result<WalFileHeader> {
        let mut buffer = [0u8; std::mem::size_of::<WalFileHeader>()];

        file.seek(SeekFrom::Start(0))
            .context("Failed to seek to WAL start")?;

        file.read_exact(&mut buffer)
            .context("Failed to read WAL header")?;

        Ok(*from_bytes(&buffer))
    }

    fn update_header_entry_count(file: &mut File, entry_count: u64) -> Result<()> {
        // Seek to entry_count field in header
        let offset = std::mem::offset_of!(WalFileHeader, entry_count) as u64;

        file.seek(SeekFrom::Start(offset))
            .context("Failed to seek to entry count field")?;

        file.write_all(&entry_count.to_le_bytes())
            .context("Failed to write entry count")?;

        file.sync_data()
            .context("Failed to fsync entry count update")?;

        Ok(())
    }

    fn fsync_directory(path: &Path) -> Result<()> {
        // On Linux/Unix, fsync directory to ensure metadata is durable
        #[cfg(unix)]
        {
            use std::os::unix::io::AsRawFd;
            let dir = std::fs::File::open(path)
                .context("Failed to open directory for fsync")?;
            nix::unistd::fsync(dir.as_raw_fd())
                .context("Failed to fsync directory")?;
        }

        #[cfg(not(unix))]
        {
            // On Windows, directory fsync is not needed
            let _ = path;
        }

        Ok(())
    }
}

/// WAL builder for testing and configuration
pub struct WalBuilder {
    path: PathBuf,
    batch_size: usize,
}

impl WalBuilder {
    pub fn new<P: AsRef<Path>>(path: P) -> Self {
        Self {
            path: path.as_ref().to_path_buf(),
            batch_size: 100, // Default batch size
        }
    }

    pub fn batch_size(mut self, size: usize) -> Self {
        self.batch_size = size;
        self
    }

    pub fn build(self) -> Result<Wal> {
        Wal::open(self.path, self.batch_size)
    }
}

/// Convenience functions for creating WAL entries

pub fn create_node_entry(node: &NodeRec, timestamp: u64) -> WalEntry {
    WalEntry {
        timestamp,
        node_id: node.id,
        edge_dst: 0,
        x: node.x,
        y: node.y,
        z: node.z,
        edge_w: 0.0,
        entry_type: WAL_ENTRY_NODE_CREATE,
        _padding: [0; 7],
        tx_id: 0,  // 0 = auto-commit
        lsn: 0,    // Will be assigned by WAL
    }
}

pub fn delete_node_entry(node_id: u64, timestamp: u64) -> WalEntry {
    WalEntry {
        timestamp,
        node_id,
        edge_dst: 0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
        edge_w: 0.0,
        entry_type: WAL_ENTRY_NODE_DELETE,
        _padding: [0; 7],
        tx_id: 0,  // 0 = auto-commit
        lsn: 0,    // Will be assigned by WAL
    }
}

pub fn create_edge_entry(node_id: u64, edge: &EdgeRec, timestamp: u64) -> WalEntry {
    WalEntry {
        timestamp,
        node_id,
        edge_dst: edge.dst,
        x: 0.0,
        y: 0.0,
        z: 0.0,
        edge_w: edge.w,
        entry_type: WAL_ENTRY_EDGE_CREATE,
        _padding: [0; 7],
        tx_id: 0,  // 0 = auto-commit
        lsn: 0,    // Will be assigned by WAL
    }
}

pub fn delete_edge_entry(node_id: u64, dst_id: u64, timestamp: u64) -> WalEntry {
    WalEntry {
        timestamp,
        node_id,
        edge_dst: dst_id,
        x: 0.0,
        y: 0.0,
        z: 0.0,
        edge_w: 0.0,
        entry_type: WAL_ENTRY_EDGE_DELETE,
        _padding: [0; 7],
        tx_id: 0,  // 0 = auto-commit
        lsn: 0,    // Will be assigned by WAL
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn create_test_wal() -> (Wal, TempDir) {
        let temp_dir = TempDir::new().unwrap();
        let wal_path = temp_dir.path().join("test.wal");
        let wal = Wal::open(&wal_path, 10).unwrap();
        (wal, temp_dir)
    }

    #[test]
    fn test_wal_creation() {
        let (wal, _temp_dir) = create_test_wal();
        assert_eq!(wal.entry_count(), 0);
    }

    #[test]
    fn test_wal_append_and_flush() {
        let (wal, _temp_dir) = create_test_wal();

        let entry = WalEntry {
            timestamp: 1,
            node_id: 100,
            edge_dst: 0,
            x: 1.0,
            y: 2.0,
            z: 3.0,
            edge_w: 0.0,
            entry_type: WAL_ENTRY_NODE_CREATE,
            _padding: [0; 7],
            tx_id: 0,
            lsn: 0,
        };

        wal.append(entry).unwrap();
        wal.flush().unwrap();

        assert_eq!(wal.entry_count(), 1);
    }

    #[test]
    fn test_wal_replay() {
        let (wal, temp_dir) = create_test_wal();

        // Append multiple entries
        for i in 0..5 {
            let entry = WalEntry {
                timestamp: i as u64,
                node_id: 100 + i,
                edge_dst: 0,
                x: i as f32,
                y: i as f32 * 2.0,
                z: i as f32 * 3.0,
                edge_w: 0.0,
                entry_type: WAL_ENTRY_NODE_CREATE,
                _padding: [0; 7],
                tx_id: 0,
                lsn: 0,
            };
            wal.append(entry).unwrap();
        }
        wal.flush().unwrap();

        // Replay entries
        let entries = wal.replay().unwrap();
        assert_eq!(entries.len(), 5);

        for (i, entry) in entries.iter().enumerate() {
            assert_eq!(entry.node_id, 100 + i as u64);
            assert_eq!(entry.x, i as f32);
        }
    }

    #[test]
    fn test_wal_batch_flush() {
        let temp_dir = TempDir::new().unwrap();
        let wal_path = temp_dir.path().join("batch.wal");
        let wal = Wal::open(&wal_path, 3).unwrap(); // Batch size of 3

        // Append 2 entries (should not auto-flush)
        for i in 0..2 {
            let entry = WalEntry {
                timestamp: i,
                node_id: i,
                edge_dst: 0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
                edge_w: 0.0,
                entry_type: WAL_ENTRY_NODE_CREATE,
                _padding: [0; 7],
                tx_id: 0,
                lsn: 0,
            };
            wal.append(entry).unwrap();
        }

        // Entry count should still be 0 (not flushed yet)
        assert_eq!(wal.entry_count(), 0);

        // Append 3rd entry (should trigger auto-flush)
        let entry = WalEntry {
            timestamp: 2,
            node_id: 2,
            edge_dst: 0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            edge_w: 0.0,
            entry_type: WAL_ENTRY_NODE_CREATE,
            _padding: [0; 7],
            tx_id: 0,
            lsn: 0,
        };
        wal.append(entry).unwrap();

        // Now entry count should be 3
        assert_eq!(wal.entry_count(), 3);
    }

    #[test]
    fn test_wal_truncate() {
        let (wal, _temp_dir) = create_test_wal();

        // Append entries
        for i in 0..10 {
            let entry = WalEntry {
                timestamp: i,
                node_id: i,
                edge_dst: 0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
                edge_w: 0.0,
                entry_type: WAL_ENTRY_NODE_CREATE,
                _padding: [0; 7],
                tx_id: 0,
                lsn: 0,
            };
            wal.append(entry).unwrap();
        }
        wal.flush().unwrap();

        assert_eq!(wal.entry_count(), 10);

        // Truncate after checkpoint
        wal.truncate_after_checkpoint(10).unwrap();

        assert_eq!(wal.entry_count(), 0);

        // Replay should return empty
        let entries = wal.replay().unwrap();
        assert_eq!(entries.len(), 0);
    }

    #[test]
    fn test_wal_entry_helpers() {
        let node = NodeRec {
            id: 42,
            morton_code: 0,
            x: 1.0,
            y: 2.0,
            z: 3.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        };

        let entry = create_node_entry(&node, 100);
        assert_eq!(entry.node_id, 42);
        assert_eq!(entry.x, 1.0);
        assert_eq!(entry.entry_type, WAL_ENTRY_NODE_CREATE);

        let del_entry = delete_node_entry(42, 101);
        assert_eq!(del_entry.node_id, 42);
        assert_eq!(del_entry.entry_type, WAL_ENTRY_NODE_DELETE);
    }

    #[test]
    fn test_crc_verification() {
        let entry = WalEntry {
            timestamp: 1,
            node_id: 100,
            edge_dst: 0,
            x: 1.0,
            y: 2.0,
            z: 3.0,
            edge_w: 0.0,
            entry_type: WAL_ENTRY_NODE_CREATE,
            _padding: [0; 7],
            tx_id: 0,
            lsn: 0,
        };

        let entry_with_crc = WalEntryWithCrc::new(entry);
        assert!(entry_with_crc.verify_crc());

        // Corrupt the entry
        let mut corrupted = entry_with_crc;
        corrupted.entry.x = 999.0;
        assert!(!corrupted.verify_crc());
    }
}
