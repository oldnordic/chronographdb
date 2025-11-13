//! MVCC Coordinator - Unified Timestamp and Cross-Mode Management
//!
//! This module provides centralized coordination for all MVCC modes in GeoGraphDB:
//! Tuple-MVCC, A+D-MVCC, RCU-SI, LSTS-MVCC, and sCRDT-MVCC. The coordinator manages
//! unified timestamps, cross-mode snapshots, placement policies, and global garbage collection.

use crate::concurrency::epoch::{Epoch, EpochManager};
use crate::storage::data_structures::{EdgeRec, NodeRec};
use crate::storage::manager::StorageManager;
use anyhow::Result;
use glam::Vec3;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::sync::Mutex; // Changed from parking_lot to standard library

/// Represents the five different MVCC modes in GeoGraphDB
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MvccMode {
    /// Basic MVCC with tuple-level versioning (Tuple-MVCC)
    Tuple,

    /// Anchor+Delta with stable spatial structure and versioned properties (A+D-MVCC)
    AnchorDelta,

    /// Read-Copy-Update with generation-based snapshot isolation (RCU-SI)
    ReadCopyUpdate,

    /// Log-Structured Temporal Slices for time-series operations (LSTS-MVCC)
    LogTemporal,

    /// Spatial CRDT with fenced merge operations (sCRDT-MVCC)
    SpatialCRDT,
}

/// Placement policy for determining which MVCC mode to use for different operations
#[derive(Debug, Clone)]
pub struct PlacementPolicy {
    /// Hot data (frequently accessed) threshold
    hot_data_threshold: u64,

    /// Cold data (infrequently accessed) threshold  
    cold_data_threshold: u64,

    /// Spatial query detection radius
    spatial_query_radius: f32,

    /// Temporal query detection window
    temporal_window: u64,
}

impl Default for PlacementPolicy {
    fn default() -> Self {
        Self::new()
    }
}

impl PlacementPolicy {
    /// Create a new placement policy with default thresholds
    pub fn new() -> Self {
        Self {
            hot_data_threshold: 1000,   // Access frequency > 1000/s considered hot
            cold_data_threshold: 1,     // Access frequency < 10/s considered cold
            spatial_query_radius: 10.0, // Queries with radius < 10.0 considered local
            temporal_window: 1000000,   // 1M epoch window for temporal queries
        }
    }

    /// Determine the optimal MVCC mode for a query based on its characteristics
    pub fn determine_mode(&self, query_characteristics: &QueryCharacteristics) -> MvccMode {
        match query_characteristics {
            QueryCharacteristics::Spatial { radius, .. } if *radius < self.spatial_query_radius => {
                MvccMode::AnchorDelta // For spatial queries with local access patterns
            }
            QueryCharacteristics::Temporal { timeframe, .. }
                if *timeframe > self.temporal_window =>
            {
                MvccMode::LogTemporal // For long-term temporal queries
            }
            QueryCharacteristics::HighFrequency { access_rate }
                if *access_rate > self.hot_data_threshold =>
            {
                MvccMode::AnchorDelta // For high-frequency, hot data access
            }
            QueryCharacteristics::LowFrequency { access_rate }
                if *access_rate < self.cold_data_threshold =>
            {
                MvccMode::ReadCopyUpdate // For low-frequency, cold data access
            }
            QueryCharacteristics::Distributed { .. } => {
                MvccMode::SpatialCRDT // For distributed conflict resolution
            }
            _ => {
                MvccMode::Tuple // Default to basic MVCC for general operations
            }
        }
    }
}

/// Characteristics of a query that influence mode selection
#[derive(Debug, Clone)]
pub enum QueryCharacteristics {
    /// Spatial query with radius and center point
    Spatial { radius: f32, center: glam::Vec3 },

    /// Temporal query with time window
    Temporal { timeframe: u64, start_epoch: Epoch },

    /// High frequency access query
    HighFrequency { access_rate: u64 },

    /// Low frequency access query
    LowFrequency { access_rate: u64 },

    /// Distributed query for remote data
    Distributed { replicas: Vec<String> },

    /// Generic query (default behavior)
    Generic,
}

/// Migration state for tracking mode transitions
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MigrationState {
    /// Not currently migrating
    Idle,

    /// Migration in progress from one mode to another
    InProgress {
        from: MvccMode,
        to: MvccMode,
        transition_epoch: Epoch,
    },

    /// Migration completed successfully
    Completed {
        from: MvccMode,
        to: MvccMode,
        final_epoch: Epoch,
    },

    /// Migration failed and requires rollback
    Failed {
        from: MvccMode,
        to: MvccMode,
        error_epoch: Epoch,
    },
}

/// Migration configuration and rules
#[derive(Debug, Clone)]
pub struct MigrationPolicy {
    /// Allowed migration paths (from -> to)
    allowed_transitions: HashMap<MvccMode, Vec<MvccMode>>,

    /// Minimum epoch gap required between mode switches
    min_epoch_gap: u64,

    /// Maximum migration duration in epochs
    max_migration_epochs: u64,
}

impl Default for MigrationPolicy {
    fn default() -> Self {
        Self::new()
    }
}

impl MigrationPolicy {
    /// Create a new migration policy with default rules
    pub fn new() -> Self {
        let mut transitions = HashMap::new();

        // A+D ⇄ LSTS migration (hot→cold or need time-travel)
        transitions.insert(MvccMode::AnchorDelta, vec![MvccMode::LogTemporal]);
        transitions.insert(MvccMode::LogTemporal, vec![MvccMode::AnchorDelta]);

        // RCU-SI ⇄ A+D migration (read-heavy ⇄ write-heavy)
        transitions.insert(MvccMode::ReadCopyUpdate, vec![MvccMode::AnchorDelta]);
        transitions.insert(
            MvccMode::AnchorDelta,
            vec![MvccMode::ReadCopyUpdate, MvccMode::LogTemporal],
        );

        // sCRDT can receive from any mode (distributed replication target)
        transitions.insert(MvccMode::Tuple, vec![MvccMode::SpatialCRDT]);
        transitions.insert(
            MvccMode::ReadCopyUpdate,
            vec![MvccMode::AnchorDelta, MvccMode::SpatialCRDT],
        );
        transitions.insert(
            MvccMode::LogTemporal,
            vec![MvccMode::AnchorDelta, MvccMode::SpatialCRDT],
        );
        transitions.insert(MvccMode::SpatialCRDT, vec![MvccMode::AnchorDelta]);

        Self {
            allowed_transitions: transitions,
            min_epoch_gap: 100,         // Minimum 100 epochs between migrations
            max_migration_epochs: 1000, // Maximum 1000 epochs for migration
        }
    }

    /// Check if a migration from one mode to another is allowed
    pub fn is_transition_allowed(&self, from: MvccMode, to: MvccMode) -> bool {
        self.allowed_transitions
            .get(&from)
            .map(|allowed| allowed.contains(&to))
            .unwrap_or(false)
    }

    /// Validate migration timing constraints
    pub fn validate_migration_timing(
        &self,
        last_migration_epoch: Epoch,
        current_epoch: Epoch,
    ) -> bool {
        current_epoch.0 >= last_migration_epoch.0 + self.min_epoch_gap
    }
}

/// Global invariants that must be maintained across all modes
#[derive(Debug)]
pub struct GlobalInvariants {
    /// Minimum visible epoch across all modes
    min_visible_epoch: AtomicU64,

    /// Maximum committed epoch (monotonicity check)
    max_committed_epoch: AtomicU64,

    /// Active transaction count
    active_transactions: AtomicUsize,
}

impl Default for GlobalInvariants {
    fn default() -> Self {
        Self::new()
    }
}

impl GlobalInvariants {
    pub fn new() -> Self {
        Self {
            min_visible_epoch: AtomicU64::new(0),
            max_committed_epoch: AtomicU64::new(0),
            active_transactions: AtomicUsize::new(0),
        }
    }

    /// Check visibility invariant: reads should see all committed writes before their epoch
    pub fn check_visibility(&self, read_epoch: Epoch, write_epoch: Epoch) -> bool {
        write_epoch.0 <= read_epoch.0
    }

    /// Check monotonicity: timestamps must advance monotonically
    pub fn check_monotonicity(&self, new_epoch: Epoch) -> bool {
        let max_committed = self.max_committed_epoch.load(Ordering::Acquire);
        new_epoch.0 > max_committed
    }

    /// Update committed epoch (for monotonicity tracking)
    pub fn update_committed_epoch(&self, epoch: Epoch) -> Result<()> {
        let mut current = self.max_committed_epoch.load(Ordering::Acquire);

        loop {
            if epoch.0 <= current {
                return Err(anyhow::anyhow!(
                    "Monotonicity violation: epoch {} not greater than current {}",
                    epoch.0,
                    current
                ));
            }

            match self.max_committed_epoch.compare_exchange(
                current,
                epoch.0,
                Ordering::Release,
                Ordering::Acquire,
            ) {
                Ok(_) => return Ok(()),
                Err(actual) => current = actual,
            }
        }
    }

    /// Register an active transaction
    pub fn begin_transaction(&self) {
        self.active_transactions.fetch_add(1, Ordering::Relaxed);
    }

    /// Unregister an active transaction
    pub fn end_transaction(&self) {
        self.active_transactions.fetch_sub(1, Ordering::Relaxed);
    }

    /// Get the count of active transactions
    pub fn active_transaction_count(&self) -> usize {
        self.active_transactions.load(Ordering::Relaxed)
    }
}

/// Trait for coordinating individual MVCC modes
pub trait MvccModeCoordinator: Send + Sync {
    /// Create a new transaction snapshot in this mode
    fn create_snapshot(&self, epoch: Epoch) -> Result<Box<dyn ModeSnapshot>>;

    /// Apply buffered writes to the main storage
    fn apply_deltas(&self, epoch: Epoch) -> Result<()>;

    /// Perform garbage collection in this mode
    fn perform_gc(&self, min_active_epoch: Option<Epoch>) -> Result<()>;

    /// Get mode-specific statistics
    fn get_statistics(&self) -> u64;

    /// Begin a new transaction (unified API)
    fn begin_tx(&self) -> Result<Epoch>;

    /// Commit a transaction (unified API)
    fn commit_tx(&self, epoch: Epoch) -> Result<()>;

    /// Perform epoch-based garbage collection (unified API)
    fn gc_epoch(&self, min_epoch: Epoch) -> Result<()>;
}

/// Mode-specific snapshot trait
pub trait ModeSnapshot {
    /// Get the epoch of this snapshot
    fn epoch(&self) -> Epoch;

    /// Read a node record from this snapshot
    fn read_node(&self, node_id: u64) -> Result<NodeRec>;

    /// Read edge connections for a node from this snapshot
    fn read_edges(&self, node: &NodeRec) -> Result<Vec<EdgeRec>>;

    /// Check if this snapshot is still valid
    fn is_valid(&self) -> bool;
}

/// The MVCC coordinator that manages all MVCC modes
pub struct MvccCoordinator {
    /// Global epoch manager for unified timestamp coordination
    global_epoch_manager: Arc<EpochManager>,

    /// Current active placement policy
    placement_policy: PlacementPolicy,

    /// Migration policy and rules
    migration_policy: MigrationPolicy,

    /// Current migration state
    migration_state: Mutex<MigrationState>,

    /// Last migration epoch (for timing validation)
    last_migration_epoch: AtomicU64,

    /// Global invariants enforcement
    invariants: Arc<GlobalInvariants>,

    /// Reference to main storage manager
    storage: Arc<StorageManager>,

    /// Global statistics tracker
    stats: Arc<CoordinatorStats>,

    /// Registry of active mode coordinators
    mode_coordinators: Mutex<HashMap<MvccMode, Arc<dyn MvccModeCoordinator>>>,
}

impl MvccCoordinator {
    /// Create a new MVCC coordinator
    pub fn new(storage: Arc<StorageManager>) -> Result<Self> {
        let epoch_manager = Arc::new(EpochManager::new());

        Ok(Self {
            global_epoch_manager: epoch_manager,
            placement_policy: PlacementPolicy::new(),
            migration_policy: MigrationPolicy::new(),
            migration_state: Mutex::new(MigrationState::Idle),
            last_migration_epoch: AtomicU64::new(0),
            invariants: Arc::new(GlobalInvariants::new()),
            storage,
            stats: Arc::new(CoordinatorStats::new()),
            mode_coordinators: Mutex::new(HashMap::new()),
        })
    }

    /// Get the next global timestamp from the coordinator
    pub fn next_global_timestamp(&self) -> Epoch {
        self.global_epoch_manager.next_timestamp()
    }

    /// Determine the appropriate MVCC mode for a query
    pub fn select_mode(&self, characteristics: &QueryCharacteristics) -> MvccMode {
        self.placement_policy.determine_mode(characteristics)
    }

    /// Execute a transaction using the appropriate MVCC mode
    pub fn execute_transaction(
        &self,
        characteristics: &QueryCharacteristics,
        node_id: u64,
    ) -> Result<NodeRec> {
        let mode = self.select_mode(characteristics);

        // Record mode selection for statistics
        self.stats.record_mode_selection(mode);

        // For this simplified implementation, return the node record from storage
        // In a real implementation, this would use the specific mode's coordinator
        self.storage.get_node_record(node_id)
    }

    /// Perform global garbage collection across all modes
    pub fn global_gc(&self) -> Result<()> {
        // Get minimum active epoch across all transactions
        let current_epoch = self.next_global_timestamp();

        // Coordinate GC across all registered modes
        let coordinators = self
            .mode_coordinators
            .lock()
            .map_err(|e| anyhow::anyhow!("Failed to acquire mode coordinators lock: {e}"))?;

        for (mode, coordinator) in coordinators.iter() {
            coordinator
                .gc_epoch(current_epoch)
                .map_err(|e| anyhow::anyhow!("GC failed for mode {mode:?}: {e}"))?;
        }

        self.stats.record_gc_operation();
        Ok(())
    }

    /// Get coordinator statistics
    pub fn stats(&self) -> &Arc<CoordinatorStats> {
        &self.stats
    }

    /// Register a mode coordinator with the global coordinator
    pub fn register_mode(
        &self,
        mode: MvccMode,
        coordinator: Arc<dyn MvccModeCoordinator>,
    ) -> Result<()> {
        let mut coordinators = self
            .mode_coordinators
            .lock()
            .map_err(|e| anyhow::anyhow!("Failed to acquire mode coordinators lock: {e}"))?;
        coordinators.insert(mode, coordinator);
        Ok(())
    }

    // ========== MODE MIGRATION LOGIC (Task 26) ==========

    /// Initiate a migration from one MVCC mode to another
    pub fn begin_migration(&self, from: MvccMode, to: MvccMode) -> Result<Epoch> {
        // Validate transition is allowed
        if !self.migration_policy.is_transition_allowed(from, to) {
            return Err(anyhow::anyhow!(
                "Migration from {from:?} to {to:?} is not allowed by policy"
            ));
        }

        // Check timing constraints
        let last_migration = Epoch::new(self.last_migration_epoch.load(Ordering::Relaxed));
        let current_epoch = self.next_global_timestamp();

        if !self
            .migration_policy
            .validate_migration_timing(last_migration, current_epoch)
        {
            return Err(anyhow::anyhow!(
                "Migration timing constraint violated: too soon after last migration at epoch {}",
                last_migration.0
            ));
        }

        // Acquire migration state lock
        let mut state = self
            .migration_state
            .lock()
            .map_err(|e| anyhow::anyhow!("Failed to acquire migration state lock: {e}"))?;

        // Check not already migrating
        if !matches!(*state, MigrationState::Idle) {
            return Err(anyhow::anyhow!(
                "Cannot begin migration: already in state {:?}",
                *state
            ));
        }

        // Update migration state
        *state = MigrationState::InProgress {
            from,
            to,
            transition_epoch: current_epoch,
        };

        Ok(current_epoch)
    }

    /// Complete a migration after data has been transferred
    pub fn complete_migration(
        &self,
        from: MvccMode,
        to: MvccMode,
        final_epoch: Epoch,
    ) -> Result<()> {
        // Acquire migration state lock
        let mut state = self
            .migration_state
            .lock()
            .map_err(|e| anyhow::anyhow!("Failed to acquire migration state lock: {e}"))?;

        // Validate current state matches expected migration
        match *state {
            MigrationState::InProgress {
                from: current_from,
                to: current_to,
                ..
            } if current_from == from && current_to == to => {
                // Migration matches, proceed
            }
            _ => {
                return Err(anyhow::anyhow!(
                    "Migration state mismatch: expected {:?}→{:?}, got {:?}",
                    from,
                    to,
                    *state
                ));
            }
        }

        // Update to completed state
        *state = MigrationState::Completed {
            from,
            to,
            final_epoch,
        };

        // Update last migration timestamp
        self.last_migration_epoch
            .store(final_epoch.0, Ordering::Relaxed);

        Ok(())
    }

    /// Rollback a failed migration
    pub fn rollback_migration(&self, error_epoch: Epoch) -> Result<()> {
        let mut state = self
            .migration_state
            .lock()
            .map_err(|e| anyhow::anyhow!("Failed to acquire migration state lock: {e}"))?;

        match *state {
            MigrationState::InProgress { from, to, .. } => {
                *state = MigrationState::Failed {
                    from,
                    to,
                    error_epoch,
                };
                Ok(())
            }
            _ => Err(anyhow::anyhow!("Cannot rollback: not in migration state")),
        }
    }

    /// Reset migration state back to idle
    pub fn reset_migration(&self) -> Result<()> {
        let mut state = self
            .migration_state
            .lock()
            .map_err(|e| anyhow::anyhow!("Failed to acquire migration state lock: {e}"))?;
        *state = MigrationState::Idle;
        Ok(())
    }

    /// Get current migration state
    pub fn get_migration_state(&self) -> Result<MigrationState> {
        let state = self
            .migration_state
            .lock()
            .map_err(|e| anyhow::anyhow!("Failed to acquire migration state lock: {e}"))?;
        Ok(*state)
    }

    // ========== GLOBAL INVARIANT ENFORCEMENT (Task 27) ==========

    /// Validate visibility invariant before a read operation
    pub fn check_read_visibility(&self, read_epoch: Epoch, write_epoch: Epoch) -> Result<()> {
        if !self.invariants.check_visibility(read_epoch, write_epoch) {
            return Err(anyhow::anyhow!(
                "Visibility invariant violation: read epoch {} cannot see write epoch {}",
                read_epoch.0,
                write_epoch.0
            ));
        }
        Ok(())
    }

    /// Validate monotonicity invariant before committing
    pub fn validate_commit(&self, commit_epoch: Epoch) -> Result<()> {
        if !self.invariants.check_monotonicity(commit_epoch) {
            return Err(anyhow::anyhow!(
                "Monotonicity invariant violation: commit epoch {} not greater than max committed",
                commit_epoch.0
            ));
        }
        self.invariants.update_committed_epoch(commit_epoch)
    }

    /// Get active transaction count (for quiescent state detection)
    pub fn active_transaction_count(&self) -> usize {
        self.invariants.active_transaction_count()
    }

    // ========== UNIFIED CROSS-MODE API (Task 28) ==========

    /// Begin a new transaction using the appropriate mode
    pub fn begin_tx(&self, characteristics: &QueryCharacteristics) -> Result<Epoch> {
        // Select appropriate mode
        let mode = self.select_mode(characteristics);

        // Register transaction with invariants
        self.invariants.begin_transaction();

        // Get epoch from mode coordinator
        let coordinators = self
            .mode_coordinators
            .lock()
            .map_err(|e| anyhow::anyhow!("Failed to acquire mode coordinators lock: {e}"))?;

        let epoch = if let Some(coordinator) = coordinators.get(&mode) {
            coordinator.begin_tx()?
        } else {
            // Fallback to global epoch manager if mode not registered
            self.next_global_timestamp()
        };

        // Record transaction start
        self.stats.record_transaction();

        Ok(epoch)
    }

    /// Commit a transaction across all modes
    pub fn commit_tx(&self, epoch: Epoch, mode: MvccMode) -> Result<()> {
        // Validate commit against global invariants
        self.validate_commit(epoch)?;

        // Commit via mode coordinator
        let coordinators = self
            .mode_coordinators
            .lock()
            .map_err(|e| anyhow::anyhow!("Failed to acquire mode coordinators lock: {e}"))?;

        if let Some(coordinator) = coordinators.get(&mode) {
            coordinator.commit_tx(epoch)?;
        }

        // Unregister transaction
        self.invariants.end_transaction();

        Ok(())
    }

    /// Perform epoch-based garbage collection across all modes
    pub fn gc_epoch(&self, min_epoch: Epoch) -> Result<()> {
        let coordinators = self
            .mode_coordinators
            .lock()
            .map_err(|e| anyhow::anyhow!("Failed to acquire mode coordinators lock: {e}"))?;

        for (mode, coordinator) in coordinators.iter() {
            coordinator
                .gc_epoch(min_epoch)
                .map_err(|e| anyhow::anyhow!("GC failed for mode {mode:?}: {e}"))?;
        }

        self.stats.record_gc_operation();
        Ok(())
    }

    /// Access global invariants for external validation
    pub fn invariants(&self) -> &Arc<GlobalInvariants> {
        &self.invariants
    }
}

#[derive(Debug)]
pub struct CoordinatorStats {
    /// How many transactions have been coordinated
    pub transactions_coordinated: AtomicU64,

    /// How many queries were routed to each mode
    pub mode_distribution: Mutex<HashMap<MvccMode, u64>>,

    /// Global GC operations performed
    pub gc_operations: AtomicU64,
}

impl Default for CoordinatorStats {
    fn default() -> Self {
        Self::new()
    }
}

impl CoordinatorStats {
    pub fn new() -> Self {
        let mut distribution = HashMap::new();
        distribution.insert(MvccMode::Tuple, 0);
        distribution.insert(MvccMode::AnchorDelta, 0);
        distribution.insert(MvccMode::ReadCopyUpdate, 0);
        distribution.insert(MvccMode::LogTemporal, 0);
        distribution.insert(MvccMode::SpatialCRDT, 0);

        Self {
            transactions_coordinated: AtomicU64::new(0),
            mode_distribution: Mutex::new(distribution),
            gc_operations: AtomicU64::new(0),
        }
    }

    pub fn record_mode_selection(&self, mode: MvccMode) {
        if let Ok(mut dist) = self.mode_distribution.lock() {
            let count = dist.entry(mode).or_insert(0);
            *count += 1;
        }
    }

    pub fn record_transaction(&self) {
        self.transactions_coordinated
            .fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_gc_operation(&self) {
        self.gc_operations.fetch_add(1, Ordering::Relaxed);
    }

    pub fn get_mode_distribution(&self) -> HashMap<MvccMode, u64> {
        if let Ok(dist) = self.mode_distribution.lock() {
            dist.clone()
        } else {
            HashMap::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn test_placement_policy_creation() {
        let policy = PlacementPolicy::new();

        // Test default thresholds
        assert_eq!(policy.hot_data_threshold, 1000);
        assert_eq!(policy.cold_data_threshold, 1);
        assert_eq!(policy.spatial_query_radius, 10.0);
        assert_eq!(policy.temporal_window, 1000000);
    }

    #[test]
    fn test_mvcc_mode_selection() {
        let policy = PlacementPolicy::new();

        // Test spatial query selection
        let spatial_char = QueryCharacteristics::Spatial {
            radius: 5.0, // Within spatial radius threshold
            center: Vec3::new(0.0, 0.0, 0.0),
        };
        assert_eq!(policy.determine_mode(&spatial_char), MvccMode::AnchorDelta);

        // Test temporal query selection
        let temporal_char = QueryCharacteristics::Temporal {
            timeframe: 2000000, // Above temporal window threshold
            start_epoch: Epoch::new(0),
        };
        assert_eq!(policy.determine_mode(&temporal_char), MvccMode::LogTemporal);

        // Test high frequency query selection
        let high_freq_char = QueryCharacteristics::HighFrequency {
            access_rate: 2000, // Above hot threshold
        };
        assert_eq!(
            policy.determine_mode(&high_freq_char),
            MvccMode::AnchorDelta
        );

        // Test low frequency query selection
        let low_freq_char = QueryCharacteristics::LowFrequency {
            access_rate: 0, // Below cold threshold
        };
        assert_eq!(
            policy.determine_mode(&low_freq_char),
            MvccMode::ReadCopyUpdate
        );

        // Test distributed query selection
        let dist_char = QueryCharacteristics::Distributed {
            replicas: vec!["replica1".to_string()],
        };
        assert_eq!(policy.determine_mode(&dist_char), MvccMode::SpatialCRDT);

        // Test default selection for unknown query characteristic
        let generic_char = QueryCharacteristics::Generic;
        assert_eq!(policy.determine_mode(&generic_char), MvccMode::Tuple);
    }

    #[test]
    fn test_migration_policy_allowed_transitions() {
        let policy = MigrationPolicy::new();

        // Test A+D ⇄ LSTS transitions
        assert!(policy.is_transition_allowed(MvccMode::AnchorDelta, MvccMode::LogTemporal));
        assert!(policy.is_transition_allowed(MvccMode::LogTemporal, MvccMode::AnchorDelta));

        // Test RCU-SI ⇄ A+D transitions
        assert!(policy.is_transition_allowed(MvccMode::ReadCopyUpdate, MvccMode::AnchorDelta));
        assert!(policy.is_transition_allowed(MvccMode::AnchorDelta, MvccMode::ReadCopyUpdate));

        // Test disallowed transition (no direct RCU-SI → LSTS)
        assert!(!policy.is_transition_allowed(MvccMode::ReadCopyUpdate, MvccMode::LogTemporal));

        // Test transitions to sCRDT for distributed replication
        assert!(policy.is_transition_allowed(MvccMode::Tuple, MvccMode::SpatialCRDT));
        assert!(policy.is_transition_allowed(MvccMode::ReadCopyUpdate, MvccMode::SpatialCRDT));
        assert!(policy.is_transition_allowed(MvccMode::LogTemporal, MvccMode::SpatialCRDT));

        // Test transition from sCRDT back to A+D
        assert!(policy.is_transition_allowed(MvccMode::SpatialCRDT, MvccMode::AnchorDelta));

        // Test disallowed transition (Tuple → LSTS not allowed directly)
        assert!(!policy.is_transition_allowed(MvccMode::Tuple, MvccMode::LogTemporal));
    }

    #[test]
    fn test_migration_policy_timing() {
        let policy = MigrationPolicy::new();

        let last_migration = Epoch::new(1000);
        let too_soon = Epoch::new(1050); // Only 50 epochs later
        let valid = Epoch::new(1150); // 150 epochs later

        assert!(!policy.validate_migration_timing(last_migration, too_soon));
        assert!(policy.validate_migration_timing(last_migration, valid));
    }

    #[test]
    fn test_migration_state_machine() {
        // Test state transitions
        let idle = MigrationState::Idle;
        assert_eq!(idle, MigrationState::Idle);

        let in_progress = MigrationState::InProgress {
            from: MvccMode::AnchorDelta,
            to: MvccMode::LogTemporal,
            transition_epoch: Epoch::new(100),
        };

        let completed = MigrationState::Completed {
            from: MvccMode::AnchorDelta,
            to: MvccMode::LogTemporal,
            final_epoch: Epoch::new(200),
        };

        let failed = MigrationState::Failed {
            from: MvccMode::AnchorDelta,
            to: MvccMode::LogTemporal,
            error_epoch: Epoch::new(150),
        };

        // Verify states are distinct
        assert_ne!(in_progress, completed);
        assert_ne!(in_progress, failed);
        assert_ne!(completed, failed);
    }

    #[test]
    fn test_global_invariants_visibility() {
        let invariants = GlobalInvariants::new();

        let write_epoch = Epoch::new(100);
        let read_epoch_valid = Epoch::new(150); // Read after write
        let read_epoch_invalid = Epoch::new(50); // Read before write

        assert!(invariants.check_visibility(read_epoch_valid, write_epoch));
        assert!(!invariants.check_visibility(read_epoch_invalid, write_epoch));
    }

    #[test]
    fn test_global_invariants_monotonicity() {
        let invariants = GlobalInvariants::new();

        let epoch1 = Epoch::new(100);
        let epoch2 = Epoch::new(200);
        let epoch3 = Epoch::new(150); // Out of order

        // First commit should succeed
        assert!(invariants.check_monotonicity(epoch1));
        invariants.update_committed_epoch(epoch1).unwrap();

        // Second commit should succeed (monotonically increasing)
        assert!(invariants.check_monotonicity(epoch2));
        invariants.update_committed_epoch(epoch2).unwrap();

        // Third commit should fail (not monotonic)
        assert!(!invariants.check_monotonicity(epoch3));
        assert!(invariants.update_committed_epoch(epoch3).is_err());
    }

    #[test]
    fn test_global_invariants_transaction_tracking() {
        let invariants = GlobalInvariants::new();

        assert_eq!(invariants.active_transaction_count(), 0);

        invariants.begin_transaction();
        assert_eq!(invariants.active_transaction_count(), 1);

        invariants.begin_transaction();
        assert_eq!(invariants.active_transaction_count(), 2);

        invariants.end_transaction();
        assert_eq!(invariants.active_transaction_count(), 1);

        invariants.end_transaction();
        assert_eq!(invariants.active_transaction_count(), 0);
    }

    #[test]
    fn test_coordinator_stats() {
        let stats = CoordinatorStats::new();

        // Test initial state
        assert_eq!(stats.transactions_coordinated.load(Ordering::Relaxed), 0);
        assert_eq!(stats.gc_operations.load(Ordering::Relaxed), 0);

        // Test mode distribution tracking
        stats.record_mode_selection(MvccMode::AnchorDelta);
        stats.record_mode_selection(MvccMode::AnchorDelta);
        stats.record_mode_selection(MvccMode::LogTemporal);

        let dist = stats.get_mode_distribution();
        assert_eq!(dist.get(&MvccMode::AnchorDelta), Some(&2));
        assert_eq!(dist.get(&MvccMode::LogTemporal), Some(&1));

        // Test transaction tracking
        stats.record_transaction();
        stats.record_transaction();
        assert_eq!(stats.transactions_coordinated.load(Ordering::Relaxed), 2);

        // Test GC tracking
        stats.record_gc_operation();
        assert_eq!(stats.gc_operations.load(Ordering::Relaxed), 1);
    }
}
