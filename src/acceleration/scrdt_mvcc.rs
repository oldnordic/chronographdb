//! sCRDT-MVCC Implementation (Spatial Conflict-Free Replicated Data Types with Fenced Merges)
//!
//! Implements spatial CRDTs with fenced merge operations that handle spatial conflicts appropriately.
//! This MVCC mode is designed for distributed environments where nodes may have conflicting
//! spatial updates that need to be reconciled based on geometric relationships. Uses fencing to ensure
//! spatial consistency during merge operations.

use crate::acceleration::mvcc_coordinator::{ModeSnapshot, MvccModeCoordinator};
use crate::concurrency::epoch::{Epoch, EpochManager};
use crate::spatial::octree::{BoundingBox, Octree};
use crate::storage::data_structures::{
    EdgeRec, NodePoint, NodeRec, WalEntry, WAL_ENTRY_NODE_CREATE, WAL_ENTRY_NODE_DELETE,
};
use crate::storage::manager::StorageManager;
use anyhow::Result;
use glam::Vec3;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

// Transaction visibility constants
const VERSION_UNCOMMITTED: u8 = 0;
const VERSION_COMMITTED: u8 = 1;
const VERSION_ABORTED: u8 = 2;

/// Spatial CRDT state representing a replicable entity with spatial and semantic properties
#[derive(Debug, Clone)]
pub struct SpatialEntityState {
    /// The entity ID
    pub entity_id: u64,

    /// Spatial coordinates in 3D space
    pub position: Vec3,

    /// Semantic properties (weights, labels, etc.)
    pub properties: HashMap<String, f64>,

    /// Version vector tracking updates from different replicas
    pub version_vector: HashMap<String, u64>, // replica_id -> version

    /// Spatial fence boundaries (constraints on allowed position changes)
    pub spatial_fence: BoundingBox,

    /// Creation epoch
    pub creation_epoch: Epoch,

    /// Last update epoch
    pub update_epoch: Epoch,

    /// Tombstone flag for soft deletion
    pub is_deleted: bool,

    /// Transaction ID (0 = system/bootstrap)
    pub tx_id: u64,

    /// Visibility state (0=UNCOMMITTED, 1=COMMITTED, 2=ABORTED)
    pub visibility: u8,
}

impl SpatialEntityState {
    /// Create new spatial entity with default fencing
    pub fn new(
        entity_id: u64,
        position: Vec3,
        replica_id: &str,
        spatial_fence: BoundingBox,
    ) -> Self {
        let mut version_vector = HashMap::new();
        version_vector.insert(replica_id.to_string(), 1);

        Self {
            entity_id,
            position,
            properties: HashMap::new(),
            version_vector,
            spatial_fence,
            creation_epoch: Epoch::new(0),
            update_epoch: Epoch::new(1),
            is_deleted: false,
            tx_id: 0,                      // System transaction
            visibility: VERSION_COMMITTED, // Default committed
        }
    }

    /// Check if a position update is allowed by the spatial fence
    pub fn is_valid_position(&self, new_position: Vec3) -> bool {
        new_position.x >= self.spatial_fence.min.x
            && new_position.x <= self.spatial_fence.max.x
            && new_position.y >= self.spatial_fence.min.y
            && new_position.y <= self.spatial_fence.max.y
            && new_position.z >= self.spatial_fence.min.z
            && new_position.z <= self.spatial_fence.max.z
    }

    /// Update spatial position if within fence constraints
    pub fn update_position(&mut self, new_position: Vec3, replica_id: &str) -> Result<()> {
        if !self.is_valid_position(new_position) {
            return Err(anyhow::anyhow!(
                "Position update violates spatial fence: {:?} not within {:?}",
                new_position,
                self.spatial_fence
            ));
        }

        // Update version vector
        let current_version = self.version_vector.get(replica_id).unwrap_or(&0);
        self.version_vector
            .insert(replica_id.to_string(), current_version + 1);

        self.position = new_position;
        self.update_epoch = Epoch::new(self.update_epoch.as_u64() + 1);

        Ok(())
    }

    /// Update semantic properties
    pub fn update_property(&mut self, key: &str, value: f64, replica_id: &str) {
        self.properties.insert(key.to_string(), value);

        // Update version vector
        let current_version = self.version_vector.get(replica_id).unwrap_or(&0);
        self.version_vector
            .insert(replica_id.to_string(), current_version + 1);

        self.update_epoch = Epoch::new(self.update_epoch.as_u64() + 1);
    }

    /// Mark entity for deletion
    pub fn mark_deleted(&mut self, replica_id: &str) {
        self.is_deleted = true;

        // Update version vector
        let current_version = self.version_vector.get(replica_id).unwrap_or(&0);
        self.version_vector
            .insert(replica_id.to_string(), current_version + 1);

        self.update_epoch = Epoch::new(self.update_epoch.as_u64() + 1);
    }
}

/// Fenced merge operation for spatial entities
#[derive(Debug, Clone)]
pub struct FencedMergeOperation {
    /// Source replica ID initiating the merge
    pub source_replica: String,

    /// Destination replica ID receiving the merge
    pub dest_replica: String,

    /// Spatial entity being merged
    pub entity: SpatialEntityState,

    /// Spatial fence for this merge operation
    pub merge_fence: BoundingBox,

    /// Epoch timestamp for this merge
    pub epoch: Epoch,
}

/// LWW-element-set for spatial occupancy tracking
///
/// Last-Write-Wins element set where concurrent adds/removes are resolved by timestamps
#[derive(Debug, Clone)]
pub struct LwwElementSet {
    /// Add set: element ID -> timestamp
    add_set: HashMap<u64, u64>,

    /// Remove set: element ID -> timestamp
    remove_set: HashMap<u64, u64>,
}

impl Default for LwwElementSet {
    fn default() -> Self {
        Self::new()
    }
}

impl LwwElementSet {
    /// Create a new LWW-element-set
    pub fn new() -> Self {
        Self {
            add_set: HashMap::new(),
            remove_set: HashMap::new(),
        }
    }

    /// Add an element with a timestamp
    pub fn add(&mut self, element: u64, timestamp: u64) {
        self.add_set.insert(element, timestamp);
    }

    /// Remove an element with a timestamp
    pub fn remove(&mut self, element: u64, timestamp: u64) {
        self.remove_set.insert(element, timestamp);
    }

    /// Check if an element is in the set (LWW resolution)
    pub fn contains(&self, element: u64) -> bool {
        let add_ts = self.add_set.get(&element).unwrap_or(&0);
        let remove_ts = self.remove_set.get(&element).unwrap_or(&0);

        // Element is in set if: added AND (not removed OR add timestamp > remove timestamp)
        *add_ts > 0 && *add_ts >= *remove_ts
    }

    /// Get all elements currently in the set
    pub fn elements(&self) -> Vec<u64> {
        self.add_set
            .keys()
            .filter(|&&elem| self.contains(elem))
            .copied()
            .collect()
    }

    /// Merge another LWW-element-set (union with LWW resolution)
    pub fn merge(&mut self, other: &LwwElementSet) {
        for (&elem, &ts) in &other.add_set {
            let current_ts = self.add_set.get(&elem).unwrap_or(&0);
            if ts > *current_ts {
                self.add_set.insert(elem, ts);
            }
        }

        for (&elem, &ts) in &other.remove_set {
            let current_ts = self.remove_set.get(&elem).unwrap_or(&0);
            if ts > *current_ts {
                self.remove_set.insert(elem, ts);
            }
        }
    }
}

/// OR-Map (Observed-Remove Map) for label tracking
///
/// Each key is associated with a set of values tagged with causal metadata
/// Type alias for value with add/remove metadata
type ValueWithMetadata = (String, Vec<String>, Vec<String>);

#[derive(Debug, Clone)]
pub struct OrMap {
    /// Map from key to (value, add_metadata, remove_metadata)
    map: HashMap<String, Vec<ValueWithMetadata>>,
}

impl Default for OrMap {
    fn default() -> Self {
        Self::new()
    }
}

impl OrMap {
    /// Create a new OR-Map
    pub fn new() -> Self {
        Self {
            map: HashMap::new(),
        }
    }

    /// Add a value to a key with metadata
    pub fn add(&mut self, key: &str, value: &str, replica_id: &str, timestamp: u64) {
        let metadata = format!("{replica_id}:{timestamp}");
        let entry = self.map.entry(key.to_string()).or_default();

        // Check if value already exists
        let mut found = false;
        for (val, add_meta, _) in entry.iter_mut() {
            if val == value {
                add_meta.push(metadata.clone());
                found = true;
                break;
            }
        }

        if !found {
            entry.push((value.to_string(), vec![metadata], vec![]));
        }
    }

    /// Remove a value from a key with metadata
    pub fn remove(&mut self, key: &str, value: &str, replica_id: &str, timestamp: u64) {
        let metadata = format!("{replica_id}:{timestamp}");

        if let Some(values) = self.map.get_mut(key) {
            for (val, add_meta, remove_meta) in values.iter_mut() {
                if val == value {
                    // Add all observed add metadata to remove set
                    remove_meta.extend(add_meta.clone());
                    remove_meta.push(metadata.clone());
                }
            }
        }
    }

    /// Get all values for a key (observed but not removed)
    pub fn get(&self, key: &str) -> Vec<String> {
        if let Some(values) = self.map.get(key) {
            values
                .iter()
                .filter(|(_, add_meta, remove_meta)| {
                    // Value is present if there's add metadata not in remove metadata
                    add_meta.iter().any(|add| !remove_meta.contains(add))
                })
                .map(|(val, _, _)| val.clone())
                .collect()
        } else {
            vec![]
        }
    }

    /// Merge another OR-Map
    pub fn merge(&mut self, other: &OrMap) {
        for (key, other_values) in &other.map {
            let entry = self.map.entry(key.clone()).or_default();

            for (other_val, other_add, other_remove) in other_values {
                // Find existing entry or create new
                let mut found = false;
                for (val, add_meta, remove_meta) in entry.iter_mut() {
                    if val == other_val {
                        // Merge add metadata (union)
                        for meta in other_add {
                            if !add_meta.contains(meta) {
                                add_meta.push(meta.clone());
                            }
                        }

                        // Merge remove metadata (union)
                        for meta in other_remove {
                            if !remove_meta.contains(meta) {
                                remove_meta.push(meta.clone());
                            }
                        }

                        found = true;
                        break;
                    }
                }

                if !found {
                    entry.push((other_val.clone(), other_add.clone(), other_remove.clone()));
                }
            }
        }
    }
}

/// Edge partition for distributed CRDT operations
#[derive(Debug)]
pub struct EdgePartition {
    /// Partition identifier
    partition_id: String,

    /// Replica IDs in this partition
    replicas: parking_lot::RwLock<Vec<String>>,

    /// Spatial occupancy tracking (LWW-element-set)
    occupancy: parking_lot::RwLock<LwwElementSet>,

    /// Label tracking (OR-Map)
    labels: parking_lot::RwLock<OrMap>,

    /// Last sync timestamp
    last_sync: AtomicU64,

    /// Partition bounds
    spatial_bounds: BoundingBox,
}

impl EdgePartition {
    /// Create a new edge partition
    pub fn new(partition_id: String, spatial_bounds: BoundingBox) -> Self {
        Self {
            partition_id,
            replicas: parking_lot::RwLock::new(Vec::new()),
            occupancy: parking_lot::RwLock::new(LwwElementSet::new()),
            labels: parking_lot::RwLock::new(OrMap::new()),
            last_sync: AtomicU64::new(0),
            spatial_bounds,
        }
    }

    /// Add a replica to this partition
    pub fn add_replica(&self, replica_id: String) {
        let mut replicas = self.replicas.write();
        if !replicas.contains(&replica_id) {
            replicas.push(replica_id);
        }
    }

    /// Mark spatial position as occupied
    pub fn mark_occupied(&self, entity_id: u64, timestamp: u64) {
        let mut occupancy = self.occupancy.write();
        occupancy.add(entity_id, timestamp);
    }

    /// Mark spatial position as vacant
    pub fn mark_vacant(&self, entity_id: u64, timestamp: u64) {
        let mut occupancy = self.occupancy.write();
        occupancy.remove(entity_id, timestamp);
    }

    /// Check if position is occupied
    pub fn is_occupied(&self, entity_id: u64) -> bool {
        let occupancy = self.occupancy.read();
        occupancy.contains(entity_id)
    }

    /// Add label to entity
    pub fn add_label(&self, entity_id: u64, label: &str, replica_id: &str, timestamp: u64) {
        let mut labels = self.labels.write();
        labels.add(&entity_id.to_string(), label, replica_id, timestamp);
    }

    /// Get labels for entity
    pub fn get_labels(&self, entity_id: u64) -> Vec<String> {
        let labels = self.labels.read();
        labels.get(&entity_id.to_string())
    }

    /// Sync with another partition (merge CRDTs)
    pub fn sync_with(&self, other: &EdgePartition) -> Result<()> {
        // Merge occupancy sets
        {
            let other_occupancy = other.occupancy.read();
            let mut self_occupancy = self.occupancy.write();
            self_occupancy.merge(&other_occupancy);
        }

        // Merge label maps
        {
            let other_labels = other.labels.read();
            let mut self_labels = self.labels.write();
            self_labels.merge(&other_labels);
        }

        // Update sync timestamp
        self.last_sync.store(
            self.last_sync
                .load(Ordering::Acquire)
                .max(other.last_sync.load(Ordering::Acquire)),
            Ordering::Release,
        );

        Ok(())
    }

    /// Get partition bounds
    pub fn spatial_bounds(&self) -> &BoundingBox {
        &self.spatial_bounds
    }

    /// Get partition ID
    pub fn partition_id(&self) -> &str {
        &self.partition_id
    }
}

/// GC statistics for transaction cleanup
#[derive(Debug, Clone)]
pub struct GcStats {
    pub versions_collected: usize,
    pub bytes_reclaimed: usize,
}

/// Manager for spatial CRDT operations
#[derive(Debug)]
pub struct SpatialCrdtManager {
    /// Current states of spatial entities
    entity_states: RwLock<HashMap<u64, SpatialEntityState>>,

    /// Spatial index for efficient location queries
    octree: RwLock<Octree>,

    /// Spatial fences defining valid regions for each entity
    fences: RwLock<HashMap<u64, BoundingBox>>,

    /// Replica identifier for this instance
    replica_id: String,

    /// Epoch manager for MVCC coordination
    epoch_manager: Arc<EpochManager>,

    /// Uncommitted states tracked by transaction ID (Task 43)
    uncommitted_states: RwLock<HashMap<u64, Vec<SpatialEntityState>>>,

    /// Aborted states tracked for garbage collection (Task 43)
    aborted_states: RwLock<Vec<SpatialEntityState>>,
}

impl SpatialCrdtManager {
    /// Create a new spatial CRDT manager
    pub fn new(
        replica_id: String,
        octree_bounds: BoundingBox,
        epoch_manager: Arc<EpochManager>,
    ) -> Self {
        Self {
            entity_states: RwLock::new(HashMap::new()),
            octree: RwLock::new(Octree::new(octree_bounds)),
            fences: RwLock::new(HashMap::new()),
            replica_id,
            epoch_manager,
            uncommitted_states: RwLock::new(HashMap::new()),
            aborted_states: RwLock::new(Vec::new()),
        }
    }

    /// Add a new spatial entity with initial fencing
    pub fn add_entity(&self, entity_id: u64, position: Vec3, fence: BoundingBox) -> Result<()> {
        let mut states = self.entity_states.write();
        let mut octree = self.octree.write();

        let entity = SpatialEntityState::new(entity_id, position, &self.replica_id, fence);
        states.insert(entity_id, entity);

        // Add to spatial index
        octree.insert(NodePoint {
            id: entity_id,
            x: position.x,
            y: position.y,
            z: position.z,
        });

        Ok(())
    }

    /// Get an entity by ID (with visibility filtering)
    pub fn get_entity(&self, entity_id: u64) -> Option<SpatialEntityState> {
        let states = self.entity_states.read();
        states
            .get(&entity_id)
            .filter(|s| s.visibility == VERSION_COMMITTED)
            .cloned()
    }

    /// Perform a fenced merge operation from another replica
    pub fn fenced_merge(&self, merge_op: FencedMergeOperation) -> Result<()> {
        // Check if merge operation respects the spatial fence
        if !merge_op.merge_fence.contains(merge_op.entity.position) {
            return Err(anyhow::anyhow!(
                "Fenced merge operation violates fence constraint: {:?} not within {:?}",
                merge_op.entity.position,
                merge_op.merge_fence
            ));
        }

        let mut states = self.entity_states.write();
        let mut octree = self.octree.write();

        // Apply merge based on spatial CRDT rules
        match states.get_mut(&merge_op.entity.entity_id) {
            Some(existing_state) => {
                // Spatial-aware merge: apply if causally newer and within fence
                if self.is_causally_newer(&merge_op.entity, existing_state) {
                    // Merge version vectors
                    for (replica, version) in &merge_op.entity.version_vector {
                        let current_version = existing_state
                            .version_vector
                            .entry(replica.clone())
                            .or_insert(0);
                        *current_version = (*current_version).max(*version);
                    }

                    // Only update position if within current spatial fence
                    if existing_state.is_valid_position(merge_op.entity.position) {
                        // Update properties if valid
                        existing_state.position = merge_op.entity.position;
                        existing_state.properties = merge_op.entity.properties.clone();
                        existing_state.update_epoch = merge_op.entity.update_epoch;

                        // Update octree with new position
                        octree.insert(NodePoint {
                            id: merge_op.entity.entity_id,
                            x: merge_op.entity.position.x,
                            y: merge_op.entity.position.y,
                            z: merge_op.entity.position.z,
                        });
                    }
                }
            }
            None => {
                // Entity doesn't exist, create it (but validate within destination fence)
                if merge_op.dest_replica == self.replica_id
                    && merge_op.merge_fence.contains(merge_op.entity.position)
                {
                    states.insert(merge_op.entity.entity_id, merge_op.entity.clone());

                    // Add to spatial index
                    octree.insert(NodePoint {
                        id: merge_op.entity.entity_id,
                        x: merge_op.entity.position.x,
                        y: merge_op.entity.position.y,
                        z: merge_op.entity.position.z,
                    });
                }
            }
        }

        Ok(())
    }

    /// Check if a new state is causally newer than an existing state using version vectors
    fn is_causally_newer(
        &self,
        new_state: &SpatialEntityState,
        existing_state: &SpatialEntityState,
    ) -> bool {
        // Check if the new state has a greater version in at least one replica
        // and not less than in any other replica (causal dominance)
        let mut has_greater = false;
        let mut has_less = false;

        // Check all replicas in new state
        for (replica, &new_version) in &new_state.version_vector {
            let existing_version = existing_state.version_vector.get(replica).unwrap_or(&0);
            if new_version > *existing_version {
                has_greater = true;
            } else if new_version < *existing_version {
                has_less = true;
                break; // Early exit if any dimension is less
            }
        }

        // Check all replicas in existing state that are not in new state
        for (replica, &existing_version) in &existing_state.version_vector {
            if !new_state.version_vector.contains_key(replica) && existing_version > 0 {
                // If existing state knows about a replica with non-zero version that
                // new state doesn't know about, we have causally incomparable states
                // For simplicity in this prototype, we'll prefer the new state
            }
        }

        has_greater && !has_less
    }

    /// Query entities within a spatial region respecting fence constraints
    pub fn query_in_region(&self, bounds: &BoundingBox) -> Vec<u64> {
        let states = self.entity_states.read();
        let octree = self.octree.read();

        // Get candidates from octree within the bounds
        let candidates = octree.query_aabb(bounds);

        candidates
            .iter()
            .filter_map(|point| {
                // Check if entity is within query bounds AND respects its spatial fence
                if let Some(state) = states.get(&point.id) {
                    let pos = Vec3::new(point.x, point.y, point.z);
                    if bounds.contains(pos) && state.is_valid_position(pos) {
                        Some(point.id)
                    } else {
                        None
                    }
                } else {
                    None
                }
            })
            .collect()
    }

    /// Resolve conflicting states during merge
    pub fn resolve_conflicts(
        &self,
        entity_id: u64,
        conflicting_states: Vec<SpatialEntityState>,
    ) -> Result<SpatialEntityState> {
        if conflicting_states.is_empty() {
            return Err(anyhow::anyhow!("No conflicting states to resolve"));
        }

        // Spatial-aware conflict resolution: pick state with highest combined version
        let mut best_state = &conflicting_states[0];
        for state in &conflicting_states[1..] {
            if self.spatial_conflict_score(state) < self.spatial_conflict_score(best_state) {
                if self.is_causally_newer(state, best_state) {
                    best_state = state;
                }
            } else if self.is_causally_newer(state, best_state) {
                best_state = state;
            }
        }

        Ok(best_state.clone())
    }

    /// Score spatial conflicts (lower score means less conflict)
    fn spatial_conflict_score(&self, state: &SpatialEntityState) -> u64 {
        // In a real implementation, this would calculate conflicts with other spatial entities
        // For now, return the timestamp value as a simple proxy
        state.update_epoch.as_u64()
    }

    /// Get all managed entities
    pub fn get_all_entities(&self) -> Vec<SpatialEntityState> {
        let states = self.entity_states.read();
        states.values().cloned().collect()
    }

    // ========== TRANSACTION API (Task 43) ==========

    /// Create uncommitted CRDT state
    pub fn create_version_uncommitted(&self, mut entity: SpatialEntityState) -> Result<()> {
        // Validate spatial fence if present
        if !entity.spatial_fence.contains(entity.position) {
            anyhow::bail!("Entity position violates spatial fence");
        }

        entity.visibility = VERSION_UNCOMMITTED;

        let mut uncommitted = self.uncommitted_states.write();
        uncommitted.entry(entity.tx_id).or_default().push(entity);
        Ok(())
    }

    /// Publish transaction (make CRDT states visible with merge)
    pub fn publish(&self, tx_id: u64) -> Result<()> {
        let mut uncommitted = self.uncommitted_states.write();
        if let Some(states) = uncommitted.remove(&tx_id) {
            drop(uncommitted); // Release lock

            // Apply states with CRDT merge semantics
            for mut state in states {
                state.visibility = VERSION_COMMITTED;
                self.apply_committed_state(state)?;
            }
        }
        Ok(())
    }

    /// Rollback transaction (mark CRDT states as aborted)
    pub fn rollback(&self, tx_id: u64) -> Result<()> {
        let mut uncommitted = self.uncommitted_states.write();
        if let Some(mut states) = uncommitted.remove(&tx_id) {
            // Mark as aborted
            for state in &mut states {
                state.visibility = VERSION_ABORTED;
            }

            // Store aborted states for GC
            let mut aborted = self.aborted_states.write();
            aborted.extend(states);
        }
        Ok(())
    }

    /// Garbage collect aborted CRDT states
    pub fn gc_aborted_versions(&self) -> Result<GcStats> {
        let mut aborted = self.aborted_states.write();
        let count = aborted.len();

        // Calculate approximate bytes (rough estimate)
        let bytes = count * std::mem::size_of::<SpatialEntityState>();

        // Clear all aborted states
        aborted.clear();

        Ok(GcStats {
            versions_collected: count,
            bytes_reclaimed: bytes,
        })
    }

    /// Query entities in spatial region (with visibility filtering)
    pub fn query_spatial_region(&self, bounds: BoundingBox) -> Vec<SpatialEntityState> {
        let states = self.entity_states.read();
        let octree = self.octree.read();

        // Get node IDs in region
        let center = Vec3::new(
            (bounds.min.x + bounds.max.x) / 2.0,
            (bounds.min.y + bounds.max.y) / 2.0,
            (bounds.min.z + bounds.max.z) / 2.0,
        );
        let radius = (bounds.max - bounds.min).length() / 2.0;
        let points = octree.query_sphere(center, radius);

        // Filter by visibility (only committed)
        points
            .iter()
            .filter_map(|p| states.get(&p.id))
            .filter(|s| s.visibility == VERSION_COMMITTED)
            .cloned()
            .collect()
    }

    // ========== HELPER METHODS ==========

    /// Apply a committed state with CRDT merge semantics (internal)
    fn apply_committed_state(&self, state: SpatialEntityState) -> Result<()> {
        let mut states = self.entity_states.write();
        let mut octree = self.octree.write();

        match states.get_mut(&state.entity_id) {
            Some(existing) => {
                // CRDT merge: apply if causally newer
                if self.is_causally_newer(&state, existing) {
                    // Merge version vectors
                    for (replica, version) in &state.version_vector {
                        let current = existing.version_vector.entry(replica.clone()).or_insert(0);
                        *current = (*current).max(*version);
                    }

                    // Update position if within fence
                    if existing.is_valid_position(state.position) {
                        existing.position = state.position;
                        existing.properties = state.properties;
                        existing.update_epoch = state.update_epoch;
                        existing.visibility = state.visibility;
                        existing.tx_id = state.tx_id;

                        // Update octree
                        octree.insert(NodePoint {
                            id: state.entity_id,
                            x: state.position.x,
                            y: state.position.y,
                            z: state.position.z,
                        });
                    }
                }
            }
            None => {
                // New entity
                octree.insert(NodePoint {
                    id: state.entity_id,
                    x: state.position.x,
                    y: state.position.y,
                    z: state.position.z,
                });
                states.insert(state.entity_id, state);
            }
        }
        Ok(())
    }
}

/// sCRDT-MVCC implementation for distributed spatial operations
pub struct ScrdtMvcc {
    /// Spatial CRDT manager for handling entity states
    crdt_manager: Arc<SpatialCrdtManager>,

    /// Edge partitions for distributed CRDT operations
    edge_partitions: parking_lot::RwLock<HashMap<String, Arc<EdgePartition>>>,

    /// Epoch manager for MVCC coordination
    epoch_manager: Arc<EpochManager>,

    /// Replica identifier for distributed operations
    replica_id: String,

    /// Flag indicating this is optimized for distributed/sync operations
    distributed_optimized: bool,
}

impl ScrdtMvcc {
    /// Create a new sCRDT-MVCC instance
    pub fn new(
        replica_id: String,
        octree_bounds: BoundingBox,
        epoch_manager: Arc<EpochManager>,
    ) -> Self {
        let crdt_manager = Arc::new(SpatialCrdtManager::new(
            replica_id.clone(),
            octree_bounds,
            epoch_manager.clone(),
        ));

        Self {
            crdt_manager,
            edge_partitions: parking_lot::RwLock::new(HashMap::new()),
            epoch_manager,
            replica_id,
            distributed_optimized: true,
        }
    }

    /// Add a new spatial entity with fencing constraints
    pub fn add_entity(&self, entity_id: u64, position: Vec3, fence: BoundingBox) -> Result<()> {
        self.crdt_manager.add_entity(entity_id, position, fence)
    }

    /// Get an entity by ID
    pub fn get_entity(&self, entity_id: u64) -> Option<SpatialEntityState> {
        self.crdt_manager.get_entity(entity_id)
    }

    /// Perform fenced merge operation from another replica
    pub fn fenced_merge(&self, merge_op: FencedMergeOperation) -> Result<()> {
        self.crdt_manager.fenced_merge(merge_op)
    }

    /// Query entities within a spatial region respecting fence constraints
    pub fn query_in_region(&self, bounds: &BoundingBox) -> Vec<u64> {
        self.crdt_manager.query_in_region(bounds)
    }

    /// Resolve conflicts between multiple entity states
    pub fn resolve_spatial_conflicts(
        &self,
        entity_id: u64,
        conflicting_states: Vec<SpatialEntityState>,
    ) -> Result<SpatialEntityState> {
        self.crdt_manager
            .resolve_conflicts(entity_id, conflicting_states)
    }

    /// Check if optimized for distributed operations
    pub fn is_distributed_optimized(&self) -> bool {
        self.distributed_optimized
    }

    /// Get the replica identifier
    pub fn replica_id(&self) -> &str {
        &self.replica_id
    }

    /// Get all managed entities
    pub fn get_all_entities(&self) -> Vec<SpatialEntityState> {
        self.crdt_manager.get_all_entities()
    }

    /// Create a new edge partition
    pub fn create_edge_partition(
        &self,
        partition_id: String,
        spatial_bounds: BoundingBox,
    ) -> Result<Arc<EdgePartition>> {
        let mut partitions = self.edge_partitions.write();

        if partitions.contains_key(&partition_id) {
            return Err(anyhow::anyhow!("Partition {partition_id} already exists"));
        }

        let partition = Arc::new(EdgePartition::new(partition_id.clone(), spatial_bounds));
        partition.add_replica(self.replica_id.clone());

        partitions.insert(partition_id, partition.clone());
        Ok(partition)
    }

    /// Get an edge partition by ID
    pub fn get_edge_partition(&self, partition_id: &str) -> Option<Arc<EdgePartition>> {
        let partitions = self.edge_partitions.read();
        partitions.get(partition_id).cloned()
    }

    /// Sync edge partition with another replica's partition
    pub fn sync_partitions(
        &self,
        partition_id: &str,
        other_partition: &EdgePartition,
    ) -> Result<()> {
        let partitions = self.edge_partitions.read();
        let partition = partitions
            .get(partition_id)
            .ok_or_else(|| anyhow::anyhow!("Partition {partition_id} not found"))?;

        partition.sync_with(other_partition)
    }

    /// Perform fenced merge and assign merge timestamp
    ///
    /// This transforms CRDT state into core transactions per PRD
    pub fn fenced_merge_with_timestamp(
        &self,
        merge_op: FencedMergeOperation,
        merge_ts: Epoch,
    ) -> Result<()> {
        // Record merge timestamp
        let mut updated_merge_op = merge_op.clone();
        updated_merge_op.epoch = merge_ts;

        // Perform the merge
        self.fenced_merge(updated_merge_op)
    }

    /// Get all edge partitions
    pub fn get_all_edge_partitions(&self) -> Vec<Arc<EdgePartition>> {
        let partitions = self.edge_partitions.read();
        partitions.values().cloned().collect()
    }

    // ========== TRANSACTION API (Task 44) ==========

    /// Create uncommitted CRDT state (delegate to crdt_manager)
    pub fn create_version_uncommitted(&self, entity: SpatialEntityState) -> Result<()> {
        self.crdt_manager.create_version_uncommitted(entity)
    }

    /// Publish transaction (delegate to crdt_manager)
    pub fn publish(&self, tx_id: u64) -> Result<()> {
        self.crdt_manager.publish(tx_id)
    }

    /// Rollback transaction (delegate to crdt_manager)
    pub fn rollback(&self, tx_id: u64) -> Result<()> {
        self.crdt_manager.rollback(tx_id)
    }

    /// Garbage collect aborted CRDT states (delegate to crdt_manager)
    pub fn gc_aborted_versions(&self) -> Result<GcStats> {
        self.crdt_manager.gc_aborted_versions()
    }
}

// ========== MVCC Mode Coordinator Implementation ==========

/// Snapshot wrapper for sCRDT-MVCC that implements ModeSnapshot trait
pub struct ScrdtModeSnapshot {
    snapshot_epoch: Epoch,
    entity_states: HashMap<u64, SpatialEntityState>,
}

impl ModeSnapshot for ScrdtModeSnapshot {
    fn epoch(&self) -> Epoch {
        self.snapshot_epoch
    }

    fn read_node(&self, node_id: u64) -> Result<NodeRec> {
        // Get CRDT entity state and convert to NodeRec
        let entity = self
            .entity_states
            .get(&node_id)
            .ok_or_else(|| anyhow::anyhow!("Entity {node_id} not found in sCRDT snapshot"))?;

        Ok(NodeRec {
            id: entity.entity_id,
            x: entity.position.x,
            y: entity.position.y,
            z: entity.position.z,
            edge_off: 0,
            edge_len: 0,
            morton_code: 0,
            flags: if entity.is_deleted { 1 } else { 0 },
            begin_ts: entity.creation_epoch.0,
            end_ts: if entity.is_deleted {
                entity.update_epoch.0
            } else {
                u64::MAX
            },
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        })
    }

    fn read_edges(&self, _node: &NodeRec) -> Result<Vec<EdgeRec>> {
        // sCRDT-MVCC manages entity states, edge partitions are separate
        Ok(Vec::new())
    }

    fn is_valid(&self) -> bool {
        // sCRDT snapshots are always valid (CRDT state is immutable)
        true
    }
}

impl MvccModeCoordinator for ScrdtMvcc {
    fn create_snapshot(&self, epoch: Epoch) -> Result<Box<dyn ModeSnapshot>> {
        // Clone all entity states at snapshot epoch
        let entity_states = {
            let states = self.crdt_manager.entity_states.read();
            states.clone()
        };

        Ok(Box::new(ScrdtModeSnapshot {
            snapshot_epoch: epoch,
            entity_states,
        }))
    }

    fn apply_deltas(&self, _epoch: Epoch) -> Result<()> {
        // sCRDT applies changes via fenced merge operations
        Ok(())
    }

    fn perform_gc(&self, min_active_epoch: Option<Epoch>) -> Result<()> {
        if let Some(min_epoch) = min_active_epoch {
            // Remove tombstoned entities older than min_epoch
            let mut states = self.crdt_manager.entity_states.write();
            states.retain(|_, entity| !(entity.is_deleted && entity.update_epoch < min_epoch));
        }
        Ok(())
    }

    fn get_statistics(&self) -> u64 {
        // Return number of active entities
        let states = self.crdt_manager.entity_states.read();
        states.len() as u64
    }

    fn begin_tx(&self) -> Result<Epoch> {
        Ok(self.epoch_manager.next_timestamp())
    }

    fn commit_tx(&self, _epoch: Epoch) -> Result<()> {
        // Commits happen via fenced merge operations
        Ok(())
    }

    fn gc_epoch(&self, min_epoch: Epoch) -> Result<()> {
        // Remove tombstoned entities before min_epoch
        let mut states = self.crdt_manager.entity_states.write();
        states.retain(|_, entity| !(entity.is_deleted && entity.update_epoch.0 < min_epoch.0));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn test_spatial_entity_state_creation() {
        let fence = BoundingBox::new(Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0));
        let entity = SpatialEntityState::new(1, Vec3::new(0.0, 0.0, 0.0), "replica1", fence);

        assert_eq!(entity.entity_id, 1);
        assert_eq!(entity.position, Vec3::new(0.0, 0.0, 0.0));
        assert!(entity.version_vector.contains_key("replica1"));
        assert_eq!(entity.version_vector.get("replica1").unwrap(), &1);
        assert!(!entity.is_deleted);
    }

    #[test]
    fn test_spatial_entity_position_validation() {
        let fence = BoundingBox::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(5.0, 5.0, 5.0));
        let entity = SpatialEntityState::new(1, Vec3::new(1.0, 1.0, 1.0), "replica1", fence);

        // Valid positions
        assert!(entity.is_valid_position(Vec3::new(2.0, 3.0, 4.0)));
        assert!(entity.is_valid_position(Vec3::new(0.0, 0.0, 0.0))); // On bounds
        assert!(entity.is_valid_position(Vec3::new(5.0, 5.0, 5.0))); // On bounds

        // Invalid positions
        assert!(!entity.is_valid_position(Vec3::new(-1.0, 0.0, 0.0))); // Outside fence
        assert!(!entity.is_valid_position(Vec3::new(0.0, -1.0, 0.0))); // Outside fence
        assert!(!entity.is_valid_position(Vec3::new(0.0, 0.0, 6.0))); // Outside fence
    }

    #[test]
    fn test_spatial_crdt_manager_creation() {
        let epoch_manager = Arc::new(EpochManager::new());
        let bounds = BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));

        let manager = SpatialCrdtManager::new("test_replica".to_string(), bounds, epoch_manager);
        let entities = manager.get_all_entities();
        assert!(entities.is_empty());
    }

    #[test]
    fn test_entity_addition_and_retrieval() {
        let epoch_manager = Arc::new(EpochManager::new());
        let bounds = BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));

        let scrdt_mvcc = ScrdtMvcc::new("test_replica".to_string(), bounds, epoch_manager);

        // Add an entity
        let entity_fence = BoundingBox::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0));
        scrdt_mvcc
            .add_entity(1, Vec3::new(0.5, 0.5, 0.5), entity_fence)
            .unwrap();

        // Retrieve the entity
        let entity = scrdt_mvcc.get_entity(1).unwrap();
        assert_eq!(entity.entity_id, 1);
        assert_eq!(entity.position, Vec3::new(0.5, 0.5, 0.5));
        assert!(entity.is_valid_position(Vec3::new(0.5, 0.5, 0.5)));
    }

    #[test]
    fn test_fenced_merge_operations() {
        let epoch_manager = Arc::new(EpochManager::new());
        let bounds = BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));

        let scrdt_mvcc = ScrdtMvcc::new("test_replica".to_string(), bounds, epoch_manager);

        // Add an entity with fence
        let entity_fence = BoundingBox::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(2.0, 2.0, 2.0));
        scrdt_mvcc
            .add_entity(1, Vec3::new(1.0, 1.0, 1.0), entity_fence.clone())
            .unwrap();

        // Try to merge with a position inside the fence
        let mut merge_entity = SpatialEntityState::new(
            1,
            Vec3::new(1.5, 1.5, 1.5),
            "replica2",
            entity_fence.clone(),
        );
        merge_entity.update_epoch = Epoch::new(10); // Higher epoch

        let merge_op = FencedMergeOperation {
            source_replica: "replica2".to_string(),
            dest_replica: "test_replica".to_string(),
            entity: merge_entity,
            merge_fence: entity_fence.clone(),
            epoch: Epoch::new(10),
        };

        // This should succeed (position is within fence)
        assert!(scrdt_mvcc.fenced_merge(merge_op).is_ok());
    }

    #[test]
    fn test_fenced_merge_violation() {
        let epoch_manager = Arc::new(EpochManager::new());
        let bounds = BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));

        let scrdt_mvcc = ScrdtMvcc::new("test_replica".to_string(), bounds, epoch_manager);

        // Add an entity with fence
        let entity_fence = BoundingBox::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0));
        scrdt_mvcc
            .add_entity(1, Vec3::new(0.5, 0.5, 0.5), entity_fence.clone())
            .unwrap();

        // Try to merge with a position outside the fence
        let mut merge_entity = SpatialEntityState::new(
            1,
            Vec3::new(5.0, 5.0, 5.0),
            "replica2",
            entity_fence.clone(),
        );
        merge_entity.update_epoch = Epoch::new(10); // Higher epoch

        let merge_op = FencedMergeOperation {
            source_replica: "replica2".to_string(),
            dest_replica: "test_replica".to_string(),
            entity: merge_entity,
            merge_fence: entity_fence, // Original fence should reject position (5,5,5)
            epoch: Epoch::new(10),
        };

        // This should fail (position is outside fence)
        assert!(scrdt_mvcc.fenced_merge(merge_op).is_err());
    }

    #[test]
    fn test_distributed_optimization_flag() {
        let epoch_manager = Arc::new(EpochManager::new());
        let bounds = BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));

        let scrdt_mvcc = ScrdtMvcc::new("test_replica".to_string(), bounds, epoch_manager);
        assert!(scrdt_mvcc.is_distributed_optimized());
    }

    #[test]
    fn test_lww_element_set_basic() {
        let mut set = LwwElementSet::new();

        // Add elements with timestamps
        set.add(1, 100);
        set.add(2, 200);

        assert!(set.contains(1));
        assert!(set.contains(2));
        assert!(!set.contains(3));

        // Remove element
        set.remove(1, 150);
        assert!(!set.contains(1)); // Removed (remove ts > add ts)

        // Add again with higher timestamp
        set.add(1, 200);
        assert!(set.contains(1)); // Added back (add ts > remove ts)
    }

    #[test]
    fn test_lww_element_set_merge() {
        let mut set1 = LwwElementSet::new();
        set1.add(1, 100);
        set1.add(2, 200);

        let mut set2 = LwwElementSet::new();
        set2.add(2, 250); // Higher timestamp
        set2.add(3, 300);

        // Merge set2 into set1
        set1.merge(&set2);

        assert!(set1.contains(1)); // From set1
        assert!(set1.contains(2)); // From set2 (higher timestamp)
        assert!(set1.contains(3)); // From set2

        let elements = set1.elements();
        assert_eq!(elements.len(), 3);
    }

    #[test]
    fn test_lww_element_set_concurrent_operations() {
        let mut set = LwwElementSet::new();

        // Concurrent add and remove with same timestamp
        set.add(1, 100);
        set.remove(1, 100);

        // LWW: add wins when timestamps are equal
        assert!(set.contains(1));

        // Remove with higher timestamp wins
        set.remove(1, 101);
        assert!(!set.contains(1));
    }

    #[test]
    fn test_or_map_basic() {
        let mut map = OrMap::new();

        // Add values
        map.add("user:1", "tag:active", "replica1", 100);
        map.add("user:1", "tag:verified", "replica1", 101);

        let values = map.get("user:1");
        assert_eq!(values.len(), 2);
        assert!(values.contains(&"tag:active".to_string()));
        assert!(values.contains(&"tag:verified".to_string()));
    }

    #[test]
    fn test_or_map_remove() {
        let mut map = OrMap::new();

        // Add value
        map.add("user:1", "tag:active", "replica1", 100);
        assert_eq!(map.get("user:1").len(), 1);

        // Remove observed value
        map.remove("user:1", "tag:active", "replica1", 101);
        assert_eq!(map.get("user:1").len(), 0); // Should be removed
    }

    #[test]
    fn test_or_map_merge() {
        let mut map1 = OrMap::new();
        map1.add("entity:1", "label:A", "replica1", 100);

        let mut map2 = OrMap::new();
        map2.add("entity:1", "label:B", "replica2", 101);
        map2.add("entity:2", "label:C", "replica2", 102);

        // Merge map2 into map1
        map1.merge(&map2);

        let entity1_labels = map1.get("entity:1");
        assert_eq!(entity1_labels.len(), 2);
        assert!(entity1_labels.contains(&"label:A".to_string()));
        assert!(entity1_labels.contains(&"label:B".to_string()));

        let entity2_labels = map1.get("entity:2");
        assert_eq!(entity2_labels.len(), 1);
        assert!(entity2_labels.contains(&"label:C".to_string()));
    }

    #[test]
    fn test_edge_partition_creation() {
        let bounds = BoundingBox::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 10.0));

        let partition = EdgePartition::new("partition_1".to_string(), bounds);

        assert_eq!(partition.partition_id(), "partition_1");
        assert_eq!(partition.spatial_bounds().min, Vec3::new(0.0, 0.0, 0.0));
    }

    #[test]
    fn test_edge_partition_occupancy() {
        let bounds = BoundingBox::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 10.0));

        let partition = EdgePartition::new("partition_1".to_string(), bounds);

        // Mark positions as occupied
        partition.mark_occupied(1, 100);
        partition.mark_occupied(2, 101);

        assert!(partition.is_occupied(1));
        assert!(partition.is_occupied(2));
        assert!(!partition.is_occupied(3));

        // Mark position as vacant
        partition.mark_vacant(1, 102);
        assert!(!partition.is_occupied(1));
    }

    #[test]
    fn test_edge_partition_labels() {
        let bounds = BoundingBox::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 10.0));

        let partition = EdgePartition::new("partition_1".to_string(), bounds);

        // Add labels
        partition.add_label(1, "building", "replica1", 100);
        partition.add_label(1, "commercial", "replica1", 101);

        let labels = partition.get_labels(1);
        assert_eq!(labels.len(), 2);
        assert!(labels.contains(&"building".to_string()));
        assert!(labels.contains(&"commercial".to_string()));
    }

    #[test]
    fn test_edge_partition_sync() {
        let bounds = BoundingBox::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 10.0));

        let partition1 = EdgePartition::new("partition_1".to_string(), bounds);
        let partition2 = EdgePartition::new("partition_1".to_string(), bounds);

        // Add data to partition1
        partition1.mark_occupied(1, 100);
        partition1.add_label(1, "tag:A", "replica1", 100);

        // Add different data to partition2
        partition2.mark_occupied(2, 101);
        partition2.add_label(2, "tag:B", "replica2", 101);

        // Sync partition1 with partition2
        assert!(partition1.sync_with(&partition2).is_ok());

        // partition1 should now have data from both
        assert!(partition1.is_occupied(1));
        assert!(partition1.is_occupied(2));
    }

    #[test]
    fn test_scrdt_mvcc_edge_partition_creation() {
        let epoch_manager = Arc::new(EpochManager::new());
        let bounds = BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));

        let scrdt_mvcc = ScrdtMvcc::new("test_replica".to_string(), bounds, epoch_manager);

        let partition_bounds = BoundingBox::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(5.0, 5.0, 5.0));

        let partition = scrdt_mvcc.create_edge_partition("edge_1".to_string(), partition_bounds);
        assert!(partition.is_ok());

        let partition = partition.unwrap();
        assert_eq!(partition.partition_id(), "edge_1");

        // Verify we can retrieve it
        let retrieved = scrdt_mvcc.get_edge_partition("edge_1");
        assert!(retrieved.is_some());
    }

    #[test]
    fn test_scrdt_mvcc_partition_sync() {
        let epoch_manager = Arc::new(EpochManager::new());
        let bounds = BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));

        let scrdt_mvcc1 = ScrdtMvcc::new("replica1".to_string(), bounds, epoch_manager.clone());
        let scrdt_mvcc2 = ScrdtMvcc::new("replica2".to_string(), bounds, epoch_manager);

        let partition_bounds = BoundingBox::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(5.0, 5.0, 5.0));

        // Create partition on both replicas
        let partition1 = scrdt_mvcc1
            .create_edge_partition("edge_1".to_string(), partition_bounds)
            .unwrap();
        let partition2 = scrdt_mvcc2
            .create_edge_partition("edge_1".to_string(), partition_bounds)
            .unwrap();

        // Add data to partition1
        partition1.mark_occupied(1, 100);

        // Add data to partition2
        partition2.mark_occupied(2, 101);

        // Sync partition1 with partition2's data
        assert!(scrdt_mvcc1.sync_partitions("edge_1", &partition2).is_ok());

        // Verify merge worked
        let synced_partition = scrdt_mvcc1.get_edge_partition("edge_1").unwrap();
        assert!(synced_partition.is_occupied(1)); // From partition1
        assert!(synced_partition.is_occupied(2)); // From partition2
    }

    #[test]
    fn test_fenced_merge_with_timestamp() {
        let epoch_manager = Arc::new(EpochManager::new());
        let bounds = BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0));

        let scrdt_mvcc = ScrdtMvcc::new("test_replica".to_string(), bounds, epoch_manager);

        // Add an entity
        let entity_fence = BoundingBox::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(2.0, 2.0, 2.0));
        scrdt_mvcc
            .add_entity(1, Vec3::new(1.0, 1.0, 1.0), entity_fence.clone())
            .unwrap();

        // Create merge operation
        let merge_entity = SpatialEntityState::new(
            1,
            Vec3::new(1.5, 1.5, 1.5),
            "replica2",
            entity_fence.clone(),
        );

        let merge_op = FencedMergeOperation {
            source_replica: "replica2".to_string(),
            dest_replica: "test_replica".to_string(),
            entity: merge_entity,
            merge_fence: entity_fence,
            epoch: Epoch::new(0), // Will be overwritten
        };

        // Perform fenced merge with explicit timestamp
        let merge_ts = Epoch::new(1000);
        assert!(scrdt_mvcc
            .fenced_merge_with_timestamp(merge_op, merge_ts)
            .is_ok());
    }
}
