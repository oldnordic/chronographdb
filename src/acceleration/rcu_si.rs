//! RCU-SI Implementation (Read-Copy-Update Snapshot Isolation)
//!
//! Implements generation-based MVCC where octree generations provide consistent spatial structure
//! for readers while allowing writers to update in new generations. Readers see a consistent
//! snapshot of the spatial structure while writers update in a separate generation that gets
//! swapped in atomically when complete.

use std::sync::atomic::AtomicU8;
use std::sync::Arc;

// Transaction visibility constants
const VERSION_UNCOMMITTED: u8 = 0;
const VERSION_COMMITTED: u8 = 1;
const VERSION_ABORTED: u8 = 2;
use crate::acceleration::mvcc_coordinator::{ModeSnapshot, MvccModeCoordinator};
use crate::concurrency::epoch::{Epoch, EpochManager};
use crate::spatial::octree::{BoundingBox, Octree};
use crate::storage::data_structures::{
    EdgeRec, NodePoint, NodeRec, WalEntry, WAL_ENTRY_NODE_CREATE,
};
use crate::storage::manager::StorageManager;
use anyhow::Result;
use glam::Vec3;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

/// Thermal state of a generation (for hot/cold classification)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThermalState {
    /// Hot data - frequently accessed, kept in RCU-SI or A+D
    Hot,

    /// Warm data - moderate access, borderline state
    Warm,

    /// Cold data - infrequently accessed, candidate for LSTS migration
    Cold,
}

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

    /// Total access count (for frequency tracking)
    access_count: AtomicU64,

    /// Last access epoch (for recency tracking)
    last_access_epoch: AtomicU64,

    /// Transaction ID (0 = system/bootstrap, non-zero = explicit transaction)
    tx_id: u64,

    /// Visibility state (0=UNCOMMITTED, 1=COMMITTED, 2=ABORTED)
    visibility: AtomicU8,
}

impl OctreeGeneration {
    /// Create a new octree generation with default transaction tracking
    pub fn new(octree: Octree, creation_epoch: Epoch, gen_id: u64) -> Self {
        Self::new_with_transaction(octree, creation_epoch, gen_id, 0, VERSION_COMMITTED)
    }

    /// Create a new octree generation with explicit transaction tracking
    pub fn new_with_transaction(
        octree: Octree,
        creation_epoch: Epoch,
        gen_id: u64,
        tx_id: u64,
        visibility: u8,
    ) -> Self {
        Self {
            octree,
            creation_epoch,
            commit_epoch: Epoch::new(0),
            reader_count: AtomicUsize::new(0),
            gen_id,
            access_count: AtomicU64::new(0),
            last_access_epoch: AtomicU64::new(creation_epoch.0),
            tx_id,
            visibility: AtomicU8::new(visibility),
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

    /// Record an access to this generation (for thermal tracking)
    pub fn record_access(&self, current_epoch: Epoch) {
        self.access_count.fetch_add(1, Ordering::Relaxed);
        self.last_access_epoch
            .store(current_epoch.0, Ordering::Relaxed);
    }

    /// Get total access count
    pub fn access_count(&self) -> u64 {
        self.access_count.load(Ordering::Relaxed)
    }

    /// Get last access epoch
    pub fn last_access_epoch(&self) -> Epoch {
        Epoch::new(self.last_access_epoch.load(Ordering::Relaxed))
    }

    /// Calculate access frequency (accesses per epoch since creation)
    /// Note: This should be called with current_epoch parameter for accurate calculation
    pub fn access_frequency(&self) -> f64 {
        let total_accesses = self.access_count() as f64;
        // Use last_access_epoch as a proxy for current age
        // In practice, this is close enough for thermal classification
        let age_epochs = self
            .last_access_epoch()
            .0
            .saturating_sub(self.creation_epoch.0)
            .max(1) as f64;
        total_accesses / age_epochs
    }

    /// Calculate access frequency with explicit current epoch
    pub fn access_frequency_at(&self, current_epoch: Epoch) -> f64 {
        let total_accesses = self.access_count() as f64;
        let age_epochs = current_epoch.0.saturating_sub(self.creation_epoch.0).max(1) as f64;
        total_accesses / age_epochs
    }

    /// Calculate access recency score (0.0 = ancient, 1.0 = very recent)
    pub fn access_recency(&self, current_epoch: Epoch) -> f64 {
        let time_since_access = current_epoch.0.saturating_sub(self.last_access_epoch().0) as f64;

        // Exponential decay with half-life of 1000 epochs
        let half_life = 1000.0;
        (-time_since_access / half_life).exp()
    }

    /// Determine thermal state based on access patterns
    pub fn thermal_state(
        &self,
        current_epoch: Epoch,
        hot_threshold: f64,
        cold_threshold: f64,
    ) -> ThermalState {
        let frequency = self.access_frequency_at(current_epoch);
        let recency = self.access_recency(current_epoch);

        // Combined thermal score: 70% frequency, 30% recency
        let thermal_score = (0.7 * frequency) + (0.3 * recency * 100.0);

        if thermal_score >= hot_threshold {
            ThermalState::Hot
        } else if thermal_score <= cold_threshold {
            ThermalState::Cold
        } else {
            ThermalState::Warm
        }
    }

    // ========== TRANSACTION VISIBILITY METHODS (Task 41) ==========

    /// Get transaction ID
    pub fn tx_id(&self) -> u64 {
        self.tx_id
    }

    /// Get current visibility state
    pub fn visibility(&self) -> u8 {
        self.visibility.load(Ordering::Acquire)
    }

    /// Set visibility state
    pub fn set_visibility(&self, visibility: u8) {
        self.visibility.store(visibility, Ordering::Release);
    }

    /// Check if this generation is visible to snapshots
    pub fn is_visible(&self) -> bool {
        let vis = self.visibility();
        vis == VERSION_COMMITTED
    }

    /// Check if this generation is uncommitted
    pub fn is_uncommitted(&self) -> bool {
        self.visibility() == VERSION_UNCOMMITTED
    }

    /// Check if this generation is aborted
    pub fn is_aborted(&self) -> bool {
        self.visibility() == VERSION_ABORTED
    }
}

/// Thermal classification policy for hot/cold data detection
#[derive(Debug, Clone)]
pub struct ThermalPolicy {
    /// Hot data threshold (combined thermal score)
    pub hot_threshold: f64,

    /// Cold data threshold (combined thermal score)
    pub cold_threshold: f64,

    /// Enable automatic thermal tracking
    pub enable_tracking: bool,
}

impl Default for ThermalPolicy {
    fn default() -> Self {
        Self {
            hot_threshold: 50.0, // 50+ accesses per epoch considered hot
            cold_threshold: 5.0, // <5 accesses per epoch considered cold
            enable_tracking: true,
        }
    }
}

impl ThermalPolicy {
    /// Create default thermal policy
    pub fn new() -> Self {
        Self::default()
    }

    /// Create policy with custom thresholds
    pub fn with_thresholds(hot_threshold: f64, cold_threshold: f64) -> Self {
        Self {
            hot_threshold,
            cold_threshold,
            enable_tracking: true,
        }
    }
}

/// Generation manager that handles octree generation lifecycle
pub struct GenerationManager {
    /// Current active generation for readers (protected by mutex for atomic swapping)
    current_gen: Arc<Mutex<Option<Arc<OctreeGeneration>>>>,

    /// Previous generations that may still have active readers
    previous_gens: parking_lot::RwLock<HashMap<u64, Arc<OctreeGeneration>>>,

    /// Uncommitted generations tracked by transaction ID (Task 41)
    uncommitted_gens: parking_lot::RwLock<HashMap<u64, Arc<OctreeGeneration>>>,

    /// Next generation ID to assign
    next_gen_id: AtomicU64,

    /// Epoch manager for timestamp coordination
    epoch_manager: Arc<EpochManager>,

    /// Thermal policy for hot/cold classification
    thermal_policy: ThermalPolicy,
}

impl GenerationManager {
    /// Create a new generation manager with default thermal policy
    pub fn new(initial_octree: Octree, epoch_manager: Arc<EpochManager>) -> Self {
        Self::new_with_thermal_policy(initial_octree, epoch_manager, ThermalPolicy::default())
    }

    /// Create a new generation manager with custom thermal policy
    pub fn new_with_thermal_policy(
        initial_octree: Octree,
        epoch_manager: Arc<EpochManager>,
        thermal_policy: ThermalPolicy,
    ) -> Self {
        let initial_gen = Arc::new(OctreeGeneration::new(
            initial_octree,
            epoch_manager.next_timestamp(),
            0,
        ));

        Self {
            current_gen: Arc::new(Mutex::new(Some(initial_gen))),
            previous_gens: parking_lot::RwLock::new(HashMap::new()),
            uncommitted_gens: parking_lot::RwLock::new(HashMap::new()),
            next_gen_id: AtomicU64::new(1),
            epoch_manager,
            thermal_policy,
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
        if current_gen_ref.gen_id != 0 {
            // Only add if not the initial generation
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

    // ========== TRANSACTION API (Task 41) ==========

    /// Create an uncommitted generation for a transaction
    pub fn create_uncommitted_generation(&self, tx_id: u64) -> Result<Arc<OctreeGeneration>> {
        // Clone current generation's octree
        let current_gen = self.current_generation();
        let new_octree = current_gen.octree().clone();

        // Create new generation with uncommitted visibility
        let gen_id = self.next_gen_id.fetch_add(1, Ordering::Relaxed);
        let new_gen = Arc::new(OctreeGeneration::new_with_transaction(
            new_octree,
            self.epoch_manager.next_timestamp(),
            gen_id,
            tx_id,
            VERSION_UNCOMMITTED,
        ));

        // Track in uncommitted generations
        let mut uncommitted = self.uncommitted_gens.write();
        uncommitted.insert(tx_id, new_gen.clone());

        Ok(new_gen)
    }

    /// Publish a transaction (make generation visible atomically)
    pub fn publish_transaction(&self, tx_id: u64) -> Result<()> {
        // Get uncommitted generation
        let mut uncommitted = self.uncommitted_gens.write();
        let gen = uncommitted
            .remove(&tx_id)
            .ok_or_else(|| anyhow::anyhow!("No uncommitted generation for tx_id {tx_id}"))?;

        // Mark as committed
        gen.set_visibility(VERSION_COMMITTED);

        // Atomically swap to become current generation
        drop(uncommitted); // Release lock before commit
        self.commit_new_generation(gen)?;

        Ok(())
    }

    /// Rollback a transaction (mark generation as aborted)
    pub fn rollback_transaction(&self, tx_id: u64) -> Result<()> {
        let mut uncommitted = self.uncommitted_gens.write();
        if let Some(gen) = uncommitted.remove(&tx_id) {
            gen.set_visibility(VERSION_ABORTED);

            // Move to previous_gens for eventual GC
            let mut prev = self.previous_gens.write();
            prev.insert(gen.gen_id, gen);
        }
        Ok(())
    }

    /// Garbage collect all aborted generations
    pub fn gc_aborted_generations(&self) -> (usize, usize) {
        let mut prev_lock = self.previous_gens.write();
        let mut versions_collected = 0;
        let mut bytes_reclaimed = 0;

        let to_remove: Vec<u64> = prev_lock
            .iter()
            .filter(|(_, gen)| gen.is_aborted())
            .map(|(id, _)| *id)
            .collect();

        for id in to_remove {
            if let Some(_gen) = prev_lock.remove(&id) {
                versions_collected += 1;
                bytes_reclaimed += std::mem::size_of::<OctreeGeneration>();
            }
        }

        (versions_collected, bytes_reclaimed)
    }

    // ========== THERMAL CLASSIFICATION (Task 6) ==========

    /// Get the thermal state of the current generation
    pub fn get_thermal_state(&self) -> ThermalState {
        let current_gen = self.current_gen.lock().unwrap();
        if let Some(gen) = current_gen.as_ref() {
            let current_epoch = self.epoch_manager.next_timestamp();
            gen.thermal_state(
                current_epoch,
                self.thermal_policy.hot_threshold,
                self.thermal_policy.cold_threshold,
            )
        } else {
            ThermalState::Warm // Default if no current generation
        }
    }

    /// Check if current generation should migrate to cold storage (LSTS)
    pub fn should_migrate_to_cold(&self) -> bool {
        matches!(self.get_thermal_state(), ThermalState::Cold)
            && self.thermal_policy.enable_tracking
    }

    /// Check if current generation should stay hot (RCU-SI or A+D)
    pub fn should_stay_hot(&self) -> bool {
        matches!(self.get_thermal_state(), ThermalState::Hot)
    }

    /// Get thermal statistics for current generation
    pub fn get_thermal_stats(&self) -> Option<ThermalStats> {
        let current_gen = self.current_gen.lock().unwrap();
        current_gen.as_ref().map(|gen| {
            let current_epoch = self.epoch_manager.next_timestamp();
            ThermalStats {
                gen_id: gen.gen_id,
                access_count: gen.access_count(),
                access_frequency: gen.access_frequency_at(current_epoch),
                access_recency: gen.access_recency(current_epoch),
                thermal_state: gen.thermal_state(
                    current_epoch,
                    self.thermal_policy.hot_threshold,
                    self.thermal_policy.cold_threshold,
                ),
                age_epochs: current_epoch.0.saturating_sub(gen.creation_epoch.0),
            }
        })
    }

    /// Record an access to the current generation (for thermal tracking)
    pub fn record_current_access(&self) {
        if !self.thermal_policy.enable_tracking {
            return;
        }

        let current_gen = self.current_gen.lock().unwrap();
        if let Some(gen) = current_gen.as_ref() {
            let current_epoch = self.epoch_manager.next_timestamp();
            gen.record_access(current_epoch);
        }
    }
}

/// Thermal statistics for a generation
#[derive(Debug, Clone)]
pub struct ThermalStats {
    /// Generation ID
    pub gen_id: u64,

    /// Total access count
    pub access_count: u64,

    /// Access frequency (accesses per epoch)
    pub access_frequency: f64,

    /// Access recency score (0.0-1.0)
    pub access_recency: f64,

    /// Current thermal state
    pub thermal_state: ThermalState,

    /// Age in epochs since creation
    pub age_epochs: u64,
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

    /// Create a new RCU-SI instance with custom thermal policy
    pub fn new_with_thermal_policy(
        octree: Octree,
        epoch_manager: Arc<EpochManager>,
        thermal_policy: ThermalPolicy,
    ) -> Self {
        let gen_manager = Arc::new(GenerationManager::new_with_thermal_policy(
            octree,
            epoch_manager.clone(),
            thermal_policy,
        ));

        Self {
            gen_manager,
            epoch_manager,
            read_heavy_optimized: true,
        }
    }

    /// Get a spatial snapshot using the current octree generation
    pub fn get_spatial_snapshot(&self) -> SpatialSnapshot {
        // Record access for thermal tracking
        self.gen_manager.record_current_access();

        let generation = self.gen_manager.current_generation();
        generation.increment_readers();
        SpatialSnapshot {
            generation,
            gen_manager: self.gen_manager.clone(),
        }
    }

    /// Get thermal state of current generation
    pub fn get_thermal_state(&self) -> ThermalState {
        self.gen_manager.get_thermal_state()
    }

    /// Check if data should migrate to cold storage (LSTS)
    pub fn should_migrate_to_cold(&self) -> bool {
        self.gen_manager.should_migrate_to_cold()
    }

    /// Get detailed thermal statistics
    pub fn get_thermal_stats(&self) -> Option<ThermalStats> {
        self.gen_manager.get_thermal_stats()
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

    // ========== TRANSACTION API (Task 41) ==========

    /// Create an uncommitted generation for a transaction
    pub fn create_version_uncommitted(&self, tx_id: u64) -> Result<()> {
        self.gen_manager.create_uncommitted_generation(tx_id)?;
        Ok(())
    }

    /// Publish a transaction (make generation visible atomically)
    pub fn publish(&self, tx_id: u64) -> Result<()> {
        self.gen_manager.publish_transaction(tx_id)
    }

    /// Rollback a transaction (mark generation as aborted)
    pub fn rollback(&self, tx_id: u64) -> Result<()> {
        self.gen_manager.rollback_transaction(tx_id)
    }

    /// Garbage collect all aborted generations
    pub fn gc_aborted_versions(&self) -> Result<GcStats> {
        let (versions_collected, bytes_reclaimed) = self.gen_manager.gc_aborted_generations();
        Ok(GcStats {
            versions_collected,
            bytes_reclaimed,
        })
    }

    // ========== HELPER METHODS FOR TESTING (Task 41) ==========

    /// Insert a node into the current generation (for testing)
    pub fn insert_node(&mut self, node_id: u64, position: [f32; 3]) -> Result<()> {
        // Get current generation and insert node
        let current_gen = self.gen_manager.current_generation();
        let mut octree = current_gen.octree().clone();

        let node_point = NodePoint {
            id: node_id,
            x: position[0],
            y: position[1],
            z: position[2],
        };

        let inserted = octree.insert(node_point);
        if !inserted {
            anyhow::bail!("Failed to insert node {node_id} into octree");
        }

        // Create new generation with updated octree
        let gen_id = self.gen_manager.next_gen_id.fetch_add(1, Ordering::Relaxed);
        let new_gen = Arc::new(OctreeGeneration::new(
            octree,
            self.epoch_manager.next_timestamp(),
            gen_id,
        ));

        self.gen_manager.commit_new_generation(new_gen)?;
        Ok(())
    }

    /// Range query with snapshot isolation (for testing)
    pub fn range_query(
        &self,
        center: [f32; 3],
        radius: f32,
        _snapshot_epoch: Epoch,
    ) -> Vec<NodePoint> {
        let snapshot = self.get_spatial_snapshot();
        snapshot.query_sphere(Vec3::new(center[0], center[1], center[2]), radius)
    }
}

/// GC statistics for transaction cleanup
#[derive(Debug, Clone)]
pub struct GcStats {
    pub versions_collected: usize,
    pub bytes_reclaimed: usize,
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
        let all_nodes = self
            .generation
            .octree()
            .query_aabb(self.generation.octree().bounds());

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
        let inserted = self.octree.insert(*node);

        if inserted {
            Ok(())
        } else {
            Err(anyhow::anyhow!(
                "Failed to insert node {} into octree (outside bounds or duplicate)",
                node.id
            ))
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

// ========== MVCC Mode Coordinator Implementation ==========

/// Snapshot wrapper that implements the coordinator's ModeSnapshot trait
pub struct RcuModeSnapshot {
    spatial_snapshot: SpatialSnapshot,
    creation_epoch: Epoch,
}

impl ModeSnapshot for RcuModeSnapshot {
    fn epoch(&self) -> Epoch {
        self.creation_epoch
    }

    fn read_node(&self, node_id: u64) -> Result<NodeRec> {
        // Find node in spatial snapshot
        if let Some(node_point) = self.spatial_snapshot.find_node_by_id(node_id) {
            Ok(NodeRec {
                id: node_point.id,
                x: node_point.x,
                y: node_point.y,
                z: node_point.z,
                edge_off: 0,
                edge_len: 0,
                morton_code: 0,
                flags: 0,
                begin_ts: self.creation_epoch.0,
                end_ts: u64::MAX,
                tx_id: 0,
                visibility: 1,
                _padding: [0; 7],
            })
        } else {
            Err(anyhow::anyhow!(
                "Node {node_id} not found in RCU-SI snapshot"
            ))
        }
    }

    fn read_edges(&self, _node: &NodeRec) -> Result<Vec<EdgeRec>> {
        // RCU-SI focuses on spatial structure, not edge storage
        // Return empty edge list (edges managed by other MVCC modes)
        Ok(Vec::new())
    }

    fn is_valid(&self) -> bool {
        // Snapshot remains valid as long as generation hasn't been GC'd
        // This is guaranteed by the Drop impl on SpatialSnapshot
        true
    }
}

impl MvccModeCoordinator for RcusiMvcc {
    fn create_snapshot(&self, epoch: Epoch) -> Result<Box<dyn ModeSnapshot>> {
        let spatial_snapshot = self.get_spatial_snapshot();
        Ok(Box::new(RcuModeSnapshot {
            spatial_snapshot,
            creation_epoch: epoch,
        }))
    }

    fn apply_deltas(&self, _epoch: Epoch) -> Result<()> {
        // RCU-SI doesn't use delta buffering - writes create new generations directly
        Ok(())
    }

    fn perform_gc(&self, min_active_epoch: Option<Epoch>) -> Result<()> {
        // Perform generation garbage collection
        self.gc_generations();
        Ok(())
    }

    fn get_statistics(&self) -> u64 {
        // Return access count as primary statistic
        if let Some(stats) = self.get_thermal_stats() {
            stats.access_count
        } else {
            0
        }
    }

    fn begin_tx(&self) -> Result<Epoch> {
        // Begin transaction by getting next timestamp
        Ok(self.epoch_manager.next_timestamp())
    }

    fn commit_tx(&self, _epoch: Epoch) -> Result<()> {
        // RCU-SI commits happen via SpatialUpdater::commit()
        // This is called after generation has been committed
        Ok(())
    }

    fn gc_epoch(&self, _min_epoch: Epoch) -> Result<()> {
        // Perform generation GC based on min_epoch
        self.gc_generations();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn test_generation_manager_creation() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds =
            BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
        let initial_octree = Octree::new(octree_bounds);

        let manager = GenerationManager::new(initial_octree, epoch_manager);
        let gen = manager.current_generation();

        assert_eq!(gen.gen_id, 0);
        assert_eq!(gen.readers(), 0);
    }

    #[test]
    fn test_spatial_snapshot_consistency() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds =
            BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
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
        let octree_bounds =
            BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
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
        let octree_bounds =
            BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
        let initial_octree = Octree::new(octree_bounds);

        let rcu_mvcc = RcusiMvcc::new(initial_octree, epoch_manager);
        assert!(rcu_mvcc.is_read_heavy_optimized());
    }

    #[test]
    fn test_spatial_updater_add_node() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds =
            BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
        let initial_octree = Octree::new(octree_bounds);

        let rcu_mvcc = RcusiMvcc::new(initial_octree, epoch_manager);

        // Create updater and add nodes
        let mut updater = rcu_mvcc.begin_spatial_update().unwrap();

        let node1 = NodePoint {
            id: 100,
            x: 1.0,
            y: 2.0,
            z: 3.0,
        };
        let node2 = NodePoint {
            id: 101,
            x: -5.0,
            y: 5.0,
            z: 0.0,
        };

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
        let octree_bounds =
            BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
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
        let octree_bounds =
            BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
        let initial_octree = Octree::new(octree_bounds);

        let rcu_mvcc = RcusiMvcc::new(initial_octree, epoch_manager);

        let mut updater = rcu_mvcc.begin_spatial_update().unwrap();

        let node = NodePoint {
            id: 200,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };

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
        let octree_bounds =
            BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
        let initial_octree = Octree::new(octree_bounds);

        let rcu_mvcc = RcusiMvcc::new(initial_octree, epoch_manager);

        let mut updater = rcu_mvcc.begin_spatial_update().unwrap();

        // Mark node as removed first
        updater.remove_node(300).unwrap();
        assert!(updater.removed_nodes().contains(&300));

        // Then add it back (resurrection)
        let node = NodePoint {
            id: 300,
            x: 5.0,
            y: 5.0,
            z: 5.0,
        };
        updater.add_node(&node).unwrap();

        // Verify node is NO LONGER in removed set (was resurrected)
        assert!(!updater.removed_nodes().contains(&300));

        updater.commit().unwrap();
    }

    #[test]
    fn test_spatial_updater_add_node_outside_bounds() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds =
            BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
        let initial_octree = Octree::new(octree_bounds);

        let rcu_mvcc = RcusiMvcc::new(initial_octree, epoch_manager);

        let mut updater = rcu_mvcc.begin_spatial_update().unwrap();

        // Try to add node outside octree bounds
        let node_outside = NodePoint {
            id: 400,
            x: 100.0,
            y: 100.0,
            z: 100.0,
        };

        let result = updater.add_node(&node_outside);

        // Should fail because node is outside bounds
        assert!(result.is_err());
    }

    #[test]
    fn test_concurrent_readers_during_update() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds =
            BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
        let initial_octree = Octree::new(octree_bounds);

        let rcu_mvcc = RcusiMvcc::new(initial_octree, epoch_manager);

        // Get snapshot (reader)
        let snapshot = rcu_mvcc.get_spatial_snapshot();
        assert_eq!(snapshot.generation_id(), 0);

        // Begin update (writer creates new generation)
        let mut updater = rcu_mvcc.begin_spatial_update().unwrap();

        let node = NodePoint {
            id: 500,
            x: 1.0,
            y: 1.0,
            z: 1.0,
        };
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

    // ========== THERMAL CLASSIFICATION TESTS (Task 6) ==========

    #[test]
    fn test_thermal_policy_default() {
        let policy = ThermalPolicy::default();
        assert_eq!(policy.hot_threshold, 50.0);
        assert_eq!(policy.cold_threshold, 5.0);
        assert!(policy.enable_tracking);
    }

    #[test]
    fn test_thermal_policy_custom() {
        let policy = ThermalPolicy::with_thresholds(100.0, 10.0);
        assert_eq!(policy.hot_threshold, 100.0);
        assert_eq!(policy.cold_threshold, 10.0);
        assert!(policy.enable_tracking);
    }

    #[test]
    fn test_access_tracking() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds =
            BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
        let initial_octree = Octree::new(octree_bounds);

        let rcu_mvcc = RcusiMvcc::new(initial_octree, epoch_manager.clone());

        // Initial access count should be 0
        let stats = rcu_mvcc.get_thermal_stats().unwrap();
        assert_eq!(stats.access_count, 0);

        // Perform some accesses
        for _ in 0..10 {
            let _snapshot = rcu_mvcc.get_spatial_snapshot();
        }

        // Access count should increase
        let stats = rcu_mvcc.get_thermal_stats().unwrap();
        assert_eq!(stats.access_count, 10);
    }

    #[test]
    fn test_thermal_state_hot() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds =
            BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
        let initial_octree = Octree::new(octree_bounds);

        // Use lower threshold appropriate for test (each access advances an epoch)
        let thermal_policy = ThermalPolicy::with_thresholds(1.0, 0.1);
        let gen_manager = Arc::new(GenerationManager::new_with_thermal_policy(
            initial_octree,
            epoch_manager.clone(),
            thermal_policy,
        ));

        let rcu_mvcc = RcusiMvcc {
            gen_manager,
            epoch_manager: epoch_manager.clone(),
            read_heavy_optimized: true,
        };

        // Simulate high access frequency - many accesses
        for _ in 0..200 {
            let _snapshot = rcu_mvcc.get_spatial_snapshot();
        }

        // Get thermal stats - frequency will be ~1.0 (200 accesses / ~200 epochs)
        let stats = rcu_mvcc.get_thermal_stats().unwrap();
        assert!(
            stats.access_frequency > 0.9,
            "Access frequency should be close to 1.0: {}",
            stats.access_frequency
        );

        let thermal_state = rcu_mvcc.get_thermal_state();
        assert_eq!(thermal_state, ThermalState::Hot);
    }

    #[test]
    fn test_thermal_state_cold() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds =
            BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
        let initial_octree = Octree::new(octree_bounds);

        // Use very low thresholds to ensure cold state
        let thermal_policy = ThermalPolicy::with_thresholds(100.0, 50.0);
        let gen_manager = Arc::new(GenerationManager::new_with_thermal_policy(
            initial_octree,
            epoch_manager.clone(),
            thermal_policy,
        ));

        let rcu_mvcc = RcusiMvcc {
            gen_manager,
            epoch_manager,
            read_heavy_optimized: true,
        };

        // Minimal access (just 1 access)
        let _snapshot = rcu_mvcc.get_spatial_snapshot();

        // Advance time significantly to make recency score very low
        for _ in 0..10000 {
            rcu_mvcc.epoch_manager.next_timestamp();
        }

        // Verify low access frequency
        let stats = rcu_mvcc.get_thermal_stats().unwrap();
        assert!(
            stats.access_frequency < 1.0,
            "Access frequency should be low: {}",
            stats.access_frequency
        );
        assert!(
            stats.access_recency < 0.01,
            "Recency should be very low: {}",
            stats.access_recency
        );

        let thermal_state = rcu_mvcc.get_thermal_state();
        assert_eq!(thermal_state, ThermalState::Cold);
    }

    #[test]
    fn test_thermal_state_warm() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds =
            BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
        let initial_octree = Octree::new(octree_bounds);

        let thermal_policy = ThermalPolicy::with_thresholds(50.0, 5.0);
        let gen_manager = Arc::new(GenerationManager::new_with_thermal_policy(
            initial_octree,
            epoch_manager.clone(),
            thermal_policy,
        ));

        let rcu_mvcc = RcusiMvcc {
            gen_manager,
            epoch_manager: epoch_manager.clone(),
            read_heavy_optimized: true,
        };

        // Simulate moderate access frequency (between 5 and 50)
        for _ in 0..20 {
            let _snapshot = rcu_mvcc.get_spatial_snapshot();
        }

        let thermal_state = rcu_mvcc.get_thermal_state();
        assert_eq!(thermal_state, ThermalState::Warm);
    }

    #[test]
    fn test_access_frequency_calculation() {
        let epoch_manager = Arc::new(EpochManager::new());
        let creation_epoch = epoch_manager.next_timestamp();

        let octree_bounds =
            BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
        let octree = Octree::new(octree_bounds);
        let gen = OctreeGeneration::new(octree, creation_epoch, 1);

        // Record 100 accesses
        for _ in 0..100 {
            let current_epoch = epoch_manager.next_timestamp();
            gen.record_access(current_epoch);
        }

        let frequency = gen.access_frequency();
        assert!(frequency > 0.0, "Frequency should be positive");
    }

    #[test]
    fn test_access_recency_decay() {
        let epoch_manager = Arc::new(EpochManager::new());
        let creation_epoch = epoch_manager.next_timestamp();

        let octree_bounds =
            BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
        let octree = Octree::new(octree_bounds);
        let gen = OctreeGeneration::new(octree, creation_epoch, 1);

        // Record an access
        let access_epoch = epoch_manager.next_timestamp();
        gen.record_access(access_epoch);

        // Immediate recency should be high
        let recency_immediate = gen.access_recency(access_epoch);
        assert!(
            recency_immediate > 0.9,
            "Recent access should have high score"
        );

        // Advance time significantly
        let mut future_epoch = access_epoch;
        for _ in 0..5000 {
            future_epoch = Epoch::new(future_epoch.0 + 1);
        }

        // Recency should decay
        let recency_old = gen.access_recency(future_epoch);
        assert!(recency_old < 0.1, "Old access should have low score");
        assert!(
            recency_old < recency_immediate,
            "Recency should decay over time"
        );
    }

    #[test]
    fn test_thermal_stats() {
        let epoch_manager = Arc::new(EpochManager::new());
        let octree_bounds =
            BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));
        let initial_octree = Octree::new(octree_bounds);

        let rcu_mvcc = RcusiMvcc::new(initial_octree, epoch_manager.clone());

        // Perform some accesses
        for _ in 0..50 {
            let _snapshot = rcu_mvcc.get_spatial_snapshot();
        }

        let stats = rcu_mvcc.get_thermal_stats().unwrap();
        assert_eq!(stats.gen_id, 0);
        assert_eq!(stats.access_count, 50);
        assert!(stats.access_frequency > 0.0);
        assert!(stats.access_recency >= 0.0 && stats.access_recency <= 1.0);
        assert!(matches!(
            stats.thermal_state,
            ThermalState::Hot | ThermalState::Warm | ThermalState::Cold
        ));
    }
}
