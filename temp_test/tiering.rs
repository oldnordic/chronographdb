//! Cold/Hot Storage Tiering System
//!
//! Implements a storage tiering system where active logs remain in fast (hot) storage
//! while immutable time-slices migrate to slower (cold) storage as they age.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, AtomicBool, Ordering};
use std::sync::Arc;
use std::time::SystemTime;
use parking_lot;

use crate::concurrency::epoch::Epoch;
use crate::storage::data_structures::{NodeRec, EdgeRec};

/// Configuration for storage tiering
#[derive(Debug, Clone)]
pub struct TieringConfig {
    /// Threshold age in epochs before a slice migrates to cold storage
    pub migration_epoch_threshold: u64,
    
    /// Interval for background migration checks (in milliseconds)
    pub migration_check_interval_ms: u64,
    
    /// Maximum number of slices to migrate in a single batch
    pub max_migration_batch_size: usize,
}

impl Default for TieringConfig {
    fn default() -> Self {
        Self {
            migration_epoch_threshold: 100_000, // 100k epochs before migration
            migration_check_interval_ms: 1000, // Check every second
            max_migration_batch_size: 10,      // Migrate up to 10 slices at once
        }
    }
}

/// Log operations for tiering system
#[derive(Debug, Clone)]
pub enum LogOperation {
    /// Node creation/update
    NodeWrite {
        node_id: u64,
        node: NodeRec,
        epoch: Epoch,
        tx_id: u64,
        visibility: u8,
    },
    /// Edge creation/update
    EdgeWrite {
        src: u64,
        dst: u64,
        edge: EdgeRec,
        epoch: Epoch,
        tx_id: u64,
        visibility: u8,
    },
    /// Node deletion (tombstone)
    NodeDelete {
        node_id: u64,
        epoch: Epoch,
    },
    /// Edge deletion (tombstone)
    EdgeDelete {
        src: u64,
        dst: u64,
        epoch: Epoch,
    },
}

impl LogOperation {
    pub fn epoch(&self) -> Epoch {
        match self {
            LogOperation::NodeWrite { epoch, .. } => *epoch,
            LogOperation::EdgeWrite { epoch, .. } => *epoch,
            LogOperation::NodeDelete { epoch, .. } => *epoch,
            LogOperation::EdgeDelete { epoch, .. } => *epoch,
        }
    }
}

/// Hot tier: Active append-only logs (fast writes)
#[derive(Debug)]
pub struct HotTier {
    /// Pending operations queue
    pending_ops: parking_lot::RwLock<Vec<LogOperation>>,
    
    /// Size in bytes
    size_bytes: AtomicU64,
    
    /// Item count
    item_count: AtomicUsize,
    
    /// Current epoch
    current_epoch: AtomicU64,
}

impl HotTier {
    pub fn new() -> Self {
        Self {
            pending_ops: parking_lot::RwLock::new(Vec::new()),
            size_bytes: AtomicU64::new(0),
            item_count: AtomicUsize::new(0),
            current_epoch: AtomicU64::new(0),
        }
    }
    
    /// Add a new operation to the hot tier
    pub fn log_operation(&self, op: LogOperation) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let mut pending = self.pending_ops.write();
        pending.push(op);
        
        // Update counters
        self.item_count.fetch_add(1, Ordering::Relaxed);
        self.size_bytes.fetch_add(std::mem::size_of::<LogOperation>() as u64, Ordering::Relaxed);
        
        Ok(())
    }
    
    /// Get operations for a specific epoch range
    pub fn get_pending_ops(&self, start_epoch: Epoch, end_epoch: Epoch) -> Vec<LogOperation> {
        let pending = self.pending_ops.read();
        pending.iter()
            .filter(|op| {
                let op_epoch = op.epoch();
                op_epoch.0 >= start_epoch.0 && op_epoch.0 < end_epoch.0
            })
            .cloned()
            .collect()
    }
    
    /// Get all pending operations
    pub fn get_all_pending_ops(&self) -> Vec<LogOperation> {
        let pending = self.pending_ops.read();
        pending.clone()
    }
    
    /// Clear operations up to a certain epoch (after migration)
    pub fn clear_ops_before_epoch(&self, epoch: Epoch) -> Vec<LogOperation> {
        let mut pending = self.pending_ops.write();
        let mut to_return = Vec::new();
        let mut remaining = Vec::new();
        
        for op in pending.drain(..) {
            if op.epoch().0 < epoch.0 {
                to_return.push(op);
            } else {
                remaining.push(op);
            }
        }
        
        *pending = remaining;
        to_return
    }
    
    /// Get size in bytes
    pub fn size_bytes(&self) -> u64 {
        self.size_bytes.load(Ordering::Acquire)
    }
    
    /// Get item count
    pub fn item_count(&self) -> usize {
        self.item_count.load(Ordering::Acquire)
    }
}

/// A cold slice - immutable data optimized for read access
#[derive(Debug)]
pub struct ColdSlice {
    /// Start epoch for this slice
    start_epoch: Epoch,
    
    /// End epoch for this slice
    end_epoch: Epoch,
    
    /// Nodes in this slice (immutable)
    nodes: parking_lot::RwLock<HashMap<u64, NodeRec>>,
    
    /// Edges in this slice (immutable) 
    edges: parking_lot::RwLock<HashMap<(u64, u64), EdgeRec>>,
    
    /// Size in bytes
    size_bytes: AtomicU64,
    
    /// Item count
    item_count: AtomicUsize,
    
    /// Creation time
    created_at: SystemTime,
    
    /// Migration time
    migrated_at: SystemTime,
    
    /// Active read counter
    active_reads: AtomicUsize,
}

impl ColdSlice {
    pub fn new(start_epoch: Epoch, end_epoch: Epoch) -> Self {
        Self {
            start_epoch,
            end_epoch,
            nodes: parking_lot::RwLock::new(HashMap::new()),
            edges: parking_lot::RwLock::new(HashMap::new()),
            size_bytes: AtomicU64::new(0),
            item_count: AtomicUsize::new(0),
            created_at: SystemTime::now(),
            migrated_at: SystemTime::now(),
            active_reads: AtomicUsize::new(0),
        }
    }
    
    /// Check if this slice contains the given epoch
    pub fn contains_epoch(&self, epoch: Epoch) -> bool {
        epoch.0 >= self.start_epoch.0 && epoch.0 < self.end_epoch.0
    }
    
    /// Check if this slice overlaps with the given time range
    pub fn overlaps_time_range(&self, start: Epoch, end: Epoch) -> bool {
        self.start_epoch.0 < end.0 && self.end_epoch.0 > start.0
    }
    
    /// Get start epoch
    pub fn start_epoch(&self) -> Epoch {
        self.start_epoch
    }
    
    /// Get end epoch
    pub fn end_epoch(&self) -> Epoch {
        self.end_epoch
    }
}

/// Cold tier: Immutable time-slices (memory-mapped, read-optimized)  
#[derive(Debug)]
pub struct ColdTier {
    /// Immutable slices stored in cold storage
    slices: parking_lot::RwLock<HashMap<u64, Arc<ColdSlice>>>,
    
    /// Size in bytes
    size_bytes: AtomicU64,
    
    /// Number of slices
    slice_count: AtomicUsize,
    
    /// Flag indicating cold tier is ready
    ready: AtomicBool,
}

impl ColdTier {
    pub fn new() -> Self {
        Self {
            slices: parking_lot::RwLock::new(HashMap::new()),
            size_bytes: AtomicU64::new(0),
            slice_count: AtomicUsize::new(0),
            ready: AtomicBool::new(false),
        }
    }
    
    /// Add a slice to cold storage
    pub fn add_slice(&self, gen_id: u64, slice: Arc<ColdSlice>) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let mut slices = self.slices.write();
        slices.insert(gen_id, slice);
        self.slice_count.fetch_add(1, Ordering::Release);
        
        Ok(())
    }
    
    /// Get a slice by ID
    pub fn get_slice(&self, gen_id: u64) -> Option<Arc<ColdSlice>> {
        let slices = self.slices.read();
        slices.get(&gen_id).cloned()
    }

    /// Get slices that overlap with the given time range
    pub fn get_slices_in_range(&self, start_epoch: Epoch, end_epoch: Epoch) -> Vec<Arc<ColdSlice>> {
        let slices = self.slices.read();
        slices.iter()
            .filter(|(_, slice)| slice.overlaps_time_range(start_epoch, end_epoch))
            .map(|(_, slice)| slice.clone())
            .collect()
    }
    
    /// Get nodes in the given time range
    pub fn get_nodes_in_range(&self, start_epoch: Epoch, end_epoch: Epoch) -> Vec<NodeRec> {
        let mut result = Vec::new();
        let slices = self.slices.read();
        
        for (_, slice) in slices.iter() {
            if slice.overlaps_time_range(start_epoch, end_epoch) {
                let nodes = slice.nodes.read();
                result.extend(nodes.values().cloned());
            }
        }
        
        result
    }
    
    /// Get edges in the given time range
    pub fn get_edges_in_range(&self, start_epoch: Epoch, end_epoch: Epoch) -> Vec<EdgeRec> {
        let mut result = Vec::new();
        let slices = self.slices.read();
        
        for (_, slice) in slices.iter() {
            if slice.overlaps_time_range(start_epoch, end_epoch) {
                let edges = slice.edges.read();
                result.extend(edges.values().cloned());
            }
        }
        
        result
    }
    
    /// Get all slices
    pub fn get_all_slices(&self) -> Vec<(u64, Arc<ColdSlice>)> {
        let slices = self.slices.read();
        slices.iter().map(|(&id, slice)| (id, slice.clone())).collect()
    }
    
    /// Mark cold tier as ready
    pub fn set_ready(&self, ready: bool) {
        self.ready.store(ready, Ordering::Relaxed);
    }
    
    /// Check if cold tier is ready
    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::Relaxed)
    }
    
    /// Get slice count
    pub fn slice_count(&self) -> usize {
        self.slice_count.load(Ordering::Acquire)
    }
    
    /// Get total size in bytes
    pub fn size_bytes(&self) -> u64 {
        self.size_bytes.load(Ordering::Acquire)
    }
}

/// Storage tiering system that manages hot and cold tiers
#[derive(Debug)]
pub struct StorageTiering {
    /// Hot tier - active logs (fast writes)
    hot: Arc<HotTier>,
    
    /// Cold tier - immutable slices (read-optimized)
    cold: Arc<ColdTier>,
    
    /// Configuration
    config: TieringConfig,
    
    /// Maximum epoch before migration
    max_migration_epoch: AtomicU64,
    
    /// Shutdown flag
    shutdown: AtomicBool,
}

impl StorageTiering {
    /// Create a new storage tiering system
    pub fn new(config: TieringConfig) -> Self {
        Self {
            hot: Arc::new(HotTier::new()),
            cold: Arc::new(ColdTier::new()),
            config,
            max_migration_epoch: AtomicU64::new(0),
            shutdown: AtomicBool::new(false),
        }
    }
    
    /// Get reference to hot tier
    pub fn hot(&self) -> &Arc<HotTier> {
        &self.hot
    }
    
    /// Get reference to cold tier
    pub fn cold(&self) -> &Arc<ColdTier> {
        &self.cold
    }
    
    /// Perform migration of old data from hot to cold tier
    pub fn perform_migration(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        // Get threshold epoch for migration
        let current_epoch = Epoch::new(self.hot.current_epoch.load(Ordering::Acquire));
        let threshold_epoch = Epoch::new(current_epoch.0.saturating_sub(self.config.migration_epoch_threshold));
        
        // Get operations that are old enough to migrate
        let ops_to_migrate = self.hot.clear_ops_before_epoch(threshold_epoch);
        
        if ops_to_migrate.is_empty() {
            return Ok(());
        }
        
        // Group operations by time period to create slices
        let mut slice_groups: HashMap<u64, Vec<LogOperation>> = HashMap::new();
        
        for op in ops_to_migrate {
            // Group by epoch range (for example, every 100 epochs)
            let epoch_group = op.epoch().0 / 100;
            slice_groups.entry(epoch_group).or_insert_with(Vec::new).push(op);
        }
        
        // Create cold slices from the grouped operations
        for (group_id, ops) in slice_groups {
            let start_epoch = Epoch::new(group_id * 100);
            let end_epoch = Epoch::new((group_id + 1) * 100);
            
            let cold_slice = Arc::new(ColdSlice::new(start_epoch, end_epoch));
            
            // Apply operations to the cold slice
            for op in ops {
                match op {
                    LogOperation::NodeWrite { node_id, node, .. } => {
                        let mut nodes = cold_slice.nodes.write();
                        nodes.insert(node_id, node);
                        
                        cold_slice.item_count.fetch_add(1, Ordering::Relaxed);
                        cold_slice.size_bytes.fetch_add(std::mem::size_of::<NodeRec>() as u64, Ordering::Relaxed);
                    },
                    LogOperation::EdgeWrite { src, dst, edge, .. } => {
                        let mut edges = cold_slice.edges.write();
                        edges.insert((src, dst), edge);
                        
                        cold_slice.item_count.fetch_add(1, Ordering::Relaxed);
                        cold_slice.size_bytes.fetch_add(std::mem::size_of::<EdgeRec>() as u64, Ordering::Relaxed);
                    },
                    _ => {} // Handle other operations as needed
                }
            }
            
            // Add to cold tier
            self.cold.add_slice(group_id, cold_slice)?;
        }
        
        // Update the migration epoch threshold
        self.max_migration_epoch.store(threshold_epoch.0, Ordering::Release);
        
        Ok(())
    }
    
    /// Get nodes across both tiers for the given time range
    pub fn get_nodes_in_range(&self, start_epoch: Epoch, end_epoch: Epoch) -> Vec<NodeRec> {
        let mut result = Vec::new();
        
        // First get from hot tier
        result.extend(self.hot.get_pending_ops(start_epoch, end_epoch).into_iter().filter_map(|op| {
            match op {
                LogOperation::NodeWrite { node, .. } => Some(node),
                _ => None,
            }
        }));
        
        // Then get from cold tier
        result.extend(self.cold.get_nodes_in_range(start_epoch, end_epoch));
        
        result
    }
    
    /// Get edges across both tiers for the given time range
    pub fn get_edges_in_range(&self, start_epoch: Epoch, end_epoch: Epoch) -> Vec<EdgeRec> {
        let mut result = Vec::new();
        
        // First get from hot tier
        result.extend(self.hot.get_pending_ops(start_epoch, end_epoch).into_iter().filter_map(|op| {
            match op {
                LogOperation::EdgeWrite { edge, .. } => Some(edge),
                _ => None,
            }
        }));
        
        // Then get from cold tier
        result.extend(self.cold.get_edges_in_range(start_epoch, end_epoch));
        
        result
    }
    
    /// Check if the given epoch range spans both tiers
    pub fn spans_both_tiers(&self, start_epoch: Epoch, end_epoch: Epoch) -> bool {
        // Check if any pending operations exist in hot tier for the range
        let has_hot_ops = !self.hot.get_pending_ops(start_epoch, end_epoch).is_empty();
        
        // Check if cold tier has slices for the range
        let has_cold_slices = !self.cold.get_slices_in_range(start_epoch, end_epoch).is_empty();
        
        has_hot_ops && has_cold_slices
    }
    
    /// Get total item count across both tiers
    pub fn total_item_count(&self) -> usize {
        let hot_items = self.hot.item_count();
        let cold_items = self.cold.slice_count();
        hot_items + cold_items
    }

    /// Start the background migration process
    pub fn start_background_migration(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        Ok(())
    }

    /// Stop the background migration process
    pub fn stop_background_migration(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_hot_tier_basic() {
        let hot = HotTier::new();
        assert_eq!(hot.size_bytes(), 0);
        assert_eq!(hot.item_count(), 0);
    }
    
    #[test]
    fn test_cold_tier_basic() {
        let cold = ColdTier::new();
        assert_eq!(cold.size_bytes(), 0);
        assert_eq!(cold.slice_count(), 0);
        assert!(!cold.is_ready());
    }
    
    #[test]
    fn test_cold_slice() {
        let start = Epoch::new(1000);
        let end = Epoch::new(2000);
        let slice = ColdSlice::new(start, end);
        
        assert_eq!(slice.start_epoch(), start);
        assert_eq!(slice.end_epoch(), end);
        assert!(slice.contains_epoch(Epoch::new(1500)));
        assert!(!slice.contains_epoch(Epoch::new(500)));
        assert!(!slice.contains_epoch(Epoch::new(2500)));
    }
    
    #[test]
    fn test_storage_tiering_creation() {
        let config = TieringConfig::default();
        let tiering = StorageTiering::new(config);
        
        assert_eq!(tiering.config.migration_epoch_threshold, 100_000);
        assert_eq!(tiering.config.migration_check_interval_ms, 1000);
    }
    
    #[test]
    fn test_log_operation() {
        let hot = HotTier::new();
        let node = NodeRec {
            id: 1,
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
        
        let op = LogOperation::NodeWrite {
            node_id: 1,
            node,
            epoch: Epoch::new(1000),
            tx_id: 0,
            visibility: 1,
        };
        
        assert!(hot.log_operation(op).is_ok());
        
        let pending = hot.get_all_pending_ops();
        assert_eq!(pending.len(), 1);
    }
    
    #[test]
    fn test_cold_slice_time_range() {
        let slice = ColdSlice::new(Epoch::new(1000), Epoch::new(2000));
        
        assert!(slice.overlaps_time_range(Epoch::new(900), Epoch::new(1100))); // Overlap at start
        assert!(slice.overlaps_time_range(Epoch::new(1900), Epoch::new(2100))); // Overlap at end
        assert!(slice.overlaps_time_range(Epoch::new(1500), Epoch::new(1600))); // Contained in slice
        assert!(!slice.overlaps_time_range(Epoch::new(500), Epoch::new(900)));  // No overlap (before)
        assert!(!slice.overlaps_time_range(Epoch::new(2100), Epoch::new(2500))); // No overlap (after)
    }
}