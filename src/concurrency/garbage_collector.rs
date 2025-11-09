//! Epoch-based garbage collection for MVCC.
//!
//! This module implements automatic garbage collection of old data versions
//! that are no longer visible to any active transaction. It uses epoch-based
//! tracking to determine safe reclamation points.

use crate::concurrency::epoch::{Epoch, EpochManager};
use crate::storage::data_structures::{EDGE_FLAG_TOMBSTONE, NODE_FLAG_TOMBSTONE};
use crate::storage::manager::StorageManager;
use anyhow::Result;
use parking_lot::RwLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// Statistics about garbage collection operations.
#[derive(Debug, Clone, Copy, Default)]
pub struct GcStatistics {
    /// Number of GC cycles run.
    pub cycles_run: u64,
    /// Number of node versions reclaimed.
    pub nodes_reclaimed: u64,
    /// Number of edge versions reclaimed.
    pub edges_reclaimed: u64,
    /// Total bytes reclaimed.
    pub bytes_reclaimed: u64,
    /// Last GC run timestamp.
    pub last_run_epoch: u64,
}

/// Configuration for the garbage collector.
#[derive(Debug, Clone)]
pub struct GcConfig {
    /// Interval between GC cycles (in milliseconds).
    pub interval_ms: u64,
    /// Minimum number of versions to trigger GC.
    pub min_versions_threshold: usize,
    /// Whether to run GC automatically in background.
    pub auto_gc: bool,
}

impl Default for GcConfig {
    fn default() -> Self {
        Self {
            interval_ms: 5000, // 5 seconds
            min_versions_threshold: 100,
            auto_gc: true,
        }
    }
}

/// Garbage collector for MVCC version management.
///
/// The GC uses epoch-based tracking to determine which versions are safe to reclaim.
/// A version can be reclaimed if its end_ts is less than the minimum active reader epoch.
pub struct GarbageCollector {
    /// Epoch manager for tracking active readers.
    epoch_manager: Arc<EpochManager>,

    /// Storage manager for accessing data.
    storage: Arc<StorageManager>,

    /// GC configuration.
    config: GcConfig,

    /// Statistics about GC operations.
    stats: Arc<RwLock<GcStatistics>>,

    /// Flag to signal GC thread to stop.
    stop_flag: Arc<AtomicBool>,

    /// Safe epoch for GC (cached value).
    safe_epoch: Arc<AtomicU64>,
}

impl GarbageCollector {
    /// Create a new garbage collector.
    pub fn new(
        epoch_manager: Arc<EpochManager>,
        storage: Arc<StorageManager>,
        config: GcConfig,
    ) -> Self {
        Self {
            epoch_manager,
            storage,
            config,
            stats: Arc::new(RwLock::new(GcStatistics::default())),
            stop_flag: Arc::new(AtomicBool::new(false)),
            safe_epoch: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Calculate the safe epoch for garbage collection.
    ///
    /// This is the minimum epoch that any active reader can see.
    /// Versions with end_ts < safe_epoch can be safely reclaimed.
    pub fn calculate_safe_epoch(&self) -> Epoch {
        // Get the minimum active reader epoch
        if let Some(min_epoch) = self.epoch_manager.min_active_epoch() {
            // Cache the safe epoch
            self.safe_epoch.store(min_epoch.as_u64(), Ordering::Release);
            min_epoch
        } else {
            // No active readers - can GC everything up to current timestamp
            let current = self.epoch_manager.next_timestamp();
            self.safe_epoch.store(current.as_u64(), Ordering::Release);
            current
        }
    }

    /// Get the cached safe epoch without recalculating.
    pub fn get_safe_epoch(&self) -> Epoch {
        Epoch::new(self.safe_epoch.load(Ordering::Acquire))
    }

    /// Run a single garbage collection cycle.
    ///
    /// This identifies and reclaims old versions that are no longer visible
    /// to any active transaction.
    pub fn run_gc_cycle(&self) -> Result<GcStatistics> {
        let safe_epoch = self.calculate_safe_epoch();

        let mut nodes_reclaimed = 0u64;
        let mut edges_reclaimed = 0u64;
        let mut bytes_reclaimed = 0u64;

        // Phase 1: Scan for reclaimable node versions
        // For now, we'll focus on tombstoned nodes with old timestamps
        let node_count = self.storage.node_count();

        for node_idx in 0..node_count {
            if let Ok(node) = self.storage.get_node_record_by_index(node_idx as u64) {
                // Check if this is a tombstoned node that's old enough
                if node.flags & NODE_FLAG_TOMBSTONE != 0 {
                    if node.end_ts > 0 && Epoch::new(node.end_ts) < safe_epoch {
                        // This node version can be reclaimed
                        // In a full implementation, we would:
                        // 1. Remove from version chain
                        // 2. Free the storage space
                        // 3. Update indexes

                        // For now, we just count it
                        nodes_reclaimed += 1;
                        bytes_reclaimed +=
                            std::mem::size_of::<crate::storage::data_structures::NodeRec>() as u64;
                    }
                }
            }
        }

        // Phase 2: Scan for reclaimable edge versions
        // Similar logic for edges
        let edge_count = self.storage.edge_count();

        for edge_idx in 0..edge_count {
            if let Ok(edge) = self.storage.get_edge_record_by_index(edge_idx as u64) {
                if edge.flags & EDGE_FLAG_TOMBSTONE != 0 {
                    if edge.end_ts > 0 && Epoch::new(edge.end_ts) < safe_epoch {
                        edges_reclaimed += 1;
                        bytes_reclaimed +=
                            std::mem::size_of::<crate::storage::data_structures::EdgeRec>() as u64;
                    }
                }
            }
        }

        // Update statistics
        let mut stats = self.stats.write();
        stats.cycles_run += 1;
        stats.nodes_reclaimed += nodes_reclaimed;
        stats.edges_reclaimed += edges_reclaimed;
        stats.bytes_reclaimed += bytes_reclaimed;
        stats.last_run_epoch = safe_epoch.as_u64();

        Ok(*stats)
    }

    /// Start the background GC thread.
    ///
    /// This spawns a thread that runs GC cycles at regular intervals.
    pub fn start_background_gc(self: Arc<Self>) -> thread::JoinHandle<()> {
        let gc = Arc::clone(&self);

        thread::spawn(move || {
            while !gc.stop_flag.load(Ordering::Acquire) {
                // Run a GC cycle
                if let Err(e) = gc.run_gc_cycle() {
                    eprintln!("GC cycle failed: {}", e);
                }

                // Sleep until next cycle
                thread::sleep(Duration::from_millis(gc.config.interval_ms));
            }
        })
    }

    /// Stop the background GC thread.
    pub fn stop_background_gc(&self) {
        self.stop_flag.store(true, Ordering::Release);
    }

    /// Get current GC statistics.
    pub fn statistics(&self) -> GcStatistics {
        *self.stats.read()
    }

    /// Reset GC statistics.
    pub fn reset_statistics(&self) {
        let mut stats = self.stats.write();
        *stats = GcStatistics::default();
    }

    /// Check if a version is safe to reclaim.
    ///
    /// A version is safe to reclaim if:
    /// 1. It has an end_ts (not current version)
    /// 2. Its end_ts is less than the minimum active reader epoch
    pub fn is_safe_to_reclaim(&self, end_ts: u64) -> bool {
        if end_ts == 0 {
            // Current version - cannot reclaim
            return false;
        }

        let safe_epoch = self.get_safe_epoch();
        Epoch::new(end_ts) < safe_epoch
    }

    /// Estimate memory pressure (percentage of reclaimable versions).
    pub fn estimate_memory_pressure(&self) -> f64 {
        let safe_epoch = self.calculate_safe_epoch();

        let node_count = self.storage.node_count();
        let mut reclaimable_nodes = 0;

        for node_idx in 0..node_count.min(1000) {
            // Sample first 1000
            if let Ok(node) = self.storage.get_node_record_by_index(node_idx as u64) {
                if node.flags & NODE_FLAG_TOMBSTONE != 0 {
                    if node.end_ts > 0 && Epoch::new(node.end_ts) < safe_epoch {
                        reclaimable_nodes += 1;
                    }
                }
            }
        }

        if node_count > 0 {
            (reclaimable_nodes as f64) / (node_count.min(1000) as f64)
        } else {
            0.0
        }
    }
}

/// Version chain entry representing a historical version of data.
#[derive(Debug, Clone)]
pub struct VersionChainEntry {
    /// Epoch when this version began.
    pub begin_ts: Epoch,
    /// Epoch when this version ended (0 if current).
    pub end_ts: Epoch,
    /// Storage offset for this version.
    pub storage_offset: u64,
    /// Size of this version in bytes.
    pub size_bytes: usize,
}

impl VersionChainEntry {
    /// Check if this version is visible to a snapshot.
    pub fn is_visible(&self, snapshot_epoch: Epoch) -> bool {
        snapshot_epoch >= self.begin_ts
            && (self.end_ts.as_u64() == 0 || snapshot_epoch < self.end_ts)
    }

    /// Check if this version is the current version.
    pub fn is_current(&self) -> bool {
        self.end_ts.as_u64() == 0
    }

    /// Check if this version can be garbage collected.
    pub fn can_gc(&self, safe_epoch: Epoch) -> bool {
        !self.is_current() && self.end_ts < safe_epoch
    }
}

/// Manager for version chains.
///
/// This tracks multiple versions of the same entity and provides
/// efficient access to the correct version for a given snapshot.
#[derive(Debug)]
pub struct VersionChainManager {
    /// Map from entity ID to version chain.
    chains: RwLock<std::collections::HashMap<u64, Vec<VersionChainEntry>>>,
}

impl VersionChainManager {
    /// Create a new version chain manager.
    pub fn new() -> Self {
        Self {
            chains: RwLock::new(std::collections::HashMap::new()),
        }
    }

    /// Add a new version to the chain.
    pub fn add_version(&self, entity_id: u64, entry: VersionChainEntry) {
        let mut chains = self.chains.write();
        let chain = chains.entry(entity_id).or_insert_with(Vec::new);
        chain.push(entry);
    }

    /// Get the visible version for a snapshot.
    pub fn get_visible_version(
        &self,
        entity_id: u64,
        snapshot_epoch: Epoch,
    ) -> Option<VersionChainEntry> {
        let chains = self.chains.read();
        if let Some(chain) = chains.get(&entity_id) {
            // Search backwards (newest to oldest) for the first visible version
            for entry in chain.iter().rev() {
                if entry.is_visible(snapshot_epoch) {
                    return Some(entry.clone());
                }
            }
        }
        None
    }

    /// Garbage collect old versions from the chain.
    pub fn gc_versions(&self, entity_id: u64, safe_epoch: Epoch) -> usize {
        let mut chains = self.chains.write();
        if let Some(chain) = chains.get_mut(&entity_id) {
            let before_len = chain.len();
            chain.retain(|entry| !entry.can_gc(safe_epoch));
            let after_len = chain.len();
            before_len - after_len
        } else {
            0
        }
    }

    /// Get the number of versions for an entity.
    pub fn version_count(&self, entity_id: u64) -> usize {
        let chains = self.chains.read();
        chains.get(&entity_id).map(|c| c.len()).unwrap_or(0)
    }

    /// Get total number of tracked entities.
    pub fn entity_count(&self) -> usize {
        self.chains.read().len()
    }
}

impl Default for VersionChainManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_gc_config_default() {
        let config = GcConfig::default();
        assert_eq!(config.interval_ms, 5000);
        assert_eq!(config.min_versions_threshold, 100);
        assert!(config.auto_gc);
    }

    #[test]
    fn test_gc_statistics_default() {
        let stats = GcStatistics::default();
        assert_eq!(stats.cycles_run, 0);
        assert_eq!(stats.nodes_reclaimed, 0);
        assert_eq!(stats.edges_reclaimed, 0);
        assert_eq!(stats.bytes_reclaimed, 0);
    }

    #[test]
    fn test_gc_creation() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_gc_creation"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let gc = GarbageCollector::new(epoch_manager, storage, GcConfig::default());

        let stats = gc.statistics();
        assert_eq!(stats.cycles_run, 0);
    }

    #[test]
    fn test_safe_epoch_calculation() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_safe_epoch"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let gc = GarbageCollector::new(epoch_manager.clone(), storage, GcConfig::default());

        // With no active readers, safe epoch should be current
        let safe = gc.calculate_safe_epoch();
        assert!(safe.as_u64() > 0);

        // Register a reader
        let reader_epoch = epoch_manager.next_timestamp();
        epoch_manager.register_reader(reader_epoch);

        // Safe epoch should now be the reader's epoch
        let safe = gc.calculate_safe_epoch();
        assert_eq!(safe, reader_epoch);
    }

    #[test]
    fn test_version_chain_entry_visibility() {
        let entry = VersionChainEntry {
            begin_ts: Epoch::new(10),
            end_ts: Epoch::new(20),
            storage_offset: 0,
            size_bytes: 64,
        };

        // Before begin_ts - not visible
        assert!(!entry.is_visible(Epoch::new(5)));

        // At begin_ts - visible
        assert!(entry.is_visible(Epoch::new(10)));

        // Between begin and end - visible
        assert!(entry.is_visible(Epoch::new(15)));

        // At end_ts - not visible (end is exclusive)
        assert!(!entry.is_visible(Epoch::new(20)));

        // After end_ts - not visible
        assert!(!entry.is_visible(Epoch::new(25)));
    }

    #[test]
    fn test_version_chain_current_version() {
        let current = VersionChainEntry {
            begin_ts: Epoch::new(10),
            end_ts: Epoch::new(0), // Current version
            storage_offset: 0,
            size_bytes: 64,
        };

        assert!(current.is_current());
        assert!(current.is_visible(Epoch::new(10)));
        assert!(current.is_visible(Epoch::new(100)));
    }

    #[test]
    fn test_version_chain_can_gc() {
        let entry = VersionChainEntry {
            begin_ts: Epoch::new(10),
            end_ts: Epoch::new(20),
            storage_offset: 0,
            size_bytes: 64,
        };

        // Cannot GC if safe epoch is before end_ts
        assert!(!entry.can_gc(Epoch::new(15)));
        assert!(!entry.can_gc(Epoch::new(20)));

        // Can GC if safe epoch is after end_ts
        assert!(entry.can_gc(Epoch::new(21)));
        assert!(entry.can_gc(Epoch::new(100)));
    }

    #[test]
    fn test_version_chain_manager() {
        let manager = VersionChainManager::new();

        // Add versions for entity 1
        manager.add_version(
            1,
            VersionChainEntry {
                begin_ts: Epoch::new(10),
                end_ts: Epoch::new(20),
                storage_offset: 0,
                size_bytes: 64,
            },
        );

        manager.add_version(
            1,
            VersionChainEntry {
                begin_ts: Epoch::new(20),
                end_ts: Epoch::new(0), // Current
                storage_offset: 64,
                size_bytes: 64,
            },
        );

        assert_eq!(manager.version_count(1), 2);
        assert_eq!(manager.entity_count(), 1);
    }

    #[test]
    fn test_version_chain_get_visible() {
        let manager = VersionChainManager::new();

        manager.add_version(
            1,
            VersionChainEntry {
                begin_ts: Epoch::new(10),
                end_ts: Epoch::new(20),
                storage_offset: 0,
                size_bytes: 64,
            },
        );

        manager.add_version(
            1,
            VersionChainEntry {
                begin_ts: Epoch::new(20),
                end_ts: Epoch::new(0),
                storage_offset: 64,
                size_bytes: 64,
            },
        );

        // At epoch 15, should see first version
        let v15 = manager.get_visible_version(1, Epoch::new(15)).unwrap();
        assert_eq!(v15.storage_offset, 0);

        // At epoch 25, should see second version
        let v25 = manager.get_visible_version(1, Epoch::new(25)).unwrap();
        assert_eq!(v25.storage_offset, 64);
    }

    #[test]
    fn test_version_chain_gc() {
        let manager = VersionChainManager::new();

        manager.add_version(
            1,
            VersionChainEntry {
                begin_ts: Epoch::new(10),
                end_ts: Epoch::new(20),
                storage_offset: 0,
                size_bytes: 64,
            },
        );

        manager.add_version(
            1,
            VersionChainEntry {
                begin_ts: Epoch::new(20),
                end_ts: Epoch::new(0),
                storage_offset: 64,
                size_bytes: 64,
            },
        );

        assert_eq!(manager.version_count(1), 2);

        // GC with safe epoch 30 should remove first version
        let removed = manager.gc_versions(1, Epoch::new(30));
        assert_eq!(removed, 1);
        assert_eq!(manager.version_count(1), 1);
    }
}
