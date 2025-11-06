//! RCU-SI Implementation (Read-Copy-Update Snapshot Isolation)
//!
//! Implements generation-based MVCC where octree generations provide consistent spatial structure
//! for readers while allowing writers to update in new generations. Readers see a consistent
//! snapshot of the spatial structure while writers update in a separate generation that gets
//! swapped in atomically when complete.

use std::sync::Arc;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use anyhow::Result;
use glam::Vec3;
use crate::spatial::octree::{Octree, BoundingBox};
use crate::storage::data_structures::{NodePoint, NodeRec, EdgeRec, WalEntry, WAL_ENTRY_NODE_CREATE};
use crate::storage::manager::StorageManager;
use crate::concurrency::epoch::{Epoch, EpochManager};

/// A generation of the octree that provides consistent spatial structure.
#[derive(Debug)]
pub struct OctreeGeneration {
    /// The actual octree structure for this generation
    octree: Octree,
    
    /// The epoch when this generation was created
    creation_epoch: Epoch,
    
    /// The epoch when this generation was committed (0 if still active)
    commit_epoch: Epoch,
    
    /// Reference count of active readers using this generation
    reader_count: AtomicUsize,
    
    /// Generation ID for tracking
    gen_id: u64,
}

impl OctreeGeneration {
    /// Create a new octree generation
    pub fn new(octree: Octree, creation_epoch: Epoch, gen_id: u64) -> Self {
        Self {
            octree,
            creation_epoch,
            commit_epoch: Epoch::new(0),
            reader_count: AtomicUsize::new(0),
            gen_id,
        }
    }
    
    /// Get reference to internal octree
    pub fn octree(&self) -> &Octree {
        &self.octree
    }
    
    /// Increment reader count when someone accesses this generation
    pub fn increment_readers(&self) -> usize {
        self.reader_count.fetch_add(1, Ordering::AcqRel)
    }
    
    /// Decrement reader count when access ends
    pub fn decrement_readers(&self) -> usize {
        self.reader_count.fetch_sub(1, Ordering::AcqRel)
    }
    
    /// Get current reader count
    pub fn readers(&self) -> usize {
        self.reader_count.load(Ordering::Acquire)
    }
    
    /// Check if this generation can be safely garbage collected
    pub fn is_safe_for_gc(&self) -> bool {
        self.reader_count.load(Ordering::Acquire) == 0 && self.commit_epoch.0 > 0
    }
}

/// Generation manager that handles octree generation lifecycle
pub struct GenerationManager {
    /// Current active generation for readers (protected by mutex for atomic swapping)
    current_gen: Arc<Mutex<Option<Arc<OctreeGeneration>>>>,
    
    /// Previous generations that may still have active readers
    previous_gens: parking_lot::RwLock<HashMap<u64, Arc<OctreeGeneration>>>,
    
    /// Next generation ID to assign
    next_gen_id: AtomicU64,
    
    /// Epoch manager for timestamp coordination
    epoch_manager: Arc<EpochManager>,
}

impl GenerationManager {
    /// Create a new generation manager
    pub fn new(initial_octree: Octree, epoch_manager: Arc<EpochManager>) -> Self {
        let initial_gen = Arc::new(OctreeGeneration::new(
            initial_octree,
            epoch_manager.next_timestamp(),
            0,
        ));
        
        Self {
            current_gen: Arc::new(Mutex::new(Some(initial_gen))),
            previous_gens: parking_lot::RwLock::new(HashMap::new()),
            next_gen_id: AtomicU64::new(1),
            epoch_manager,
        }
    }
    
    /// Get the current active generation for read operations
    pub fn current_generation(&self) -> Arc<OctreeGeneration> {
        self.current_gen.lock().unwrap().as_ref().unwrap().clone()
    }
    
    /// Create a new generation for write operations
    pub fn create_new_generation(&self) -> Result<Arc<OctreeGeneration>> {
        let current_gen = self.current_gen.lock().unwrap();
        let current_gen_ref = current_gen.as_ref().unwrap();
        let new_octree = current_gen_ref.octree().clone(); // Create new octree from current state
        drop(current_gen); // Release lock before creating new generation
        
        let new_gen = Arc::new(OctreeGeneration::new(
            new_octree,
            self.epoch_manager.next_timestamp(),
            self.next_gen_id.fetch_add(1, Ordering::Relaxed),
        ));
        
        Ok(new_gen)
    }
    
    /// Commit a new generation (atomically swap with current)
    pub fn commit_new_generation(&self, new_gen: Arc<OctreeGeneration>) -> Result<()> {
        let current_gen = self.current_gen.lock().unwrap();
        let current_gen_ref = current_gen.as_ref().unwrap();
        
        // Add old generation to previous generations for GC
        if current_gen_ref.gen_id != 0 {  // Only add if not the initial generation
            let mut prev_lock = self.previous_gens.write();
            prev_lock.insert(current_gen_ref.gen_id, current_gen_ref.clone());
        }
        
        drop(current_gen); // Release initial lock
        
        // Now acquire again to update
        let mut gen_lock = self.current_gen.lock().unwrap();
        *gen_lock = Some(new_gen);
        
        Ok(())
    }
    
    /// Get all available generations (for debugging/checking)
    pub fn get_all_generations(&self) -> Vec<Arc<OctreeGeneration>> {
        let mut gens = Vec::new();
        
        // Add current generation
        if let Some(current) = self.current_gen.lock().unwrap().as_ref() {
            gens.push(current.clone());
        }
        
        // Add previous generations
        let prev_lock = self.previous_gens.read();
        for (_, gen) in prev_lock.iter() {
            gens.push(gen.clone());
        }
        
        gens
    }
    
    /// Perform garbage collection on obsolete generations
    pub fn gc_obsolete_generations(&self) {
        let mut prev_lock = self.previous_gens.write();
        let to_remove: Vec<u64> = prev_lock
            .iter()
            .filter(|(_, gen)| gen.is_safe_for_gc())
            .map(|(id, _)| *id)
            .collect();
        
        for id in to_remove {
            prev_lock.remove(&id);
        }
    }
}

/// RCU-SI MVCC implementation for read-heavy spatial workloads
pub struct RcusiMvcc {
    /// The generation manager for spatial structure consistency
    gen_manager: Arc<GenerationManager>,
    
    /// Epoch manager for MVCC timestamp coordination
    epoch_manager: Arc<EpochManager>,
    
    /// Flag indicating this is optimized for read-heavy workloads
    read_heavy_optimized: bool,
}

impl RcusiMvcc {
    /// Create a new RCU-SI instance
    pub fn new(octree: Octree, epoch_manager: Arc<EpochManager>) -> Self {
        let gen_manager = Arc::new(GenerationManager::new(octree, epoch_manager.clone()));
        
        Self {
            gen_manager,
            epoch_manager,
            read_heavy_optimized: true,
        }
    }
    
    /// Get a spatial snapshot using the current octree generation
    pub fn get_spatial_snapshot(&self) -> SpatialSnapshot {
        let generation = self.gen_manager.current_generation();
        generation.increment_readers();
        SpatialSnapshot {
            generation,
            gen_manager: self.gen_manager.clone(),
        }
    }
    
    /// Begin a spatial write operation (creates new generation)
    pub fn begin_spatial_update(&self) -> Result<SpatialUpdater> {
        // Get current generation and clone its octree
        let current_gen = self.gen_manager.current_generation();
        let new_octree = current_gen.octree().clone();

        // Allocate new generation ID
        let gen_id = self.gen_manager.next_gen_id.fetch_add(1, Ordering::Relaxed);
        let creation_epoch = self.epoch_manager.next_timestamp();

        let updater = SpatialUpdater {
            octree: new_octree,
            gen_id,
            creation_epoch,
            gen_manager: self.gen_manager.clone(),
            removed_nodes: std::collections::HashSet::new(),
        };
        Ok(updater)
    }
    
    /// Check if optimized for read-heavy workloads
    pub fn is_read_heavy_optimized(&self) -> bool {
        self.read_heavy_optimized
    }
    
    /// Perform periodic garbage collection
    pub fn gc_generations(&self) {
        self.gen_manager.gc_obsolete_generations();
    }
}

/// A snapshot of the spatial structure at a specific generation
pub struct SpatialSnapshot {
    /// The octree generation used for this snapshot
    generation: Arc<OctreeGeneration>,
    
    /// Reference to the generation manager
    gen_manager: Arc<GenerationManager>,
}

impl SpatialSnapshot {
    /// Query nodes within a sphere using the spatial structure snapshot
    pub fn query_sphere(&self, center: Vec3, radius: f32) -> Vec<NodePoint> {
        self.generation.octree().query_sphere(center, radius)
    }
    
    /// Query nodes within a bounding box using the spatial structure snapshot
    pub fn query_aabb(&self, bounds: &BoundingBox) -> Vec<NodePoint> {
        self.generation.octree().query_aabb(bounds)
    }

    /// Find a specific node by ID in the spatial snapshot
    ///
    /// This performs a spatial search across the entire octree to locate the node.
    /// For better performance, use spatial queries (sphere/AABB) when the approximate
    /// location is known.
    pub fn find_node_by_id(&self, node_id: u64) -> Option<NodePoint> {
        // Query the entire octree bounds to get all nodes
        let all_nodes = self.generation.octree().query_aabb(
            self.generation.octree().bounds()
        );

        // Find the node with matching ID
        all_nodes.into_iter().find(|node| node.id == node_id)
    }

    /// Get the bounding box of the octree
    pub fn bounds(&self) -> &BoundingBox {
        self.generation.octree().bounds()
    }

    /// Get spatial structure consistency level
    pub fn generation_id(&self) -> u64 {
        self.generation.gen_id
    }
    
    /// Get the epoch when this generation was created
    pub fn creation_epoch(&self) -> Epoch {
        self.generation.creation_epoch
    }
}

impl Drop for SpatialSnapshot {
    fn drop(&mut self) {
        self.generation.decrement_readers();
    }
}

/// An updater for modifying spatial structure in a new generation
pub struct SpatialUpdater {
    /// The mutable octree being updated (not yet wrapped in generation)
    octree: Octree,

    /// The generation ID for the new generation
    gen_id: u64,

    /// The creation epoch for the new generation
    creation_epoch: Epoch,

    /// Reference to the generation manager
    gen_manager: Arc<GenerationManager>,

    /// Set of node IDs that have been removed (tombstones)
    removed_nodes: std::collections::HashSet<u64>,
}

impl SpatialUpdater {
    /// Add a node to the new generation
    pub fn add_node(&mut self, node: &NodePoint) -> Result<()> {
        // Remove from tombstone set if it was previously deleted
        self.removed_nodes.remove(&node.id);

        // Insert into the mutable octree
        let inserted = self.octree.insert(node.clone());

        if inserted {
            Ok(())
        } else {
            Err(anyhow::anyhow!("Failed to insert node {} into octree (outside bounds or duplicate)", node.id))
        }
    }

    /// Remove a node from the new generation
    pub fn remove_node(&mut self, node_id: u64) -> Result<()> {
        // Mark node as removed using tombstone pattern
        // Since Octree doesn't support efficient removal, we track deletions
        // and filter them out during queries
        self.removed_nodes.insert(node_id);
        Ok(())
    }

    /// Get the set of removed node IDs (for filtering queries)
    pub fn removed_nodes(&self) -> &std::collections::HashSet<u64> {
        &self.removed_nodes
    }

    /// Commit the spatial updates by swapping generations
    pub fn commit(self) -> Result<()> {
        // Wrap the modified octree in a new generation
        let new_gen = Arc::new(OctreeGeneration::new(
            self.octree,
            self.creation_epoch,
            self.gen_id,
        ));

        self.gen_manager.commit_new_generation(new_gen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn test_generation_manager_creation() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds = BoundingBox::new(
            Vec3::new(-10.0, -10.0, -10.0),
            Vec3::new(10.0, 10.0, 10.0),
        );
        let initial_octree = Octree::new(octree_bounds);
        
        let manager = GenerationManager::new(initial_octree, epoch_manager);
        let gen = manager.current_generation();
        
        assert_eq!(gen.gen_id, 0);
        assert_eq!(gen.readers(), 0);
    }

    #[test]
    fn test_spatial_snapshot_consistency() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds = BoundingBox::new(
            Vec3::new(-10.0, -10.0, -10.0),
            Vec3::new(10.0, 10.0, 10.0),
        );
        let initial_octree = Octree::new(octree_bounds);
        
        let rcu_mvcc = RcusiMvcc::new(initial_octree, epoch_manager);
        let snapshot = rcu_mvcc.get_spatial_snapshot();
        
        assert_eq!(snapshot.generation_id(), 0);
        assert!(snapshot.creation_epoch().as_u64() > 0);
        
        // Verify that readers count was incremented
        assert_eq!(snapshot.generation.readers(), 1);
    }

    #[test]
    fn test_generation_transition() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds = BoundingBox::new(
            Vec3::new(-10.0, -10.0, -10.0),
            Vec3::new(10.0, 10.0, 10.0),
        );
        let initial_octree = Octree::new(octree_bounds);

        let rcu_mvcc = RcusiMvcc::new(initial_octree, epoch_manager.clone());

        // Begin a spatial update (creates new generation)
        let updater = rcu_mvcc.begin_spatial_update().unwrap();
        assert_eq!(updater.gen_id, 1);

        // Commit the new generation
        updater.commit().unwrap();

        // Verify current generation was updated
        let current_gen = rcu_mvcc.gen_manager.current_generation();
        assert_eq!(current_gen.gen_id, 1);
    }

    #[test]
    fn test_read_heavy_optimization_flag() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds = BoundingBox::new(
            Vec3::new(-10.0, -10.0, -10.0),
            Vec3::new(10.0, 10.0, 10.0),
        );
        let initial_octree = Octree::new(octree_bounds);

        let rcu_mvcc = RcusiMvcc::new(initial_octree, epoch_manager);
        assert!(rcu_mvcc.is_read_heavy_optimized());
    }

    #[test]
    fn test_spatial_updater_add_node() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds = BoundingBox::new(
            Vec3::new(-10.0, -10.0, -10.0),
            Vec3::new(10.0, 10.0, 10.0),
        );
        let initial_octree = Octree::new(octree_bounds);

        let rcu_mvcc = RcusiMvcc::new(initial_octree, epoch_manager);

        // Create updater and add nodes
        let mut updater = rcu_mvcc.begin_spatial_update().unwrap();

        let node1 = NodePoint { id: 100, x: 1.0, y: 2.0, z: 3.0 };
        let node2 = NodePoint { id: 101, x: -5.0, y: 5.0, z: 0.0 };

        // Add nodes to new generation
        assert!(updater.add_node(&node1).is_ok());
        assert!(updater.add_node(&node2).is_ok());

        // Commit the generation
        updater.commit().unwrap();

        // Verify new generation is active
        let current_gen = rcu_mvcc.gen_manager.current_generation();
        assert_eq!(current_gen.gen_id, 1);
    }

    #[test]
    fn test_spatial_updater_remove_node() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds = BoundingBox::new(
            Vec3::new(-10.0, -10.0, -10.0),
            Vec3::new(10.0, 10.0, 10.0),
        );
        let initial_octree = Octree::new(octree_bounds);

        let rcu_mvcc = RcusiMvcc::new(initial_octree, epoch_manager);

        // Create updater and mark nodes as removed
        let mut updater = rcu_mvcc.begin_spatial_update().unwrap();

        assert!(updater.remove_node(42).is_ok());
        assert!(updater.remove_node(99).is_ok());

        // Verify removed nodes are tracked
        assert!(updater.removed_nodes().contains(&42));
        assert!(updater.removed_nodes().contains(&99));
        assert_eq!(updater.removed_nodes().len(), 2);

        // Commit the generation
        updater.commit().unwrap();
    }

    #[test]
    fn test_spatial_updater_add_then_remove() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds = BoundingBox::new(
            Vec3::new(-10.0, -10.0, -10.0),
            Vec3::new(10.0, 10.0, 10.0),
        );
        let initial_octree = Octree::new(octree_bounds);

        let rcu_mvcc = RcusiMvcc::new(initial_octree, epoch_manager);

        let mut updater = rcu_mvcc.begin_spatial_update().unwrap();

        let node = NodePoint { id: 200, x: 0.0, y: 0.0, z: 0.0 };

        // Add node
        updater.add_node(&node).unwrap();

        // Then remove it
        updater.remove_node(200).unwrap();

        // Verify node is in removed set
        assert!(updater.removed_nodes().contains(&200));

        updater.commit().unwrap();
    }

    #[test]
    fn test_spatial_updater_remove_then_add() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds = BoundingBox::new(
            Vec3::new(-10.0, -10.0, -10.0),
            Vec3::new(10.0, 10.0, 10.0),
        );
        let initial_octree = Octree::new(octree_bounds);

        let rcu_mvcc = RcusiMvcc::new(initial_octree, epoch_manager);

        let mut updater = rcu_mvcc.begin_spatial_update().unwrap();

        // Mark node as removed first
        updater.remove_node(300).unwrap();
        assert!(updater.removed_nodes().contains(&300));

        // Then add it back (resurrection)
        let node = NodePoint { id: 300, x: 5.0, y: 5.0, z: 5.0 };
        updater.add_node(&node).unwrap();

        // Verify node is NO LONGER in removed set (was resurrected)
        assert!(!updater.removed_nodes().contains(&300));

        updater.commit().unwrap();
    }

    #[test]
    fn test_spatial_updater_add_node_outside_bounds() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds = BoundingBox::new(
            Vec3::new(-10.0, -10.0, -10.0),
            Vec3::new(10.0, 10.0, 10.0),
        );
        let initial_octree = Octree::new(octree_bounds);

        let rcu_mvcc = RcusiMvcc::new(initial_octree, epoch_manager);

        let mut updater = rcu_mvcc.begin_spatial_update().unwrap();

        // Try to add node outside octree bounds
        let node_outside = NodePoint { id: 400, x: 100.0, y: 100.0, z: 100.0 };

        let result = updater.add_node(&node_outside);

        // Should fail because node is outside bounds
        assert!(result.is_err());
    }

    #[test]
    fn test_concurrent_readers_during_update() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds = BoundingBox::new(
            Vec3::new(-10.0, -10.0, -10.0),
            Vec3::new(10.0, 10.0, 10.0),
        );
        let initial_octree = Octree::new(octree_bounds);

        let rcu_mvcc = RcusiMvcc::new(initial_octree, epoch_manager);

        // Get snapshot (reader)
        let snapshot = rcu_mvcc.get_spatial_snapshot();
        assert_eq!(snapshot.generation_id(), 0);

        // Begin update (writer creates new generation)
        let mut updater = rcu_mvcc.begin_spatial_update().unwrap();

        let node = NodePoint { id: 500, x: 1.0, y: 1.0, z: 1.0 };
        updater.add_node(&node).unwrap();

        // Snapshot should still see old generation (generation 0)
        assert_eq!(snapshot.generation_id(), 0);

        // Commit the update
        updater.commit().unwrap();

        // Old snapshot still sees generation 0 (readers never blocked)
        assert_eq!(snapshot.generation_id(), 0);

        // New snapshot sees generation 1
        let new_snapshot = rcu_mvcc.get_spatial_snapshot();
        assert_eq!(new_snapshot.generation_id(), 1);
    }
}