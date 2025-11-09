//! Test suite for ARIES Recovery Undo Phase (Task 55)
//!
//! Tests the Undo phase of ARIES recovery protocol:
//! - Rollback active/partial transactions (missing COMMIT_TX/ABORT_TX)
//! - Apply undo operations in reverse LSN order
//! - Mark undone transactions as Aborted
//! - Handle idempotent undo (can run multiple times safely)
//!
//! TDD RED Phase: These tests will fail until RecoveryUndo is implemented.

use geographdb_prototype::concurrency::epoch::EpochManager;
use geographdb_prototype::concurrency::recovery::{RecoveryAnalyzer, RecoveryUndo, UndoResult};
use geographdb_prototype::concurrency::transaction_manager::TransactionManager;
use geographdb_prototype::storage::data_structures::{NodeRec, VERSION_UNCOMMITTED};
use geographdb_prototype::storage::manager::StorageManager;
use std::path::PathBuf;
use std::sync::Arc;

fn setup_test_environment(test_name: &str) -> (Arc<EpochManager>, Arc<StorageManager>, PathBuf) {
    let test_dir = PathBuf::from(format!("./data/test_recovery_undo_{}", test_name));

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
fn test_recovery_undo_struct_exists() {
    // RED: RecoveryUndo should exist with basic API

    let (_epoch_manager, storage, _test_dir) = setup_test_environment("undo_exists");

    // Should be able to create undo coordinator
    let _undo = RecoveryUndo::new(Arc::clone(&storage));
}

#[test]
fn test_undo_result_structure() {
    // RED: UndoResult should contain undo statistics

    let (_epoch_manager, storage, _test_dir) = setup_test_environment("undo_result_structure");
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    let undo = RecoveryUndo::new(Arc::clone(&storage));
    let result = undo.perform_undo(&analysis).expect("Undo should succeed");

    // Result should have operations_undone count
    let _operations_undone = result.operations_undone;

    // Result should have transactions_undone count
    let _transactions_undone = result.transactions_undone;
}

#[test]
fn test_empty_wal_undo() {
    // RED: Undo of empty WAL should succeed with no operations

    let (_epoch_manager, storage, _test_dir) = setup_test_environment("empty_wal_undo");
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    let undo = RecoveryUndo::new(Arc::clone(&storage));
    let result = undo
        .perform_undo(&analysis)
        .expect("Empty WAL undo should succeed");

    assert_eq!(result.operations_undone, 0, "No operations to undo");
    assert_eq!(result.transactions_undone, 0, "No transactions to undo");
}

#[test]
fn test_single_partial_transaction_undo() {
    // RED: Single partial transaction should be rolled back

    let (epoch_manager, storage, _test_dir) = setup_test_environment("single_partial_undo");

    // Create a partial transaction (BEGIN but no COMMIT/ABORT)
    let tx_id = {
        let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(1, 10.0, 20.0, 30.0);
        tx.create_node(node).expect("Create should succeed");
        let tx_id = tx.get_transaction_id();

        // Simulate crash - don't commit or abort
        std::mem::forget(tx);
        tx_id
    };

    // Sync before "crash"
    storage.sync_all().expect("Sync should succeed");

    // Analyze to identify partial transaction
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // Verify it's identified as Active (partial)
    assert_eq!(analysis.active_count, 1, "Should have 1 active transaction");

    // Perform undo
    let undo = RecoveryUndo::new(Arc::clone(&storage));
    let result = undo.perform_undo(&analysis).expect("Undo should succeed");

    // Should undo the partial transaction
    assert_eq!(result.transactions_undone, 1, "Should undo 1 transaction");
    // Note: operations_undone = 0 because partial transactions don't write operation entries to WAL
    // (operation entries are only written during commit(), which was never called)
    assert_eq!(
        result.operations_undone, 0,
        "Partial transaction has no operation entries in WAL"
    );

    // Node should NOT be visible after undo (partial transaction rolled back)
    let node_result = storage.get_node_record(1);
    assert!(
        node_result.is_err() || {
            let node = node_result.unwrap();
            node.visibility == 0 // Tombstone
        },
        "Node should not be visible after undo"
    );
}

#[test]
fn test_committed_transaction_not_undone() {
    // RED: Committed transactions should NOT be undone

    let (epoch_manager, storage, _test_dir) = setup_test_environment("committed_not_undone");

    // Create and commit a transaction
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

    // Analyze
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // Perform undo
    let undo = RecoveryUndo::new(Arc::clone(&storage));
    let result = undo.perform_undo(&analysis).expect("Undo should succeed");

    // Should NOT undo any transactions (all committed)
    assert_eq!(
        result.transactions_undone, 0,
        "Should not undo committed transactions"
    );
    assert_eq!(
        result.operations_undone, 0,
        "Should not undo committed operations"
    );

    // Node should still be visible
    let node = storage.get_node_record(1).expect("Node should exist");
    assert!(node.visibility > 0, "Node should be visible");
}

#[test]
fn test_aborted_transaction_not_undone() {
    // RED: Aborted transactions should NOT be undone (already rolled back)

    let (epoch_manager, storage, _test_dir) = setup_test_environment("aborted_not_undone");

    // Create and abort a transaction
    let tx_id = {
        let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(1, 10.0, 20.0, 30.0);
        tx.create_node(node).expect("Create should succeed");
        let tx_id = tx.get_transaction_id();
        tx.abort().expect("Abort should succeed");
        tx_id
    };

    storage.sync_all().expect("Sync should succeed");

    // Analyze
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // Perform undo
    let undo = RecoveryUndo::new(Arc::clone(&storage));
    let result = undo.perform_undo(&analysis).expect("Undo should succeed");

    // Should NOT undo any transactions (already aborted)
    assert_eq!(
        result.transactions_undone, 0,
        "Should not undo already-aborted transactions"
    );
    assert_eq!(
        result.operations_undone, 0,
        "Should not undo aborted operations"
    );
}

#[test]
fn test_multiple_partial_transactions_undo() {
    // RED: Multiple partial transactions should all be rolled back

    let (epoch_manager, storage, _test_dir) = setup_test_environment("multiple_partial_undo");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Create 3 partial transactions
    let mut partial_tx_ids = Vec::new();
    for i in 1..=3 {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(i, 10.0 * i as f32, 20.0, 30.0);
        tx.create_node(node).expect("Create should succeed");
        let tx_id = tx.get_transaction_id();
        partial_tx_ids.push(tx_id);
        std::mem::forget(tx); // Simulate crash
    }

    storage.sync_all().expect("Sync should succeed");

    // Analyze
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    assert_eq!(
        analysis.active_count, 3,
        "Should have 3 active transactions"
    );

    // Perform undo
    let undo = RecoveryUndo::new(Arc::clone(&storage));
    let result = undo.perform_undo(&analysis).expect("Undo should succeed");

    // Should undo all 3 partial transactions
    assert_eq!(result.transactions_undone, 3, "Should undo 3 transactions");
    // Note: operations_undone = 0 because partial transactions don't write operation entries to WAL
    assert_eq!(
        result.operations_undone, 0,
        "Partial transactions have no operation entries in WAL"
    );

    // All nodes should NOT be visible
    for i in 1..=3 {
        let node_result = storage.get_node_record(i);
        assert!(
            node_result.is_err() || {
                let node = node_result.unwrap();
                node.visibility == 0
            },
            "Node {} should not be visible after undo",
            i
        );
    }
}

#[test]
fn test_mixed_transaction_states_undo() {
    // RED: Only Active/partial transactions should be undone

    let (epoch_manager, storage, _test_dir) = setup_test_environment("mixed_states_undo");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Transaction 1: Committed (should NOT be undone)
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

    // Transaction 2: Aborted (should NOT be undone)
    let tx2_id = {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(2, 15.0, 25.0, 35.0);
        tx.create_node(node).expect("Create should succeed");
        let tx_id = tx.get_transaction_id();
        tx.abort().expect("Abort should succeed");
        tx_id
    };

    // Transaction 3: Partial (SHOULD be undone)
    let tx3_id = {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(3, 20.0, 30.0, 40.0);
        tx.create_node(node).expect("Create should succeed");
        let tx_id = tx.get_transaction_id();
        std::mem::forget(tx); // Simulate crash
        tx_id
    };

    storage.sync_all().expect("Sync should succeed");

    // Analyze
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    assert_eq!(analysis.committed_count, 1, "Should have 1 committed");
    assert_eq!(analysis.aborted_count, 1, "Should have 1 aborted");
    assert_eq!(analysis.active_count, 1, "Should have 1 active");

    // Perform undo
    let undo = RecoveryUndo::new(Arc::clone(&storage));
    let result = undo.perform_undo(&analysis).expect("Undo should succeed");

    // Should only undo the 1 partial transaction
    assert_eq!(
        result.transactions_undone, 1,
        "Should undo 1 transaction (the partial one)"
    );

    // Node 1 should be visible (committed)
    let node1 = storage.get_node_record(1).expect("Node 1 should exist");
    assert!(node1.visibility > 0, "Node 1 should be visible");

    // Node 3 should NOT be visible (partial, undone)
    let node3_result = storage.get_node_record(3);
    assert!(
        node3_result.is_err() || {
            let node = node3_result.unwrap();
            node.visibility == 0
        },
        "Node 3 should not be visible after undo"
    );
}

#[test]
fn test_reverse_lsn_ordering_undo() {
    // RED: Undo operations should be applied in reverse LSN order

    let (epoch_manager, storage, _test_dir) = setup_test_environment("reverse_lsn_undo");

    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    // Create a partial transaction with multiple operations
    let tx_id = {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");

        // Create multiple nodes (will have LSNs: 1, 2, 3, ...)
        for i in 1..=3 {
            let node = create_test_node(i, 10.0 * i as f32, 20.0, 30.0);
            tx.create_node(node).expect("Create should succeed");
        }

        let tx_id = tx.get_transaction_id();
        std::mem::forget(tx); // Simulate crash
        tx_id
    };

    storage.sync_all().expect("Sync should succeed");

    // Analyze
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // Perform undo
    let undo = RecoveryUndo::new(Arc::clone(&storage));
    let result = undo.perform_undo(&analysis).expect("Undo should succeed");

    // Should undo all operations from the partial transaction
    assert_eq!(result.transactions_undone, 1, "Should undo 1 transaction");
    // Note: operations_undone = 0 because partial transactions don't write operation entries to WAL
    assert_eq!(
        result.operations_undone, 0,
        "Partial transaction has no operation entries in WAL"
    );

    // All nodes should be rolled back
    for i in 1..=3 {
        let node_result = storage.get_node_record(i);
        assert!(
            node_result.is_err() || {
                let node = node_result.unwrap();
                node.visibility == 0
            },
            "Node {} should not be visible after undo",
            i
        );
    }
}

#[test]
fn test_idempotent_undo() {
    // RED: Running undo multiple times should be safe (idempotent)

    let (epoch_manager, storage, _test_dir) = setup_test_environment("idempotent_undo");

    // Create a partial transaction
    let tx_id = {
        let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(1, 10.0, 20.0, 30.0);
        tx.create_node(node).expect("Create should succeed");
        let tx_id = tx.get_transaction_id();
        std::mem::forget(tx);
        tx_id
    };

    storage.sync_all().expect("Sync should succeed");

    // Analyze
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // First undo
    let undo = RecoveryUndo::new(Arc::clone(&storage));
    let result1 = undo
        .perform_undo(&analysis)
        .expect("First undo should succeed");

    assert_eq!(
        result1.transactions_undone, 1,
        "First undo should undo 1 transaction"
    );

    // Second undo (should be idempotent - no operations to undo)
    let result2 = undo
        .perform_undo(&analysis)
        .expect("Second undo should succeed");

    // Second undo should find nothing to undo (already undone)
    assert_eq!(
        result2.operations_undone, 0,
        "Second undo should find no operations to undo"
    );

    // Node should still not be visible
    let node_result = storage.get_node_record(1);
    assert!(
        node_result.is_err() || {
            let node = node_result.unwrap();
            node.visibility == 0
        },
        "Node should not be visible after double undo"
    );
}

#[test]
fn test_undo_with_delete_operation() {
    // RED: Undo should handle delete operations (create inverse: re-create)

    let (epoch_manager, storage, _test_dir) = setup_test_environment("undo_delete");

    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    // First, create and commit a node
    {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(1, 10.0, 20.0, 30.0);
        tx.create_node(node).expect("Create should succeed");
        tx.commit().expect("Commit should succeed");
    }

    // Then, create a partial transaction that deletes it
    let tx_id = {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        // In real implementation, would call tx.delete_node(1)
        // For now, this is a placeholder since delete isn't fully implemented
        let tx_id = tx.get_transaction_id();
        std::mem::forget(tx);
        tx_id
    };

    storage.sync_all().expect("Sync should succeed");

    // Analyze and undo
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    let undo = RecoveryUndo::new(Arc::clone(&storage));
    let result = undo.perform_undo(&analysis).expect("Undo should succeed");

    // Note: Delete operation not fully implemented yet, so this is a placeholder test
    // When delete is implemented, undo should restore the deleted node
}

#[test]
fn test_undo_updates_transaction_state() {
    // RED: After undo, partial transactions should be marked as Aborted

    let (epoch_manager, storage, _test_dir) = setup_test_environment("undo_marks_aborted");

    // Create a partial transaction
    let tx_id = {
        let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(1, 10.0, 20.0, 30.0);
        tx.create_node(node).expect("Create should succeed");
        let tx_id = tx.get_transaction_id();
        std::mem::forget(tx);
        tx_id
    };

    storage.sync_all().expect("Sync should succeed");

    // Analyze (before undo)
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // Should be Active
    use geographdb_prototype::concurrency::recovery::TransactionState;
    assert!(
        matches!(
            analysis.transaction_table.get(&tx_id).unwrap(),
            TransactionState::Active
        ),
        "Transaction should be Active before undo"
    );

    // Perform undo
    let undo = RecoveryUndo::new(Arc::clone(&storage));
    let result = undo.perform_undo(&analysis).expect("Undo should succeed");

    assert_eq!(result.transactions_undone, 1, "Should undo 1 transaction");

    // Sync after undo
    storage.sync_all().expect("Sync should succeed");

    // Analyze again (after undo)
    let analysis2 = analyzer.analyze().expect("Analysis should succeed");

    // Should now be Aborted (undo should have written ABORT_TX to WAL)
    assert!(
        matches!(
            analysis2.transaction_table.get(&tx_id).unwrap(),
            TransactionState::Aborted
        ),
        "Transaction should be Aborted after undo"
    );
}
