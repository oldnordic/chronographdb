//! Cross-Mode Coordinator Integration Tests (Task 30)
//!
//! Tests the MVCC coordinator's ability to orchestrate transactions across multiple
//! MVCC modes. Since individual modes don't yet implement MvccModeCoordinator trait,
//! these tests use mock coordinators to validate orchestration logic.

use anyhow::Result;
use geographdb_prototype::acceleration::mvcc_coordinator::{
    GlobalInvariants, ModeSnapshot, MvccCoordinator, MvccMode, MvccModeCoordinator,
    PlacementPolicy, QueryCharacteristics,
};
use geographdb_prototype::concurrency::epoch::{Epoch, EpochManager};
use geographdb_prototype::storage::data_structures::NodeRec;
use geographdb_prototype::storage::manager::StorageManager;
use glam::Vec3;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;

/// Mock mode coordinator for testing orchestration logic
struct MockModeCoordinator {
    mode: MvccMode,
    next_epoch: Arc<Mutex<u64>>,
    committed_epochs: Arc<Mutex<Vec<Epoch>>>,
    gc_calls: Arc<Mutex<Vec<Epoch>>>,
}

impl MockModeCoordinator {
    fn new(mode: MvccMode) -> Self {
        Self {
            mode,
            next_epoch: Arc::new(Mutex::new(1)),
            committed_epochs: Arc::new(Mutex::new(Vec::new())),
            gc_calls: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Create a new mock coordinator with a shared epoch counter
    /// This ensures all mocks use the same epoch sequence, satisfying global monotonicity invariants
    fn new_with_shared_epoch(mode: MvccMode, shared_epoch: Arc<Mutex<u64>>) -> Self {
        Self {
            mode,
            next_epoch: shared_epoch,
            committed_epochs: Arc::new(Mutex::new(Vec::new())),
            gc_calls: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn committed_count(&self) -> usize {
        self.committed_epochs.lock().unwrap().len()
    }

    fn gc_call_count(&self) -> usize {
        self.gc_calls.lock().unwrap().len()
    }
}

/// Mock snapshot implementation
struct MockSnapshot {
    epoch: Epoch,
}

impl ModeSnapshot for MockSnapshot {
    fn epoch(&self) -> Epoch {
        self.epoch
    }

    fn read_node(&self, _node_id: u64) -> Result<NodeRec> {
        // Mock implementation - returns dummy node
        Ok(NodeRec {
            id: 1,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            edge_off: 0,
            edge_len: 0,
            morton_code: 0,
            flags: 0,
            begin_ts: self.epoch.0,
            end_ts: u64::MAX,
            tx_id: 0,         // Added for Task 38
            visibility: 1,    // VERSION_COMMITTED
            _padding: [0; 7], // Added for alignment
        })
    }

    fn read_edges(
        &self,
        _node: &NodeRec,
    ) -> Result<Vec<geographdb_prototype::storage::data_structures::EdgeRec>> {
        // Mock implementation - returns empty edges
        Ok(Vec::new())
    }

    fn is_valid(&self) -> bool {
        // Mock snapshots are always valid
        true
    }
}

impl MvccModeCoordinator for MockModeCoordinator {
    fn create_snapshot(&self, epoch: Epoch) -> Result<Box<dyn ModeSnapshot>> {
        Ok(Box::new(MockSnapshot { epoch }))
    }

    fn apply_deltas(&self, _epoch: Epoch) -> Result<()> {
        Ok(())
    }

    fn perform_gc(&self, _min_active_epoch: Option<Epoch>) -> Result<()> {
        Ok(())
    }

    fn get_statistics(&self) -> u64 {
        self.committed_count() as u64
    }

    fn begin_tx(&self) -> Result<Epoch> {
        let mut next = self.next_epoch.lock().unwrap();
        let epoch = Epoch::new(*next);
        *next += 1;
        Ok(epoch)
    }

    fn commit_tx(&self, epoch: Epoch) -> Result<()> {
        self.committed_epochs.lock().unwrap().push(epoch);
        Ok(())
    }

    fn gc_epoch(&self, min_epoch: Epoch) -> Result<()> {
        self.gc_calls.lock().unwrap().push(min_epoch);
        Ok(())
    }
}

/// Helper to create coordinator with mock mode coordinators
fn create_test_coordinator_with_mocks() -> (
    Arc<MvccCoordinator>,
    HashMap<MvccMode, Arc<MockModeCoordinator>>,
) {
    use std::collections::HashMap;
    use std::env;
    use std::time::{SystemTime, UNIX_EPOCH};

    // Create unique test directory using timestamp and thread ID to avoid parallel test conflicts
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let thread_id = std::thread::current().id();
    let test_name = format!("cross_mode_coord_test_{}_{:?}", timestamp, thread_id);
    let base_path = env::temp_dir().join(format!("geodb_test_{}", test_name));
    let _ = std::fs::remove_dir_all(&base_path);
    std::fs::create_dir_all(&base_path).unwrap();

    // StorageManager::open() requires 5 arguments (base_path + 4 file sizes)
    let initial_size = 4096;
    let storage = Arc::new(
        StorageManager::open(
            &base_path,
            initial_size,
            initial_size,
            initial_size,
            initial_size,
        )
        .unwrap(),
    );

    // MvccCoordinator::new() only takes storage argument
    let coordinator = Arc::new(MvccCoordinator::new(storage).unwrap());

    // Create SHARED epoch counter for all mocks (solves monotonicity issue)
    // All mode coordinators must use the same epoch sequence to satisfy global invariants
    let shared_epoch = Arc::new(Mutex::new(1u64));

    // Create mock coordinators for each mode with shared epoch counter
    let mut mocks = HashMap::new();
    for mode in [
        MvccMode::Tuple,
        MvccMode::AnchorDelta,
        MvccMode::ReadCopyUpdate,
        MvccMode::LogTemporal,
        MvccMode::SpatialCRDT,
    ] {
        let mock = Arc::new(MockModeCoordinator::new_with_shared_epoch(
            mode,
            shared_epoch.clone(),
        ));
        coordinator.register_mode(mode, mock.clone()).unwrap(); // Unwrap the Result
        mocks.insert(mode, mock);
    }

    (coordinator, mocks)
}

#[test]
fn test_coordinator_mode_selection_spatial() {
    // Test that spatial queries select appropriate mode (AnchorDelta for local queries)

    let (coordinator, _mocks) = create_test_coordinator_with_mocks();

    let characteristics = QueryCharacteristics::Spatial {
        radius: 5.0, // Small radius -> local query
        center: Vec3::new(0.0, 0.0, 0.0),
    };

    let mode = coordinator.select_mode(&characteristics);
    assert_eq!(
        mode,
        MvccMode::AnchorDelta,
        "Local spatial queries should use AnchorDelta"
    );
}

#[test]
fn test_coordinator_mode_selection_temporal() {
    // Test that temporal queries select LogTemporal mode

    let (coordinator, _mocks) = create_test_coordinator_with_mocks();

    let characteristics = QueryCharacteristics::Temporal {
        timeframe: 2000000, // Large timeframe -> LSTS
        start_epoch: Epoch::new(1),
    };

    let mode = coordinator.select_mode(&characteristics);
    assert_eq!(
        mode,
        MvccMode::LogTemporal,
        "Long-term temporal queries should use LogTemporal"
    );
}

#[test]
fn test_coordinator_mode_selection_distributed() {
    // Test that distributed queries select SpatialCRDT mode

    let (coordinator, _mocks) = create_test_coordinator_with_mocks();

    let characteristics = QueryCharacteristics::Distributed {
        replicas: vec![
            "replica1".to_string(),
            "replica2".to_string(),
            "replica3".to_string(),
        ],
    };

    let mode = coordinator.select_mode(&characteristics);
    assert_eq!(
        mode,
        MvccMode::SpatialCRDT,
        "Distributed queries should use SpatialCRDT"
    );
}

#[test]
fn test_coordinator_begin_commit_cycle() {
    // Test basic begin_tx -> commit_tx cycle

    let (coordinator, mocks) = create_test_coordinator_with_mocks();

    // Start transaction with spatial characteristics
    let characteristics = QueryCharacteristics::Spatial {
        radius: 5.0,
        center: Vec3::new(0.0, 0.0, 0.0),
    };

    let epoch = coordinator.begin_tx(&characteristics).unwrap();
    println!("Transaction started with epoch: {}", epoch.0);

    // Commit transaction
    coordinator.commit_tx(epoch, MvccMode::AnchorDelta).unwrap();

    // Verify mock coordinator recorded the commit
    let anchor_delta_mock = mocks.get(&MvccMode::AnchorDelta).unwrap();
    assert_eq!(
        anchor_delta_mock.committed_count(),
        1,
        "AnchorDelta should have 1 commit"
    );
}

#[test]
fn test_coordinator_cross_mode_transactions() {
    // Test multiple transactions across different modes

    let (coordinator, mocks) = create_test_coordinator_with_mocks();

    // Transaction 1: Spatial (AnchorDelta)
    let spatial_char = QueryCharacteristics::Spatial {
        radius: 5.0,
        center: Vec3::new(0.0, 0.0, 0.0),
    };
    let epoch1 = coordinator.begin_tx(&spatial_char).unwrap();
    coordinator
        .commit_tx(epoch1, MvccMode::AnchorDelta)
        .unwrap();

    // Transaction 2: Temporal (LogTemporal)
    let temporal_char = QueryCharacteristics::Temporal {
        timeframe: 2000000,
        start_epoch: Epoch::new(1),
    };
    let epoch2 = coordinator.begin_tx(&temporal_char).unwrap();
    coordinator
        .commit_tx(epoch2, MvccMode::LogTemporal)
        .unwrap();

    // Transaction 3: Distributed (SpatialCRDT)
    let distributed_char = QueryCharacteristics::Distributed {
        replicas: vec![
            "replica1".to_string(),
            "replica2".to_string(),
            "replica3".to_string(),
        ],
    };
    let epoch3 = coordinator.begin_tx(&distributed_char).unwrap();
    coordinator
        .commit_tx(epoch3, MvccMode::SpatialCRDT)
        .unwrap();

    // Verify each mode recorded its commit
    assert_eq!(
        mocks.get(&MvccMode::AnchorDelta).unwrap().committed_count(),
        1
    );
    assert_eq!(
        mocks.get(&MvccMode::LogTemporal).unwrap().committed_count(),
        1
    );
    assert_eq!(
        mocks.get(&MvccMode::SpatialCRDT).unwrap().committed_count(),
        1
    );

    println!("Cross-mode transactions completed successfully");
}

#[test]
fn test_coordinator_gc_across_modes() {
    // Test garbage collection coordinated across all modes

    let (coordinator, mocks) = create_test_coordinator_with_mocks();

    // Perform GC with min_epoch = 100
    let min_epoch = Epoch::new(100);
    coordinator.gc_epoch(min_epoch).unwrap();

    // Verify all modes received GC call
    for (mode, mock) in mocks.iter() {
        assert_eq!(
            mock.gc_call_count(),
            1,
            "Mode {:?} should have received 1 GC call",
            mode
        );
    }

    println!("GC coordinated across all 5 modes");
}

#[test]
fn test_coordinator_monotonicity_enforcement() {
    // Test that coordinator enforces monotonic commit epochs

    let (coordinator, _mocks) = create_test_coordinator_with_mocks();

    // Start and commit transaction 1
    let char1 = QueryCharacteristics::Spatial {
        radius: 5.0,
        center: Vec3::new(0.0, 0.0, 0.0),
    };
    let epoch1 = coordinator.begin_tx(&char1).unwrap();
    coordinator
        .commit_tx(epoch1, MvccMode::AnchorDelta)
        .unwrap();

    // Start and commit transaction 2 with higher epoch
    let char2 = QueryCharacteristics::Spatial {
        radius: 5.0,
        center: Vec3::new(10.0, 10.0, 10.0),
    };
    let epoch2 = coordinator.begin_tx(&char2).unwrap();
    assert!(epoch2.0 > epoch1.0, "Epoch should increase monotonically");

    coordinator
        .commit_tx(epoch2, MvccMode::AnchorDelta)
        .unwrap();

    println!(
        "Monotonicity enforced: epoch1={}, epoch2={}",
        epoch1.0, epoch2.0
    );
}

#[test]
fn test_coordinator_active_transaction_tracking() {
    // Test that coordinator tracks active transaction count

    let (coordinator, _mocks) = create_test_coordinator_with_mocks();

    // Initially no active transactions
    assert_eq!(coordinator.active_transaction_count(), 0);

    // Start transaction 1
    let char1 = QueryCharacteristics::Spatial {
        radius: 5.0,
        center: Vec3::new(0.0, 0.0, 0.0),
    };
    let epoch1 = coordinator.begin_tx(&char1).unwrap();
    assert_eq!(coordinator.active_transaction_count(), 1);

    // Start transaction 2
    let char2 = QueryCharacteristics::Temporal {
        timeframe: 2000000,
        start_epoch: Epoch::new(1),
    };
    let epoch2 = coordinator.begin_tx(&char2).unwrap();
    assert_eq!(coordinator.active_transaction_count(), 2);

    // Commit transaction 1
    coordinator
        .commit_tx(epoch1, MvccMode::AnchorDelta)
        .unwrap();
    assert_eq!(coordinator.active_transaction_count(), 1);

    // Commit transaction 2
    coordinator
        .commit_tx(epoch2, MvccMode::LogTemporal)
        .unwrap();
    assert_eq!(coordinator.active_transaction_count(), 0);

    println!("Transaction tracking: 0 -> 1 -> 2 -> 1 -> 0");
}

#[test]
fn test_coordinator_statistics_tracking() {
    // Test that coordinator tracks statistics correctly

    let (coordinator, _mocks) = create_test_coordinator_with_mocks();

    // Perform several transactions
    for i in 0..5 {
        let char = QueryCharacteristics::Spatial {
            radius: 5.0,
            center: Vec3::new(i as f32 * 10.0, 0.0, 0.0),
        };
        let epoch = coordinator.begin_tx(&char).unwrap();
        coordinator.commit_tx(epoch, MvccMode::AnchorDelta).unwrap();
    }

    // Perform GC
    coordinator.gc_epoch(Epoch::new(10)).unwrap();

    let stats = coordinator.stats();
    assert_eq!(
        stats
            .transactions_coordinated
            .load(std::sync::atomic::Ordering::Relaxed),
        5,
        "Should track 5 transactions"
    );
    assert_eq!(
        stats
            .gc_operations
            .load(std::sync::atomic::Ordering::Relaxed),
        1,
        "Should track 1 GC operation"
    );

    println!(
        "Stats: {} transactions, {} GC operations",
        stats
            .transactions_coordinated
            .load(std::sync::atomic::Ordering::Relaxed),
        stats
            .gc_operations
            .load(std::sync::atomic::Ordering::Relaxed)
    );
}
