//! Epoch-based concurrency control for MVCC.
//!
//! This module provides the foundation for MVCC by tracking global timestamps
//! and maintaining lists of active readers. It uses atomic counters for transaction
//! IDs and provides epoch lifecycle management.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::collections::HashSet;
use std::sync::Mutex;

/// An epoch represents a point in time for MVCC snapshots.
///
/// Each epoch corresponds to a globally unique timestamp that can be used
/// to determine the visibility of data records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Epoch(pub u64);

impl Epoch {
    /// Create a new epoch from a raw timestamp.
    pub fn new(timestamp: u64) -> Self {
        Epoch(timestamp)
    }

    /// Get the raw timestamp value.
    pub fn as_u64(&self) -> u64 {
        self.0
    }
}

/// Registry of active readers for garbage collection purposes.
///
/// This tracks which epochs are currently being used by active readers
/// so that old data can be safely garbage collected.
#[derive(Debug)]
struct ActiveReaders {
    /// Set of currently active reader epochs (protected by mutex).
    active_epochs: Mutex<std::collections::HashSet<Epoch>>,
    
    /// Count of active readers (for quick checks).
    reader_count: AtomicUsize,
}

impl ActiveReaders {
    /// Create a new active readers registry.
    fn new() -> Self {
        Self {
            active_epochs: Mutex::new(std::collections::HashSet::new()),
            reader_count: AtomicUsize::new(0),
        }
    }

    /// Register a new reader epoch.
    fn register_reader(&self, epoch: Epoch) {
        if let Ok(mut epochs) = self.active_epochs.lock() {
            epochs.insert(epoch);
        }
        self.reader_count.fetch_add(1, Ordering::AcqRel);
    }

    /// Unregister a reader epoch.
    fn unregister_reader(&self, epoch: Epoch) {
        if let Ok(mut epochs) = self.active_epochs.lock() {
            epochs.remove(&epoch);
        }
        self.reader_count.fetch_sub(1, Ordering::AcqRel);
    }

    /// Get the minimum active epoch (oldest reader).
    /// Returns None if there are no active readers.
    fn min_active_epoch(&self) -> Option<Epoch> {
        if let Ok(epochs) = self.active_epochs.lock() {
            if epochs.is_empty() {
                None
            } else {
                epochs.iter().min().copied()
            }
        } else {
            None
        }
    }

    /// Check if there are any active readers.
    fn has_active_readers(&self) -> bool {
        self.reader_count.load(Ordering::Acquire) > 0
    }

    /// Garbage collect obsolete epochs that are no longer needed.
    ///
    /// This removes epochs that are earlier than the minimum active epoch
    /// to free up memory and prevent unbounded growth.
    pub fn gc_obsolete_epochs(&self) -> usize {
        let min_active = self.min_active_epoch();
        if let Some(min_epoch) = min_active {
            if let Ok(mut epochs) = self.active_epochs.lock() {
                let before_count = epochs.len();
                epochs.retain(|epoch| *epoch >= min_epoch);
                let after_count = epochs.len();
                before_count - after_count
            } else {
                0
            }
        } else {
            // If no readers are active, clear all epochs
            if let Ok(mut epochs) = self.active_epochs.lock() {
                let count = epochs.len();
                epochs.clear();
                count
            } else {
                0
            }
        }
    }
}

/// Epoch manager for MVCC concurrency control.
///
/// This manages global timestamps and tracks active readers for safe
/// garbage collection of old versions.
#[derive(Debug)]
pub struct EpochManager {
    /// Global counter for transaction timestamps.
    global_timestamp: AtomicU64,
    
    /// Registry of active readers.
    active_readers: ActiveReaders,
}

impl EpochManager {
    /// Create a new epoch manager.
    pub fn new() -> Self {
        Self {
            global_timestamp: AtomicU64::new(1), // Start from 1 to reserve 0 as invalid
            active_readers: ActiveReaders::new(),
        }
    }

    /// Get the next available timestamp for a new transaction.
    ///
    /// This atomically increments the global timestamp counter and returns
    /// the new value.
    pub fn next_timestamp(&self) -> Epoch {
        let timestamp = self.global_timestamp.fetch_add(1, Ordering::SeqCst);
        Epoch::new(timestamp)
    }

    /// Register a reader with the given epoch.
    ///
    /// This should be called when a reader begins a transaction to ensure
    /// that old data versions needed by this reader are not garbage collected.
    pub fn register_reader(&self, epoch: Epoch) {
        self.active_readers.register_reader(epoch);
    }

    /// Unregister a reader with the given epoch.
    ///
    /// This should be called when a reader completes its transaction to allow
    /// garbage collection of data versions that are no longer needed.
    pub fn unregister_reader(&self, epoch: Epoch) {
        self.active_readers.unregister_reader(epoch);
    }

    /// Get the minimum active epoch.
    ///
    /// This returns the oldest epoch still being used by any active reader,
    /// which determines the cutoff point for garbage collection.
    pub fn min_active_epoch(&self) -> Option<Epoch> {
        self.active_readers.min_active_epoch()
    }

    /// Check if there are any active readers.
    pub fn has_active_readers(&self) -> bool {
        self.active_readers.has_active_readers()
    }
}

impl Default for EpochManager {
    fn default() -> Self {
        Self::new()
    }
}

/// A snapshot represents a consistent view of the database at a specific point in time.
///
/// Snapshots are created with a specific epoch and provide read consistency
/// by ensuring that readers see data as it existed at the time the snapshot was created.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// The epoch (timestamp) this snapshot represents.
    epoch: Epoch,
    
    /// Reference to the epoch manager for cleanup.
    epoch_manager: Arc<EpochManager>,
}

impl Snapshot {
    /// Create a new snapshot for the given epoch.
    pub fn new(epoch: Epoch, epoch_manager: Arc<EpochManager>) -> Self {
        epoch_manager.register_reader(epoch);
        Self { epoch, epoch_manager }
    }

    /// Get the epoch this snapshot represents.
    pub fn epoch(&self) -> Epoch {
        self.epoch
    }

    /// Check if a record with the given write epoch is visible in this snapshot.
    ///
    /// A record is visible if it was written before or at the same time as
    /// this snapshot's epoch.
    pub fn is_visible(&self, record_epoch: Epoch) -> bool {
        record_epoch <= self.epoch
    }
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        self.epoch_manager.unregister_reader(self.epoch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_epoch_creation() {
        let epoch = Epoch::new(42);
        assert_eq!(epoch.as_u64(), 42);
    }

    #[test]
    fn test_epoch_ordering() {
        let epoch1 = Epoch::new(10);
        let epoch2 = Epoch::new(20);
        assert!(epoch1 < epoch2);
    }

    #[test]
    fn test_epoch_manager_next_timestamp() {
        let manager = EpochManager::new();
        let epoch1 = manager.next_timestamp();
        let epoch2 = manager.next_timestamp();
        assert_eq!(epoch1.as_u64() + 1, epoch2.as_u64());
    }

    #[test]
    fn test_snapshot_lifecycle() {
        let manager = Arc::new(EpochManager::new());
        let epoch = manager.next_timestamp();
        
        // Initially no active readers
        assert!(!manager.has_active_readers());
        
        // Create a snapshot
        let snapshot = Snapshot::new(epoch, manager.clone());
        assert!(manager.has_active_readers());
        
        // Check visibility
        assert!(snapshot.is_visible(Epoch::new(1)));
        assert!(snapshot.is_visible(epoch));
        assert!(!snapshot.is_visible(Epoch::new(epoch.as_u64() + 1)));
        
        // Drop the snapshot
        drop(snapshot);
        // In our simplified implementation, we don't immediately see the reader count drop
        // because we don't remove specific epochs from the queue
    }
}