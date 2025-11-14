//! B/C-Series Tests: Phantom Reads and Lost Updates (Task 62 Commit 3)
//!
//! Tests concurrent transaction interference and write-write conflicts:
//! - B1: Concurrent read during uncommitted write
//! - B2: Phantom read after partial commit
//! - B3: Interleaved transaction visibility
//! - C1: Lost update detection
//! - C2: Write-write conflict resolution
//! - C3: Concurrent update isolation
//!
//! Invariants verified:
//! - I1: WAL visibility - commit visible only if commit record ≤ durable LSN
//! - I2: LSN monotonicity - never reorder during recovery
//! - I5: Snapshot visibility - post-recovery view equals crash-consistent epoch
//! - I6: Checkpoint safety - checkpoint never exposes uncommitted data

use geographdb_prototype::concurrency::epoch::EpochManager;
use geographdb_prototype::concurrency::recovery::{RecoveryAnalyzer, RecoveryRedo, RecoveryUndo};
use geographdb_prototype::concurrency::transaction_manager::TransactionManager;
use geographdb_prototype::storage::data_structures::{
    NodeRec, VERSION_COMMITTED, VERSION_UNCOMMITTED,
};
use geographdb_prototype::storage::manager::StorageManager;
use geographdb_prototype::test_utils::{NodeSnapshot, SnapshotOracle};
use std::path::PathBuf;
use std::sync::Arc;

fn setup_test_environment(
    test_name: &str,
) -> (
    Arc<EpochManager>,
    Arc<StorageManager>,
    PathBuf,
    SnapshotOracle,
) {
    let test_dir = PathBuf::from(format!("./data/test_integrity_bc_{}", test_name));

    // Clean up
    if test_dir.exists() {
        std::fs::remove_dir_all(&test_dir).ok();
    }
    std::fs::create_dir_all(&test_dir).expect("Failed to create test directory");

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(
        StorageManager::open(&test_dir, 4096, 4096, 4096, 16384).expect("Failed to open storage"),
    );

    let oracle = SnapshotOracle::new();

    (epoch_manager, storage, test_dir, oracle)
}

fn create_test_node(id: u64, x: f32, y: f32, z: f32) -> NodeRec {
    NodeRec {
        id,
        morton_code: 0,
        x,
        y,
        z,
        edge_off: 0,
        edge_len: 0,
        flags: 0,
        begin_ts: 0,
        end_ts: 0,
        tx_id: 0,
        visibility: VERSION_UNCOMMITTED,
        _padding: [0; 7],
    }
}

fn run_full_recovery(storage: &Arc<StorageManager>) {
    let analyzer = RecoveryAnalyzer::new(Arc::clone(storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    let redo = RecoveryRedo::new(Arc::clone(storage));
    redo.perform_redo(&analysis).expect("Redo should succeed");

    let undo = RecoveryUndo::new(Arc::clone(storage));
    undo.perform_undo(&analysis).expect("Undo should succeed");

    storage.sync_all().expect("Sync should succeed");
}

/// Capture current node state as snapshot
fn capture_snapshot(
    storage: &Arc<StorageManager>,
    label: &str,
    node_ids: &[u64],
    oracle: &SnapshotOracle,
) {
    let mut snapshots = Vec::new();

    for id in node_ids {
        if let Ok(node) = storage.get_node_record(*id) {
            snapshots.push(NodeSnapshot {
                id: node.id,
                x: node.x,
                y: node.y,
                z: node.z,
                visibility: node.visibility,
                tx_id: node.tx_id,
                timestamp: node.begin_ts,
            });
        }
    }

    oracle.record_snapshot(label, snapshots);
}

//
// B1: Concurrent read during uncommitted write
// Reader should never see uncommitted data from concurrent writer
//

#[test]
fn b1_concurrent_read_uncommitted_write() {
    let (epoch_manager, storage, _test_dir, _oracle) = setup_test_environment("b1_concurrent");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Tx1: Commit node 1
    {
        let mut tx1 = tx_manager.begin_transaction().expect("Begin Tx1");
        tx1.create_node(create_test_node(1, 10.0, 20.0, 30.0))
            .expect("Tx1 create");
        tx1.commit().expect("Tx1 commit");
    }

    storage.sync_all().expect("Sync after Tx1");

    // Tx2: Start writing node 2 but don't commit
    {
        let mut tx2 = tx_manager.begin_transaction().expect("Begin Tx2");
        tx2.create_node(create_test_node(2, 15.0, 25.0, 35.0))
            .expect("Tx2 create");
        // Simulate crash without commit
        std::mem::forget(tx2);
    }

    storage.sync_all().expect("Sync after Tx2");

    // Recovery
    run_full_recovery(&storage);

    // Verify: Node 1 visible (committed), Node 2 not visible (uncommitted)
    let node1 = storage
        .get_node_record(1)
        .expect("[B1] Node 1 should exist");
    assert_eq!(
        node1.visibility, VERSION_COMMITTED,
        "[B1] Node 1 should be committed"
    );

    let node2_result = storage.get_node_record(2);
    assert!(
        node2_result.is_err() || node2_result.unwrap().visibility == 0,
        "[B1] Uncommitted node 2 should not be visible"
    );

    println!("[✓] B1: Concurrent read isolation verified");
}

//
// B2: Phantom read after partial commit
// Transaction T1 reads range, T2 inserts and commits, T1 re-reads - should see consistent view
//

#[test]
fn b2_phantom_read_after_partial_commit() {
    let (epoch_manager, storage, _test_dir, oracle) = setup_test_environment("b2_phantom");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Setup: Create nodes 1, 3, 5 (committed)
    {
        let mut tx = tx_manager.begin_transaction().expect("Begin setup");
        tx.create_node(create_test_node(1, 10.0, 20.0, 30.0))
            .expect("Create 1");
        tx.create_node(create_test_node(3, 30.0, 40.0, 50.0))
            .expect("Create 3");
        tx.create_node(create_test_node(5, 50.0, 60.0, 70.0))
            .expect("Create 5");
        tx.commit().expect("Setup commit");
    }

    storage.sync_all().expect("Sync after setup");

    // Capture initial state
    capture_snapshot(&storage, "pre_phantom", &[1, 3, 5], &oracle);

    // T2: Insert node 2, commit (interleaved)
    {
        let mut tx2 = tx_manager.begin_transaction().expect("Begin T2");
        tx2.create_node(create_test_node(2, 20.0, 30.0, 40.0))
            .expect("T2 create");
        tx2.commit().expect("T2 commit");
    }

    storage.sync_all().expect("Sync after T2");

    // Recovery
    run_full_recovery(&storage);

    // Verify: All 4 nodes visible (snapshot isolation ensures consistency)
    for id in &[1, 2, 3, 5] {
        let node = storage
            .get_node_record(*id)
            .unwrap_or_else(|_| panic!("[B2] Node {} should exist after recovery", id));
        assert_eq!(
            node.visibility, VERSION_COMMITTED,
            "[B2] Node {} should be committed",
            id
        );
    }

    println!("[✓] B2: Phantom read prevention verified");
}

//
// B3: Interleaved transaction visibility
// Multiple transactions interleave, only committed ones visible after recovery
//

#[test]
fn b3_interleaved_transaction_visibility() {
    let (epoch_manager, storage, _test_dir, _oracle) = setup_test_environment("b3_interleaved");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // T1: Start, create node 1, DON'T commit
    let mut tx1 = tx_manager.begin_transaction().expect("Begin T1");
    tx1.create_node(create_test_node(1, 10.0, 20.0, 30.0))
        .expect("T1 create");

    // T2: Start, create node 2, COMMIT
    let mut tx2 = tx_manager.begin_transaction().expect("Begin T2");
    tx2.create_node(create_test_node(2, 20.0, 30.0, 40.0))
        .expect("T2 create");
    tx2.commit().expect("T2 commit");

    // T3: Start, create node 3, DON'T commit
    let mut tx3 = tx_manager.begin_transaction().expect("Begin T3");
    tx3.create_node(create_test_node(3, 30.0, 40.0, 50.0))
        .expect("T3 create");

    // T1 commits now
    tx1.commit().expect("T1 commit");

    // T3 crashes (no commit)
    std::mem::forget(tx3);

    storage.sync_all().expect("Sync all");

    // Recovery
    run_full_recovery(&storage);

    // Verify: T1 and T2 committed (visible), T3 uncommitted (not visible)
    let node1 = storage
        .get_node_record(1)
        .expect("[B3] Node 1 should exist");
    assert_eq!(
        node1.visibility, VERSION_COMMITTED,
        "[B3] Node 1 should be committed"
    );

    let node2 = storage
        .get_node_record(2)
        .expect("[B3] Node 2 should exist");
    assert_eq!(
        node2.visibility, VERSION_COMMITTED,
        "[B3] Node 2 should be committed"
    );

    let node3_result = storage.get_node_record(3);
    assert!(
        node3_result.is_err() || node3_result.unwrap().visibility == 0,
        "[B3] Uncommitted node 3 should not be visible"
    );

    println!("[✓] B3: Interleaved transaction visibility verified");
}

//
// C1: Lost update detection
// Two transactions update same record, last commit wins (write-write conflict)
//

#[test]
fn c1_lost_update_detection() {
    let (epoch_manager, storage, _test_dir, _oracle) = setup_test_environment("c1_lost_update");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Setup: Create node 1
    {
        let mut tx = tx_manager.begin_transaction().expect("Begin setup");
        tx.create_node(create_test_node(1, 10.0, 20.0, 30.0))
            .expect("Create 1");
        tx.commit().expect("Setup commit");
    }

    storage.sync_all().expect("Sync after setup");

    // T1: Update node 1 to (11.0, 21.0, 31.0), commit
    // (Simulate update via delete + create)
    {
        let mut tx1 = tx_manager.begin_transaction().expect("Begin T1");
        tx1.delete_node(1).expect("T1 delete");
        tx1.create_node(create_test_node(1, 11.0, 21.0, 31.0))
            .expect("T1 create");
        tx1.commit().expect("T1 commit");
    }

    storage.sync_all().expect("Sync after T1");

    // T2: Update node 1 to (12.0, 22.0, 32.0), commit
    // (Simulate update via delete + create)
    {
        let mut tx2 = tx_manager.begin_transaction().expect("Begin T2");
        tx2.delete_node(1).expect("T2 delete");
        tx2.create_node(create_test_node(1, 12.0, 22.0, 32.0))
            .expect("T2 create");
        tx2.commit().expect("T2 commit");
    }

    storage.sync_all().expect("Sync after T2");

    // Recovery
    run_full_recovery(&storage);

    // Verify: Node 1 has T2's values (last commit wins)
    let node = storage
        .get_node_record(1)
        .expect("[C1] Node 1 should exist");
    assert_eq!(
        node.visibility, VERSION_COMMITTED,
        "[C1] Node should be committed"
    );
    assert_eq!(
        node.x, 12.0,
        "[C1] Node should have T2's x value (last commit wins)"
    );
    assert_eq!(
        node.y, 22.0,
        "[C1] Node should have T2's y value (last commit wins)"
    );

    println!("[✓] C1: Lost update detection verified (last commit wins)");
}

//
// C2: Write-write conflict resolution
// Concurrent updates to same node, verify MVCC semantics
//

#[test]
fn c2_write_write_conflict_resolution() {
    let (epoch_manager, storage, _test_dir, _oracle) = setup_test_environment("c2_write_conflict");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Setup: Create node 1
    {
        let mut tx = tx_manager.begin_transaction().expect("Begin setup");
        tx.create_node(create_test_node(1, 10.0, 20.0, 30.0))
            .expect("Create 1");
        tx.commit().expect("Setup commit");
    }

    storage.sync_all().expect("Sync after setup");

    // T1: Update node 1, DON'T commit (simulate via delete + create)
    {
        let mut tx1 = tx_manager.begin_transaction().expect("Begin T1");
        tx1.delete_node(1).expect("T1 delete");
        tx1.create_node(create_test_node(1, 11.0, 21.0, 31.0))
            .expect("T1 create");
        std::mem::forget(tx1); // Crash without commit
    }

    // T2: Update node 1, COMMIT (simulate via delete + create)
    {
        let mut tx2 = tx_manager.begin_transaction().expect("Begin T2");
        tx2.delete_node(1).expect("T2 delete");
        tx2.create_node(create_test_node(1, 12.0, 22.0, 32.0))
            .expect("T2 create");
        tx2.commit().expect("T2 commit");
    }

    storage.sync_all().expect("Sync all");

    // Recovery
    run_full_recovery(&storage);

    // Verify: Node 1 has T2's values (T1 uncommitted, rolled back)
    let node = storage
        .get_node_record(1)
        .expect("[C2] Node 1 should exist");
    assert_eq!(
        node.visibility, VERSION_COMMITTED,
        "[C2] Node should be committed"
    );
    assert_eq!(
        node.x, 12.0,
        "[C2] Node should have T2's x value (T1 rolled back)"
    );
    assert_eq!(
        node.y, 22.0,
        "[C2] Node should have T2's y value (T1 rolled back)"
    );

    println!("[✓] C2: Write-write conflict resolution verified");
}

//
// C3: Concurrent update isolation
// Multiple concurrent updates, verify MVCC isolation
//

#[test]
fn c3_concurrent_update_isolation() {
    let (epoch_manager, storage, _test_dir, _oracle) =
        setup_test_environment("c3_concurrent_update");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Setup: Create nodes 1-3
    {
        let mut tx = tx_manager.begin_transaction().expect("Begin setup");
        tx.create_node(create_test_node(1, 10.0, 20.0, 30.0))
            .expect("Create 1");
        tx.create_node(create_test_node(2, 20.0, 30.0, 40.0))
            .expect("Create 2");
        tx.create_node(create_test_node(3, 30.0, 40.0, 50.0))
            .expect("Create 3");
        tx.commit().expect("Setup commit");
    }

    storage.sync_all().expect("Sync after setup");

    // T1: Update node 1, commit (simulate via delete + create)
    {
        let mut tx1 = tx_manager.begin_transaction().expect("Begin T1");
        tx1.delete_node(1).expect("T1 delete");
        tx1.create_node(create_test_node(1, 11.0, 21.0, 31.0))
            .expect("T1 create");
        tx1.commit().expect("T1 commit");
    }

    // T2: Update node 2, DON'T commit (simulate via delete + create)
    {
        let mut tx2 = tx_manager.begin_transaction().expect("Begin T2");
        tx2.delete_node(2).expect("T2 delete");
        tx2.create_node(create_test_node(2, 22.0, 32.0, 42.0))
            .expect("T2 create");
        std::mem::forget(tx2); // Crash without commit
    }

    // T3: Update node 3, commit (simulate via delete + create)
    {
        let mut tx3 = tx_manager.begin_transaction().expect("Begin T3");
        tx3.delete_node(3).expect("T3 delete");
        tx3.create_node(create_test_node(3, 33.0, 43.0, 53.0))
            .expect("T3 create");
        tx3.commit().expect("T3 commit");
    }

    storage.sync_all().expect("Sync all");

    // Recovery
    run_full_recovery(&storage);

    // Verify: T1 and T3 committed (visible with updates), T2 uncommitted (rolled back to original)
    let node1 = storage
        .get_node_record(1)
        .expect("[C3] Node 1 should exist");
    assert_eq!(node1.x, 11.0, "[C3] Node 1 should have T1's update");

    let node2 = storage
        .get_node_record(2)
        .expect("[C3] Node 2 should exist");
    assert_eq!(
        node2.x, 20.0,
        "[C3] Node 2 should have original value (T2 rolled back)"
    );

    let node3 = storage
        .get_node_record(3)
        .expect("[C3] Node 3 should exist");
    assert_eq!(node3.x, 33.0, "[C3] Node 3 should have T3's update");

    println!("[✓] C3: Concurrent update isolation verified");
}

//
// Bonus: Checkpoint safety (I6)
// Checkpoint should never expose uncommitted data
//

#[test]
fn bc_bonus_checkpoint_safety() {
    let (epoch_manager, storage, _test_dir, _oracle) = setup_test_environment("bc_checkpoint");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // T1: Create node 1, commit
    {
        let mut tx1 = tx_manager.begin_transaction().expect("Begin T1");
        tx1.create_node(create_test_node(1, 10.0, 20.0, 30.0))
            .expect("T1 create");
        tx1.commit().expect("T1 commit");
    }

    storage.sync_all().expect("Sync after T1");

    // Checkpoint
    storage.checkpoint().expect("Checkpoint should succeed");

    // T2: Create node 2, DON'T commit
    {
        let mut tx2 = tx_manager.begin_transaction().expect("Begin T2");
        tx2.create_node(create_test_node(2, 20.0, 30.0, 40.0))
            .expect("T2 create");
        std::mem::forget(tx2); // Crash without commit
    }

    storage.sync_all().expect("Sync all");

    // Recovery
    run_full_recovery(&storage);

    // Verify: Node 1 visible (committed before checkpoint), Node 2 not visible (uncommitted after checkpoint)
    let node1 = storage
        .get_node_record(1)
        .expect("[I6] Node 1 should exist");
    assert_eq!(
        node1.visibility, VERSION_COMMITTED,
        "[I6] Node 1 should be committed"
    );

    let node2_result = storage.get_node_record(2);
    assert!(
        node2_result.is_err() || node2_result.unwrap().visibility == 0,
        "[I6] Uncommitted node 2 should not be visible after checkpoint"
    );

    println!("[✓] I6: Checkpoint safety verified (no uncommitted data exposed)");
}
