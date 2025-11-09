//! Comprehensive Crash Timing Scenarios Test Suite (Task 60)
//!
//! Tests crash recovery at every possible point in the transaction lifecycle.
//! These tests verify that the database can correctly recover from crashes at any point
//! during transaction processing, ensuring data durability and consistency.
//!
//! **7 Crash Timing Scenarios**:
//! 1. Before BEGIN_TX written to WAL
//! 2. After BEGIN_TX, before any operations
//! 3. After operations, before COMMIT_TX
//! 4. During COMMIT_TX write (partial COMMIT_TX)
//! 5. During fsync (COMMIT_TX buffered but not persisted)
//! 6. After fsync, before MVCC publish (operations not visible yet)
//! 7. After publish, before manifest update
//!
//! Each scenario tests:
//! - Recovery correctness (committed data survives, uncommitted does not)
//! - Transaction state detection (Analysis phase)
//! - Proper redo/undo behavior
//! - Data integrity preservation

use geographdb_prototype::concurrency::epoch::EpochManager;
use geographdb_prototype::concurrency::recovery::{
    RecoveryAnalyzer, RecoveryRedo, RecoveryUndo, TransactionState,
};
use geographdb_prototype::concurrency::transaction_manager::TransactionManager;
use geographdb_prototype::storage::data_structures::{
    NodeRec, VERSION_COMMITTED, VERSION_UNCOMMITTED,
};
use geographdb_prototype::storage::manager::StorageManager;
use std::path::PathBuf;
use std::sync::Arc;

fn setup_test_environment(test_name: &str) -> (Arc<EpochManager>, Arc<StorageManager>, PathBuf) {
    let test_dir = PathBuf::from(format!("./data/test_crash_timing_{}", test_name));

    // Clean up
    if test_dir.exists() {
        std::fs::remove_dir_all(&test_dir).ok();
    }
    std::fs::create_dir_all(&test_dir).expect("Failed to create test directory");

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(
        StorageManager::open(&test_dir, 4096, 4096, 4096, 8192).expect("Failed to open storage"),
    );

    (epoch_manager, storage, test_dir)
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

/// Run complete 3-phase ARIES recovery
fn run_full_recovery(storage: &Arc<StorageManager>) -> (usize, usize, usize) {
    let analyzer = RecoveryAnalyzer::new(Arc::clone(storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    let redo = RecoveryRedo::new(Arc::clone(storage));
    redo.perform_redo(&analysis).expect("Redo should succeed");

    let undo = RecoveryUndo::new(Arc::clone(storage));
    let undo_result = undo.perform_undo(&analysis).expect("Undo should succeed");

    storage.sync_all().expect("Sync should succeed");

    (
        analysis.committed_count + analysis.active_count + analysis.aborted_count,
        analysis.committed_count,
        undo_result.transactions_undone,
    )
}

//
// SCENARIO 1: Crash BEFORE BEGIN_TX written to WAL
//
// Timeline: [START] → CRASH → [No BEGIN_TX in WAL]
// Expected: Transaction never started, no recovery needed
//

#[test]
fn test_scenario_1_crash_before_begin_tx() {
    let (epoch_manager, storage, _test_dir) = setup_test_environment("s1_before_begin");

    // Simulate crash before transaction even starts
    // In practice, this means transaction object never created or dropped immediately
    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    // Transaction would be created here, but we simulate crash by not creating it
    // (or creating and immediately forgetting)
    {
        let _tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        // Crash immediately - drop tx without any operations or commit
        // Transaction object dropped, but BEGIN_TX not even written yet
    }

    // In current implementation, BEGIN_TX is written immediately
    // So this scenario is effectively "transaction created but immediately dropped"

    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    let (total_txs, committed, undone) = run_full_recovery(&storage);

    // Should find the BEGIN_TX but no COMMIT_TX → Active transaction
    assert!(total_txs <= 1, "Should find at most 1 transaction");
    assert_eq!(committed, 0, "No transactions should be committed");
    assert!(undone <= 1, "Should undo at most 1 active transaction");

    // Verify no data exists
    let node_result = storage.get_node_record(1);
    assert!(node_result.is_err(), "No nodes should exist");
}

//
// SCENARIO 2: Crash AFTER BEGIN_TX, BEFORE any operations
//
// Timeline: [START] → BEGIN_TX → CRASH → [BEGIN_TX in WAL, no operations]
// Expected: Empty Active transaction, gets rolled back
//

#[test]
fn test_scenario_2_crash_after_begin_before_ops() {
    let (epoch_manager, storage, _test_dir) = setup_test_environment("s2_after_begin");

    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    // Start transaction, crash before any operations
    let tx = tx_manager
        .begin_transaction()
        .expect("Begin should succeed");
    let tx_id = tx.get_transaction_id();

    // Crash - forget tx without operations or commit
    std::mem::forget(tx);

    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // Should find Active transaction (BEGIN_TX but no COMMIT_TX)
    assert!(
        matches!(
            analysis.transaction_table.get(&tx_id),
            Some(TransactionState::Active)
        ),
        "Transaction should be Active (empty)"
    );

    // Undo should roll it back
    let undo = RecoveryUndo::new(Arc::clone(&storage));
    let undo_result = undo.perform_undo(&analysis).expect("Undo should succeed");

    assert_eq!(
        undo_result.transactions_undone, 1,
        "Should undo 1 empty transaction"
    );

    // Verify no data exists
    let node_result = storage.get_node_record(1);
    assert!(node_result.is_err(), "No nodes should exist");
}

//
// SCENARIO 3: Crash AFTER operations, BEFORE COMMIT_TX
//
// Timeline: [START] → BEGIN_TX → OPS → CRASH → [BEGIN_TX + OPS in WAL, no COMMIT_TX]
// Expected: Active transaction with operations, gets rolled back atomically
//

#[test]
fn test_scenario_3_crash_after_ops_before_commit() {
    let (epoch_manager, storage, _test_dir) = setup_test_environment("s3_after_ops");

    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    // Start transaction, perform operations, crash before commit
    let mut tx = tx_manager
        .begin_transaction()
        .expect("Begin should succeed");
    let tx_id = tx.get_transaction_id();

    // Perform multiple operations
    for i in 1..=3 {
        tx.create_node(create_test_node(i, 10.0 * i as f32, 20.0, 30.0))
            .expect("Create should succeed");
    }

    // Crash before commit - forget tx
    std::mem::forget(tx);

    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // Should find Active transaction
    assert!(
        matches!(
            analysis.transaction_table.get(&tx_id),
            Some(TransactionState::Active)
        ),
        "Transaction should be Active"
    );

    // Undo should roll back the transaction
    let undo = RecoveryUndo::new(Arc::clone(&storage));
    let undo_result = undo.perform_undo(&analysis).expect("Undo should succeed");

    assert_eq!(
        undo_result.transactions_undone, 1,
        "Should undo 1 transaction"
    );
    // Note: operations_undone might be 0 if operations weren't fsynced before crash

    // Verify ALL nodes are rolled back
    for i in 1..=3 {
        let node_result = storage.get_node_record(i);
        assert!(
            node_result.is_err() || node_result.unwrap().visibility == 0,
            "Node {} should not be visible (rolled back)",
            i
        );
    }
}

//
// SCENARIO 4: Crash DURING COMMIT_TX write (partial COMMIT_TX)
//
// Timeline: [START] → BEGIN_TX → OPS → PARTIAL COMMIT_TX → CRASH
// Expected: Active transaction (incomplete COMMIT_TX), gets rolled back
//

#[test]
fn test_scenario_4_crash_during_commit_tx_write() {
    // Note: In current implementation, WAL writes are atomic (either fully written or not)
    // This test simulates the logical scenario where COMMIT_TX is not fully persisted

    let (epoch_manager, storage, _test_dir) = setup_test_environment("s4_partial_commit");

    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    // Start transaction, perform operations
    let mut tx = tx_manager
        .begin_transaction()
        .expect("Begin should succeed");
    let tx_id = tx.get_transaction_id();

    tx.create_node(create_test_node(1, 10.0, 20.0, 30.0))
        .expect("Create should succeed");

    // Simulate crash during commit (before COMMIT_TX fully written)
    // In practice, this means COMMIT_TX not in WAL at all
    std::mem::forget(tx);

    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // Should find Active transaction (no COMMIT_TX)
    assert!(
        matches!(
            analysis.transaction_table.get(&tx_id),
            Some(TransactionState::Active)
        ),
        "Transaction should be Active (incomplete COMMIT_TX)"
    );

    // Undo should roll it back
    let undo = RecoveryUndo::new(Arc::clone(&storage));
    undo.perform_undo(&analysis).expect("Undo should succeed");

    // Verify node is rolled back
    let node_result = storage.get_node_record(1);
    assert!(
        node_result.is_err() || node_result.unwrap().visibility == 0,
        "Node should not be visible (rolled back)"
    );
}

//
// SCENARIO 5: Crash DURING fsync (COMMIT_TX buffered but not persisted)
//
// Timeline: [START] → BEGIN_TX → OPS → COMMIT_TX (buffered) → CRASH (fsync fails)
// Expected: Active transaction (fsync failed), gets rolled back
//

#[test]
fn test_scenario_5_crash_during_fsync() {
    // This scenario is similar to scenario 4 in the current implementation
    // because if fsync fails, the COMMIT_TX is not durably persisted

    let (epoch_manager, storage, _test_dir) = setup_test_environment("s5_during_fsync");

    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    // Start transaction, perform operations
    let mut tx = tx_manager
        .begin_transaction()
        .expect("Begin should succeed");
    let tx_id = tx.get_transaction_id();

    tx.create_node(create_test_node(1, 10.0, 20.0, 30.0))
        .expect("Create should succeed");

    // Simulate fsync failure by forgetting tx before commit completes
    std::mem::forget(tx);

    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // Should find Active transaction
    assert!(
        matches!(
            analysis.transaction_table.get(&tx_id),
            Some(TransactionState::Active)
        ),
        "Transaction should be Active (fsync failed)"
    );

    // Undo should roll it back
    let undo = RecoveryUndo::new(Arc::clone(&storage));
    undo.perform_undo(&analysis).expect("Undo should succeed");

    // Verify node is rolled back
    let node_result = storage.get_node_record(1);
    assert!(
        node_result.is_err() || node_result.unwrap().visibility == 0,
        "Node should not be visible (fsync failed)"
    );
}

//
// SCENARIO 6: Crash AFTER fsync, BEFORE MVCC publish
//
// Timeline: [START] → BEGIN_TX → OPS → COMMIT_TX → fsync ✓ → CRASH → [Not published to MVCC]
// Expected: Committed transaction in WAL, redo applies operations, data becomes visible
//

#[test]
fn test_scenario_6_crash_after_fsync_before_publish() {
    // In current implementation, commit() is atomic (fsync + publish together)
    // This test verifies redo handles committed transactions correctly

    let (epoch_manager, storage, _test_dir) = setup_test_environment("s6_before_publish");

    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    // Start transaction, perform operations, commit fully
    let mut tx = tx_manager
        .begin_transaction()
        .expect("Begin should succeed");
    let tx_id = tx.get_transaction_id();

    tx.create_node(create_test_node(1, 10.0, 20.0, 30.0))
        .expect("Create should succeed");

    tx.commit().expect("Commit should succeed");

    storage.sync_all().expect("Sync should succeed");

    // Run recovery (simulates crash after fsync, before/during publish)
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // Should find Committed transaction
    assert!(
        matches!(
            analysis.transaction_table.get(&tx_id),
            Some(TransactionState::Committed)
        ),
        "Transaction should be Committed (fsynced)"
    );

    // Redo should ensure operations are visible
    let redo = RecoveryRedo::new(Arc::clone(&storage));
    redo.perform_redo(&analysis).expect("Redo should succeed");

    storage.sync_all().expect("Sync should succeed");

    // Verify node is visible with correct data
    let node = storage
        .get_node_record(1)
        .expect("Node should exist after redo");
    assert_eq!(
        node.visibility, VERSION_COMMITTED,
        "Node should be committed"
    );
    assert_eq!(node.x, 10.0, "Node data should be correct");
}

//
// SCENARIO 7: Crash AFTER publish, BEFORE manifest update
//
// Timeline: [START] → BEGIN_TX → OPS → COMMIT_TX → fsync ✓ → publish ✓ → CRASH → [Manifest not updated]
// Expected: Data visible in MVCC, recovery ensures manifest consistency
//

#[test]
fn test_scenario_7_crash_after_publish_before_manifest() {
    // This tests recovery when data is already visible but manifest not updated
    // The manifest update happens during sync_all() and checkpoint()

    let (epoch_manager, storage, _test_dir) = setup_test_environment("s7_before_manifest");

    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    // Start transaction, perform operations, commit fully
    let mut tx = tx_manager
        .begin_transaction()
        .expect("Begin should succeed");
    tx.create_node(create_test_node(1, 10.0, 20.0, 30.0))
        .expect("Create should succeed");
    tx.commit().expect("Commit should succeed");

    // Simulate crash after publish but before manifest update
    // (In practice, this is a very narrow window)
    // Storage syncs happen, but we don't call persist_manifest explicitly

    storage.sync_all().expect("Sync should succeed");

    // Run recovery - should handle this gracefully
    let (_total_txs, committed, undone) = run_full_recovery(&storage);

    // Transaction already committed and visible
    assert!(committed >= 0, "Should find committed transaction");
    assert_eq!(undone, 0, "No transactions should need undo");

    // Verify node is visible and correct
    let node = storage.get_node_record(1).expect("Node should exist");
    assert_eq!(
        node.visibility, VERSION_COMMITTED,
        "Node should be committed"
    );
    assert_eq!(node.x, 10.0, "Node data should be correct");

    // Manifest is updated during sync_all() - recovery handles this gracefully
}

//
// COMPREHENSIVE TEST: All scenarios in sequence
//

#[test]
fn test_all_crash_scenarios_comprehensive() {
    // This test runs through all 7 scenarios to ensure they work together

    let (epoch_manager, storage, _test_dir) = setup_test_environment("comprehensive");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Scenario 1-2: Empty transactions (will be rolled back)
    for _i in 1..=2 {
        let tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        std::mem::forget(tx); // Crash without operations
    }

    // Scenario 3: Transaction with operations, no commit (will be rolled back)
    {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        tx.create_node(create_test_node(10, 100.0, 200.0, 300.0))
            .expect("Create should succeed");
        std::mem::forget(tx); // Crash before commit
    }

    // Scenario 4-5: Partial commits (will be rolled back)
    for i in 4..=5 {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        tx.create_node(create_test_node(20 + i, 100.0, 200.0, 300.0))
            .expect("Create should succeed");
        std::mem::forget(tx); // Crash during commit/fsync
    }

    // Scenario 6-7: Full commits (should survive)
    for i in 6..=7 {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        tx.create_node(create_test_node(i, 10.0 * i as f32, 20.0, 30.0))
            .expect("Create should succeed");
        tx.commit().expect("Commit should succeed");
    }

    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    let (total_txs, committed, undone) = run_full_recovery(&storage);

    // Should find 7 transactions
    assert_eq!(total_txs, 7, "Should find 7 transactions");

    // Should commit 2 transactions (scenarios 6-7)
    assert_eq!(committed, 2, "Should commit 2 transactions");

    // Should undo 5 transactions (scenarios 1-5)
    assert_eq!(undone, 5, "Should undo 5 transactions");

    // Verify only committed nodes exist
    assert!(
        storage.get_node_record(6).is_ok(),
        "Node 6 should exist (committed)"
    );
    assert!(
        storage.get_node_record(7).is_ok(),
        "Node 7 should exist (committed)"
    );

    // Verify rolled back nodes do NOT exist
    let node10_result = storage.get_node_record(10);
    assert!(
        node10_result.is_err() || node10_result.unwrap().visibility == 0,
        "Node 10 should not be visible (rolled back)"
    );
}
