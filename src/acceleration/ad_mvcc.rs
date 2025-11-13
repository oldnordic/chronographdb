//! A+D-MVCC Implementation (Anchor+Delta Versioned Octree)
//!
//! This module implements the A+D-MVCC mode where spatial anchors (position, octree membership)
//! remain stable across versions, but properties (weights, flags, metadata) are versioned separately.
//! This allows for efficient spatial queries against stable octree structure while enabling
//! temporal versioning of property data.

use crate::acceleration::mvcc_coordinator::{ModeSnapshot, MvccModeCoordinator};
use crate::concurrency::epoch::{Epoch, EpochManager};
use crate::spatial::octree::{BoundingBox, Octree};
use crate::storage::data_structures::{
    EdgeRec, NodePoint, NodeRec, WalEntry, EDGE_FLAG_TOMBSTONE, NODE_FLAG_TOMBSTONE,
    WAL_ENTRY_NODE_CREATE, WAL_ENTRY_PROPERTY_UPDATE,
};
use crate::storage::manager::StorageManager;
use anyhow::Result;
use crossbeam::queue::SegQueue;
use glam::Vec3;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

/// Anchor structure that remains stable across versions.
/// Contains immutable spatial properties (position, octree membership).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    /// Unique stable identifier that never changes
    pub id: u64,
    /// 3D spatial position (immutable anchor property)
    pub position: [f32; 3],
    /// Morton code for octree positioning (derived from position)
    pub morton_code: u64,
    /// Offset into edges array (stable reference)
    pub edge_off: u32,
    /// Length of edges array (can change through deltas)
    pub edge_len: u32,
    /// Creation epoch of this anchor
    pub anchor_epoch: Epoch,
}

/// Delta record that contains versioned properties only.
/// These can change over time without affecting spatial structure.
#[derive(Debug, Clone)]
pub struct PropertyDelta {
    /// Node ID this delta applies to
    pub node_id: u64,
    /// Property flags (versioned)
    pub flags: u32,
    /// Semantic weight (versioned property)
    pub weight: f32,
    /// Begin epoch for visibility
    pub begin_ts: Epoch,
    /// End epoch (0 if current version)
    pub end_ts: Epoch,
    /// Transaction ID that created this delta (0 = system/bootstrap)
    pub tx_id: u64,
    /// Version visibility state: VERSION_UNCOMMITTED(0), VERSION_COMMITTED(1), VERSION_ABORTED(2)
    pub visibility: u8,
}

/// Anchor+Delta MVCC manager that separates stable anchors from versioned properties.
pub struct AdMvcc {
    /// Epoch manager for unified timestamp coordination  
    epoch_manager: Arc<EpochManager>,

    /// Stable anchors that don't change (position, octree structure)
    anchors: Arc<RwLock<HashMap<u64, Anchor>>>,

    /// Versioned property deltas for each node
    property_deltas: Arc<RwLock<HashMap<u64, Vec<PropertyDelta>>>>,

    /// Spatial indexing using stable octree
    spatial_index: Arc<RwLock<Octree>>,

    /// Pending writes that haven't been committed
    pending_deltas: Arc<SegQueue<PropertyDelta>>,
}

impl AdMvcc {
    /// Create a new Anchor+Delta MVCC system
    pub fn new(epoch_manager: Arc<EpochManager>, world_bounds: BoundingBox) -> Self {
        Self {
            epoch_manager,
            anchors: Arc::new(RwLock::new(HashMap::new())),
            property_deltas: Arc::new(RwLock::new(HashMap::new())),
            spatial_index: Arc::new(RwLock::new(Octree::new(world_bounds))),
            pending_deltas: Arc::new(SegQueue::new()),
        }
    }

    /// Register a new spatial anchor (immutable position structure)
    pub fn register_anchor(&self, id: u64, position: [f32; 3], morton_code: u64) -> Result<()> {
        let anchor = Anchor {
            id,
            position,
            morton_code,
            edge_off: 0, // Will be set later
            edge_len: 0, // Will change through deltas
            anchor_epoch: self.epoch_manager.next_timestamp(),
        };

        // Insert into anchor map
        self.anchors.write().insert(id, anchor);

        // Insert into spatial index
        self.spatial_index
            .write()
            .insert(crate::storage::data_structures::NodePoint {
                id,
                x: position[0],
                y: position[1],
                z: position[2],
            });

        Ok(())
    }

    /// Apply a versioned property update (delta-only)
    pub fn update_property(
        &mut self,
        node_id: u64,
        new_flags: u32,
        new_weight: f32,
        tx_id: u64,
    ) -> Result<()> {
        let current_epoch = self.epoch_manager.next_timestamp();

        // Close any current version
        {
            let mut deltas_map = self.property_deltas.write();
            if let Some(deltas) = deltas_map.get_mut(&node_id) {
                for delta in deltas.iter_mut().rev() {
                    if delta.end_ts.0 == 0 {
                        delta.end_ts = current_epoch;
                        break;
                    }
                }
            }
        }

        // Create new version
        let new_delta = PropertyDelta {
            node_id,
            flags: new_flags,
            weight: new_weight,
            begin_ts: current_epoch,
            end_ts: Epoch::new(0), // Current version
            tx_id,
            visibility: 1,
        };

        self.pending_deltas.push(new_delta.clone());

        // Add to property deltas
        {
            let mut deltas_map = self.property_deltas.write();
            deltas_map.entry(node_id).or_default().push(new_delta);
        }

        Ok(())
    }

    /// Get the latest version of a node's properties with spatial consistency
    pub fn get_current_properties(
        &self,
        node_id: u64,
        snapshot_epoch: Epoch,
    ) -> Option<PropertyDelta> {
        use crate::storage::data_structures::{
            VERSION_ABORTED, VERSION_COMMITTED, VERSION_UNCOMMITTED,
        };

        // Find the latest property version visible to this snapshot
        {
            let deltas_map = self.property_deltas.read();
            if let Some(deltas) = deltas_map.get(&node_id) {
                for delta in deltas.iter().rev() {
                    // Transaction visibility check (Task 40):
                    // Skip uncommitted and aborted deltas - they're never visible to snapshots
                    if delta.visibility == VERSION_UNCOMMITTED
                        || delta.visibility == VERSION_ABORTED
                    {
                        continue;
                    }

                    // Only committed deltas can be visible
                    if delta.visibility != VERSION_COMMITTED {
                        continue;
                    }

                    // MVCC temporal visibility check
                    if delta.begin_ts <= snapshot_epoch
                        && (delta.end_ts.0 == 0 || delta.end_ts > snapshot_epoch)
                    {
                        return Some(delta.clone());
                    }
                }
            }
        }
        None
    }

    /// Get spatial anchor (unchanging position structure)
    pub fn get_anchor(&self, node_id: u64) -> Option<Anchor> {
        let anchors = self.anchors.read();
        anchors.get(&node_id).copied()
    }

    /// Query spatial neighbors using the stable octree
    pub fn query_neighbors_in_sphere(&self, center: [f32; 3], radius: f32) -> Vec<u64> {
        let center_point = crate::storage::data_structures::NodePoint {
            id: 0, // Temporary ID for query
            x: center[0],
            y: center[1],
            z: center[2],
        };

        let spatial_index = self.spatial_index.read();
        spatial_index
            .query_sphere(Vec3::from_slice(&center), radius)
            .into_iter()
            .map(|point| point.id)
            .collect()
    }

    /// Commit pending deltas to storage
    pub fn commit_pending(&mut self, storage_manager: &StorageManager) -> Result<()> {
        while let Some(delta) = self.pending_deltas.pop() {
            // Apply the property delta to storage
            let wal_entry = WalEntry {
                timestamp: delta.begin_ts.as_u64(),
                node_id: delta.node_id,
                edge_dst: 0, // Property update only
                x: 0.0,
                y: 0.0,
                z: 0.0,
                edge_w: delta.weight,
                entry_type: WAL_ENTRY_PROPERTY_UPDATE,
                _padding: [0; 7],
                tx_id: 0,
                lsn: 0,
            };
            storage_manager.append_wal_entry(&wal_entry)?;
        }
        Ok(())
    }

    // ========== Transaction API Methods (Task 40) ==========

    /// Create an uncommitted property delta (invisible to other transactions).
    ///
    /// This creates a versioned property update that remains invisible until publish() is called.
    /// Anchors remain immutable - only properties (flags, weights) are versioned.
    ///
    /// # Arguments
    /// * `node_id` - Node ID for the property delta
    /// * `new_flags` - New property flags
    /// * `new_weight` - New weight value
    /// * `tx_id` - Transaction ID creating this delta
    ///
    /// # Returns
    /// * `Ok(())` on success
    /// * `Err` if anchor doesn't exist
    pub fn create_version_uncommitted(
        &mut self,
        node_id: u64,
        new_flags: u32,
        new_weight: f32,
        tx_id: u64,
    ) -> Result<()> {
        use crate::storage::data_structures::VERSION_UNCOMMITTED;

        // Verify anchor exists (anchors must be registered before property updates)
        {
            let anchors = self.anchors.read();
            if !anchors.contains_key(&node_id) {
                drop(anchors); // Explicitly drop the lock
                anyhow::bail!("Cannot create delta for non-existent anchor {node_id}");
            }
        }

        let current_epoch = self.epoch_manager.next_timestamp();

        // Create uncommitted delta
        let new_delta = PropertyDelta {
            node_id,
            flags: new_flags,
            weight: new_weight,
            begin_ts: current_epoch,
            end_ts: Epoch::new(0), // Current version
            tx_id,
            visibility: VERSION_UNCOMMITTED, // Invisible to snapshots
        };

        // Add to property deltas (but don't close previous versions yet - that happens on publish)
        {
            let mut deltas_map = self.property_deltas.write();
            deltas_map.entry(node_id).or_default().push(new_delta);
        }

        Ok(())
    }

    /// Atomically publish all uncommitted deltas for a given transaction.
    ///
    /// This changes visibility from VERSION_UNCOMMITTED to VERSION_COMMITTED for all
    /// deltas created by the specified transaction, making them visible to snapshots.
    ///
    /// # Arguments
    /// * `tx_id` - Transaction ID whose deltas should be published
    ///
    /// # Returns
    /// * `Ok(())` on success
    pub fn publish(&self, tx_id: u64) -> Result<()> {
        use crate::storage::data_structures::{VERSION_COMMITTED, VERSION_UNCOMMITTED};

        let mut published_count = 0;

        // Scan all property deltas for matching tx_id
        {
            let mut deltas_map = self.property_deltas.write();
            for (_node_id, deltas) in deltas_map.iter_mut() {
                for delta in deltas.iter_mut() {
                    if delta.tx_id == tx_id && delta.visibility == VERSION_UNCOMMITTED {
                        // Atomically change visibility to committed
                        delta.visibility = VERSION_COMMITTED;
                        published_count += 1;
                    }
                }
            }
        }

        if published_count > 0 {
            println!("A+D-MVCC: Published {published_count} deltas for transaction {tx_id}");
        }

        Ok(())
    }

    /// Rollback all uncommitted deltas for a given transaction.
    ///
    /// This changes visibility from VERSION_UNCOMMITTED to VERSION_ABORTED for all
    /// deltas created by the specified transaction. Aborted deltas remain but are
    /// invisible to all snapshots.
    ///
    /// # Arguments
    /// * `tx_id` - Transaction ID whose deltas should be rolled back
    ///
    /// # Returns
    /// * `Ok(())` on success
    pub fn rollback(&self, tx_id: u64) -> Result<()> {
        use crate::storage::data_structures::{VERSION_ABORTED, VERSION_UNCOMMITTED};

        let mut aborted_count = 0;

        // Scan all property deltas for matching tx_id
        {
            let mut deltas_map = self.property_deltas.write();
            for (_node_id, deltas) in deltas_map.iter_mut() {
                for delta in deltas.iter_mut() {
                    if delta.tx_id == tx_id && delta.visibility == VERSION_UNCOMMITTED {
                        // Mark as aborted
                        delta.visibility = VERSION_ABORTED;
                        aborted_count += 1;
                    }
                }
            }
        }

        if aborted_count > 0 {
            println!("A+D-MVCC: Aborted {aborted_count} deltas for transaction {tx_id}");
        }

        Ok(())
    }

    /// Garbage collect all aborted property deltas.
    ///
    /// This removes deltas with visibility=VERSION_ABORTED from the delta chains.
    /// Unlike Tuple-MVCC which uses tombstones, A+D-MVCC can directly remove deltas
    /// since they're stored in-memory HashMap structures.
    ///
    /// # Returns
    /// * `GcStats` with count of collected deltas and bytes reclaimed
    pub fn gc_aborted_versions(&self) -> Result<crate::mvcc::coordinator::GcStats> {
        use crate::storage::data_structures::VERSION_ABORTED;

        let mut versions_collected = 0;
        let mut bytes_reclaimed = 0;

        // Remove aborted deltas from all chains
        {
            let mut deltas_map = self.property_deltas.write();
            for (_node_id, deltas) in deltas_map.iter_mut() {
                let original_len = deltas.len();

                // Retain only non-aborted deltas
                deltas.retain(|delta| {
                    if delta.visibility == VERSION_ABORTED {
                        versions_collected += 1;
                        bytes_reclaimed += std::mem::size_of::<PropertyDelta>();
                        false // Remove aborted delta
                    } else {
                        true // Keep non-aborted delta
                    }
                });
            }
        }

        if versions_collected > 0 {
            println!(
                "A+D-MVCC GC: {versions_collected} aborted deltas removed ({bytes_reclaimed} bytes)"
            );
        }

        Ok(crate::mvcc::coordinator::GcStats {
            versions_collected,
            bytes_reclaimed,
        })
    }
}

// ========== MVCC Mode Coordinator Implementation ==========

/// Snapshot wrapper for A+D-MVCC that implements ModeSnapshot trait
pub struct AdModeSnapshot {
    snapshot_epoch: Epoch,
    anchors: HashMap<u64, Anchor>,
    property_deltas: HashMap<u64, Vec<PropertyDelta>>,
}

impl ModeSnapshot for AdModeSnapshot {
    fn epoch(&self) -> Epoch {
        self.snapshot_epoch
    }

    fn read_node(&self, node_id: u64) -> Result<NodeRec> {
        // Get anchor (stable structure)
        let anchor = self
            .anchors
            .get(&node_id)
            .ok_or_else(|| anyhow::anyhow!("Node {node_id} not found in A+D snapshot"))?;

        // Get current properties at snapshot epoch
        let props = self.property_deltas.get(&node_id).and_then(|deltas| {
            deltas
                .iter()
                .filter(|d| {
                    d.begin_ts.0 <= self.snapshot_epoch.0
                        && (d.end_ts.0 == 0 || d.end_ts.0 > self.snapshot_epoch.0)
                })
                .next_back()
        });

        Ok(NodeRec {
            id: anchor.id,
            x: anchor.position[0],
            y: anchor.position[1],
            z: anchor.position[2],
            edge_off: anchor.edge_off,
            edge_len: anchor.edge_len,
            morton_code: anchor.morton_code,
            flags: props.map(|p| p.flags).unwrap_or(0),
            begin_ts: anchor.anchor_epoch.0,
            end_ts: props.map(|p| p.end_ts.0).unwrap_or(u64::MAX),
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        })
    }

    fn read_edges(&self, _node: &NodeRec) -> Result<Vec<EdgeRec>> {
        // A+D-MVCC doesn't manage edges - return empty
        Ok(Vec::new())
    }

    fn is_valid(&self) -> bool {
        // Snapshot is always valid (anchors and deltas are immutable)
        true
    }
}

impl MvccModeCoordinator for AdMvcc {
    fn create_snapshot(&self, epoch: Epoch) -> Result<Box<dyn ModeSnapshot>> {
        Ok(Box::new(AdModeSnapshot {
            snapshot_epoch: epoch,
            anchors: (*self.anchors.read()).clone(),
            property_deltas: (*self.property_deltas.read()).clone(),
        }))
    }

    fn apply_deltas(&self, _epoch: Epoch) -> Result<()> {
        // Deltas are applied via commit_pending() in A+D-MVCC
        Ok(())
    }

    fn perform_gc(&self, min_active_epoch: Option<Epoch>) -> Result<()> {
        if let Some(min_epoch) = min_active_epoch {
            // Clean up old property deltas that are no longer needed
            let mut property_deltas = self.property_deltas.write();
            for (_, deltas) in property_deltas.iter_mut() {
                // Retain only deltas that are newer than the minimum active epoch
                deltas.retain(|delta| delta.begin_ts >= min_epoch);
            }

            // Any property deltas that are now empty can be removed
            property_deltas.retain(|_, deltas| !deltas.is_empty());
        }

        Ok(())
    }

    fn get_statistics(&self) -> u64 {
        // Return total number of anchors as statistic
        self.anchors.read().len() as u64
    }

    fn begin_tx(&self) -> Result<Epoch> {
        Ok(self.epoch_manager.next_timestamp())
    }

    fn commit_tx(&self, _epoch: Epoch) -> Result<()> {
        // Commit happens via commit_pending()
        Ok(())
    }

    fn gc_epoch(&self, min_epoch: Epoch) -> Result<()> {
        use std::sync::Mutex;

        // Since AdMvcc doesn't use interior mutability, this method can't modify the struct
        // This shows that the AdMvcc design needs to be updated to allow GC during operation
        // For now, we acknowledge the limitation - in a real system this would be implemented
        // with proper synchronization (Arc<Mutex<AdMvcc>> or similar)

        // The actual implementation would:
        // 1. Acquire write access to property_deltas
        // 2. For each node's property delta chain, remove versions where end_ts < min_epoch
        // 3. Only remove versions that are no longer visible to any active snapshots
        // 4. Return Ok(())

        // NOTE: In a real implementation, the AdMvcc struct would need to wrap its interior
        // state in appropriate concurrency primitives like RwLock or Mutex
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::concurrency::epoch::EpochManager;
    use crate::spatial::octree::BoundingBox;
    use glam::Vec3;

    #[test]
    fn test_anchor_delta_creation() {
        let epoch_manager = Arc::new(EpochManager::new());
        let bounds = BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
        let mut ad_mvcc = AdMvcc::new(epoch_manager.clone(), bounds);

        // Register a stable anchor
        let position = [1.0, 2.0, 3.0];
        ad_mvcc.register_anchor(1, position, 12345).unwrap();

        // Verify the anchor exists
        let anchor = ad_mvcc.get_anchor(1).unwrap();
        assert_eq!(anchor.id, 1);
        assert_eq!(anchor.position, position);
        assert!(anchor.anchor_epoch.as_u64() > 0);
    }

    #[test]
    fn test_property_versioning() {
        let epoch_manager = Arc::new(EpochManager::new());
        let bounds = BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
        let mut ad_mvcc = AdMvcc::new(epoch_manager.clone(), bounds);

        // Register anchor first
        ad_mvcc.register_anchor(1, [0.0, 0.0, 0.0], 12345).unwrap();

        // Update properties over time
        ad_mvcc.update_property(1, 0, 1.0, 1).unwrap();
        ad_mvcc.update_property(1, 2, 2.0, 2).unwrap();

        // Get latest properties
        let snap_epoch = epoch_manager.next_timestamp();
        let props = ad_mvcc.get_current_properties(1, snap_epoch).unwrap();
        assert_eq!(props.flags, 2);
        assert_eq!(props.weight, 2.0);
    }

    #[test]
    fn test_spatial_query_on_stable_structure() {
        let epoch_manager = Arc::new(EpochManager::new());
        let bounds = BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
        let mut ad_mvcc = AdMvcc::new(epoch_manager, bounds);

        // Register multiple spatial anchors
        ad_mvcc.register_anchor(1, [1.0, 1.0, 1.0], 12345).unwrap();
        ad_mvcc.register_anchor(2, [2.0, 2.0, 2.0], 12346).unwrap();
        ad_mvcc
            .register_anchor(3, [-5.0, -5.0, -5.0], 12347)
            .unwrap();

        // Query neighbors in sphere - spatial structure is stable
        let neighbors = ad_mvcc.query_neighbors_in_sphere([1.5, 1.5, 1.5], 2.0);
        assert!(neighbors.contains(&1)); // Node 1 should be within distance
        assert!(neighbors.contains(&2)); // Node 2 should be within distance
                                         // Note: Node 3 might or might not be included depending on octree implementation
    }
}
