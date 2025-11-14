//! Test suite for ARIES Recovery Edge Case - Crash After Fsync Before Publish (Task 57)
//!
//! Tests recovery behavior when crash occurs after fsync succeeds but before operations
//! are applied to storage:
//! - COMMIT_TX exists in WAL (fsync completed)
//! - Operations exist in WAL (fsynced)
//! - Redo phase should handle committed transactions correctly
//! - Redo must be idempotent (safe to replay operations that may already be applied)
//!
//! Note: In the current implementation, commit() is atomic (all 3 phases complete together),
//! so the "crash between fsync and apply" scenario doesn't occur naturally. However, these
//! tests validate that redo correctly handles both cases: operations already applied
//! (idempotency) and operations needing replay.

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
    let test_dir = PathBuf::from(format!("./data/test_post_fsync_{}", test_name));

    // Clean up
    if test_dir.exists() {
        std::fs::remove_dir_all(&test_dir).ok();
    }
    std::fs::create_dir_all(&test_dir).expect("Failed to create test directory");

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(
        StorageManager::open(&test_dir, 4096, 4096, 4096, 4096).expect("Failed to open storage"),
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

#[test]
fn test_redo_completes_committed_transaction() {
    // Scenario: Transaction commits successfully (COMMIT_TX in WAL, operations fsynced)
    // In current implementation, operations are also applied, so redo is idempotent
    // This test verifies redo works correctly in both cases

    let (epoch_manager, storage, _test_dir) = setup_test_environment("redo_complete");

    let tx_id = {
        let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(1, 10.0, 20.0, 30.0);
        tx.create_node(node).expect("Create should succeed");
        let tx_id = tx.get_transaction_id();
        tx.commit().expect("Commit should succeed");
        tx_id
    };

    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // Transaction should be Committed (COMMIT_TX exists)
    assert!(
        matches!(
            analysis.transaction_table.get(&tx_id).unwrap(),
            TransactionState::Committed
        ),
        "Transaction should be Committed"
    );

    // Redo should handle this transaction
    let redo = RecoveryRedo::new(Arc::clone(&storage));
    let redo_result = redo.perform_redo(&analysis).expect("Redo should succeed");

    // Note: In current implementation, operations already applied during commit
    // So redo skips them (idempotent). But redo logic CAN handle unapplied operations.
    // operations_skipped will be > 0 if already applied, operations_replayed > 0 if not
    assert!(
        redo_result.operations_skipped > 0 || redo_result.operations_replayed > 0,
        "Redo should process operations (either skip if applied, or replay if not)"
    );

    // Node should be visible with VERSION_COMMITTED
    let node = storage
        .get_node_record(1)
        .expect("Node should exist after redo");
    assert_eq!(
        node.visibility, VERSION_COMMITTED,
        "Node should have VERSION_COMMITTED"
    );
    assert_eq!(node.x, 10.0, "Node data should be correct");
}

#[test]
fn test_redo_is_idempotent() {
    // Running redo multiple times should be safe (idempotent)

    let (epoch_manager, storage, _test_dir) = setup_test_environment("redo_idempotent");

    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));
    let mut tx = tx_manager
        .begin_transaction()
        .expect("Begin should succeed");
    let node = create_test_node(1, 10.0, 20.0, 30.0);
    tx.create_node(node).expect("Create should succeed");
    tx.commit().expect("Commit should succeed");

    storage.sync_all().expect("Sync should succeed");

    // Run recovery twice
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    let redo = RecoveryRedo::new(Arc::clone(&storage));
    let _result1 = redo
        .perform_redo(&analysis)
        .expect("First redo should succeed");
    let result2 = redo
        .perform_redo(&analysis)
        .expect("Second redo should succeed");

    // Second redo should skip all operations (already applied by first redo)
    assert_eq!(
        result2.operations_replayed, 0,
        "Second redo should replay 0 operations"
    );
    assert!(
        result2.operations_skipped > 0,
        "Second redo should skip already-applied operations"
    );

    // Node should still be correct
    let node = storage.get_node_record(1).expect("Node should exist");
    assert_eq!(
        node.visibility, VERSION_COMMITTED,
        "Node should be committed"
    );
    assert_eq!(node.x, 10.0, "Node data should be unchanged");
}

#[test]
fn test_mixed_committed_and_uncommitted_after_fsync() {
    // Multiple transactions: some fully committed, some failed before fsync
    // Redo should only apply committed ones

    let (epoch_manager, storage, _test_dir) = setup_test_environment("mixed_fsync_state");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Transaction 1: Fully committed (should be redone)
    let tx1_id = {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(1, 10.0, 20.0, 30.0);
        tx.create_node(node).expect("Create should succeed");
        let tx_id = tx.get_transaction_id();
        tx.commit().expect("Commit should succeed");
        tx_id
    };

    // Transaction 2: Failed before fsync (should be undone)
    let tx2_id = {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(2, 15.0, 25.0, 35.0);
        tx.create_node(node).expect("Create should succeed");
        let tx_id = tx.get_transaction_id();
        std::mem::forget(tx); // Simulate crash before commit
        tx_id
    };

    storage.sync_all().expect("Sync should succeed");

    // Run full recovery (Analysis → Redo → Undo)
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // Verify states
    assert!(
        matches!(
            analysis.transaction_table.get(&tx1_id).unwrap(),
            TransactionState::Committed
        ),
        "Tx1 should be Committed"
    );

    assert!(
        matches!(
            analysis.transaction_table.get(&tx2_id).unwrap(),
            TransactionState::Active
        ),
        "Tx2 should be Active"
    );

    // Redo committed transactions
    let redo = RecoveryRedo::new(Arc::clone(&storage));
    let redo_result = redo.perform_redo(&analysis).expect("Redo should succeed");
    assert!(
        redo_result.operations_skipped > 0 || redo_result.transactions_redone > 0,
        "Redo should process committed transaction"
    );

    // Undo uncommitted transactions
    let undo = RecoveryUndo::new(Arc::clone(&storage));
    undo.perform_undo(&analysis).expect("Undo should succeed");

    // Verify final state
    let node1 = storage
        .get_node_record(1)
        .expect("Node 1 should exist (committed)");
    assert_eq!(
        node1.visibility, VERSION_COMMITTED,
        "Node 1 should be committed"
    );

    let node2_result = storage.get_node_record(2);
    assert!(
        node2_result.is_err() || {
            let node = node2_result.unwrap();
            node.visibility == 0
        },
        "Node 2 should not be visible (uncommitted)"
    );
}

#[test]
fn test_redo_with_multiple_operations() {
    // Transaction with multiple operations, all should be redone atomically

    let (epoch_manager, storage, _test_dir) = setup_test_environment("multi_op_redo");

    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));
    let mut tx = tx_manager
        .begin_transaction()
        .expect("Begin should succeed");

    // Create multiple nodes
    for i in 1..=5 {
        let node = create_test_node(i, 10.0 * i as f32, 20.0, 30.0);
        tx.create_node(node).expect("Create should succeed");
    }

    tx.commit().expect("Commit should succeed");
    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    let redo = RecoveryRedo::new(Arc::clone(&storage));
    redo.perform_redo(&analysis).expect("Redo should succeed");

    // All nodes should be visible
    for i in 1..=5 {
        let node = storage
            .get_node_record(i)
            .unwrap_or_else(|_| panic!("Node {} should exist", i));
        assert_eq!(
            node.visibility, VERSION_COMMITTED,
            "Node {} should be committed",
            i
        );
        assert_eq!(node.x, 10.0 * i as f32, "Node {} data should be correct", i);
    }
}

#[test]
fn test_concurrent_transactions_with_mixed_outcomes() {
    // Multiple concurrent transactions with different outcomes
    // Redo should correctly handle each based on its state

    let (epoch_manager, storage, _test_dir) = setup_test_environment("concurrent_mixed");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Start 3 concurrent transactions
    let mut tx1 = tx_manager.begin_transaction().expect("Begin Tx1");
    let _tx1_id = tx1.get_transaction_id();
    tx1.create_node(create_test_node(1, 10.0, 20.0, 30.0))
        .expect("Tx1 create");

    let mut tx2 = tx_manager.begin_transaction().expect("Begin Tx2");
    let _tx2_id = tx2.get_transaction_id();
    tx2.create_node(create_test_node(2, 15.0, 25.0, 35.0))
        .expect("Tx2 create");

    let mut tx3 = tx_manager.begin_transaction().expect("Begin Tx3");
    let _tx3_id = tx3.get_transaction_id();
    tx3.create_node(create_test_node(3, 20.0, 30.0, 40.0))
        .expect("Tx3 create");

    // Different outcomes
    tx1.commit().expect("Tx1 commit"); // Fully committed
    std::mem::forget(tx2); // Failed before commit
    tx3.commit().expect("Tx3 commit"); // Fully committed

    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    let redo = RecoveryRedo::new(Arc::clone(&storage));
    redo.perform_redo(&analysis).expect("Redo should succeed");

    let undo = RecoveryUndo::new(Arc::clone(&storage));
    undo.perform_undo(&analysis).expect("Undo should succeed");

    // Verify outcomes
    assert!(
        storage.get_node_record(1).is_ok(),
        "Node 1 should exist (Tx1 committed)"
    );
    assert!(
        storage.get_node_record(3).is_ok(),
        "Node 3 should exist (Tx3 committed)"
    );

    let node2_result = storage.get_node_record(2);
    assert!(
        node2_result.is_err() || {
            let node = node2_result.unwrap();
            node.visibility == 0
        },
        "Node 2 should not be visible (Tx2 uncommitted)"
    );
}
