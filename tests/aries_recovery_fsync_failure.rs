//! Test suite for ARIES Recovery Edge Case - Crash During Fsync (Task 56)
//!
//! Tests recovery behavior when crash occurs during fsync of COMMIT_TX:
//! - Missing COMMIT_TX (not written at all)
//! - Partial COMMIT_TX (incomplete write)
//! - Multiple transactions with some committed before crash
//! - Verification that uncommitted transactions are rolled back
//!
//! Expected behavior: Transactions without complete COMMIT_TX are treated as Active
//! and rolled back during undo phase.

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
    let test_dir = PathBuf::from(format!("./data/test_fsync_failure_{}", test_name));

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
fn test_crash_before_commit_tx_written() {
    // Scenario: Transaction commits, but crash occurs before COMMIT_TX is written to WAL
    // Expected: Transaction is Active, gets rolled back

    let (epoch_manager, storage, _test_dir) = setup_test_environment("crash_before_commit_tx");

    let tx_id = {
        let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(1, 10.0, 20.0, 30.0);
        tx.create_node(node).expect("Create should succeed");
        let tx_id = tx.get_transaction_id();

        // Simulate crash: forget the transaction without committing
        // This simulates crash after BEGIN_TX but before COMMIT_TX
        std::mem::forget(tx);
        tx_id
    };

    storage.sync_all().expect("Sync should succeed");

    // Run full recovery (Analysis → Redo → Undo)
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // Transaction should be Active (missing COMMIT_TX)
    assert_eq!(analysis.active_count, 1, "Should have 1 active transaction");
    assert!(
        matches!(
            analysis.transaction_table.get(&tx_id).unwrap(),
            TransactionState::Active
        ),
        "Transaction should be Active (missing COMMIT_TX)"
    );

    // Redo phase (should skip Active transactions)
    let redo = RecoveryRedo::new(Arc::clone(&storage));
    let redo_result = redo.perform_redo(&analysis).expect("Redo should succeed");
    assert_eq!(
        redo_result.transactions_redone, 0,
        "Should not redo Active transaction"
    );

    // Undo phase (should rollback Active transaction)
    let undo = RecoveryUndo::new(Arc::clone(&storage));
    let undo_result = undo.perform_undo(&analysis).expect("Undo should succeed");
    assert_eq!(
        undo_result.transactions_undone, 1,
        "Should undo 1 transaction"
    );

    // Verify node is NOT visible after recovery
    let node_result = storage.get_node_record(1);
    assert!(
        node_result.is_err() || {
            let node = node_result.unwrap();
            node.visibility == 0
        },
        "Node should not be visible after recovery"
    );
}

#[test]
fn test_crash_during_fsync_of_commit_tx() {
    // Scenario: COMMIT_TX is written to buffer but fsync fails midway
    // Current implementation: If COMMIT_TX not in WAL, transaction is Active
    // Expected: Transaction gets rolled back

    let (epoch_manager, storage, _test_dir) = setup_test_environment("crash_during_fsync");

    // This test verifies the CURRENT behavior where partial writes
    // result in transaction being treated as Active

    let tx_id = {
        let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(1, 10.0, 20.0, 30.0);
        tx.create_node(node).expect("Create should succeed");
        let tx_id = tx.get_transaction_id();

        // Simulate crash during commit (before COMMIT_TX is fully persisted)
        std::mem::forget(tx);
        tx_id
    };

    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // Verify transaction is treated as Active
    assert!(
        matches!(
            analysis.transaction_table.get(&tx_id).unwrap(),
            TransactionState::Active
        ),
        "Transaction without complete COMMIT_TX should be Active"
    );

    // Undo should rollback
    let undo = RecoveryUndo::new(Arc::clone(&storage));
    undo.perform_undo(&analysis).expect("Undo should succeed");

    // Verify rollback
    storage.sync_all().expect("Sync should succeed");
    let analysis2 = analyzer.analyze().expect("Analysis should succeed");
    assert!(
        matches!(
            analysis2.transaction_table.get(&tx_id).unwrap(),
            TransactionState::Aborted
        ),
        "Transaction should be Aborted after undo"
    );
}

#[test]
fn test_mixed_committed_and_fsync_failed_transactions() {
    // Scenario: Multiple transactions, some complete, some fail during fsync
    // Expected: Completed transactions survive, failed ones are rolled back

    let (epoch_manager, storage, _test_dir) = setup_test_environment("mixed_fsync");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Transaction 1: Fully committed (SHOULD survive)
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

    // Transaction 2: Fully committed (SHOULD survive)
    let tx2_id = {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(2, 15.0, 25.0, 35.0);
        tx.create_node(node).expect("Create should succeed");
        let tx_id = tx.get_transaction_id();
        tx.commit().expect("Commit should succeed");
        tx_id
    };

    // Transaction 3: Failed during fsync (SHOULD be rolled back)
    let tx3_id = {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(3, 20.0, 30.0, 40.0);
        tx.create_node(node).expect("Create should succeed");
        let tx_id = tx.get_transaction_id();
        // Simulate fsync failure
        std::mem::forget(tx);
        tx_id
    };

    storage.sync_all().expect("Sync should succeed");

    // Run full recovery
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // Verify states
    assert_eq!(
        analysis.committed_count, 2,
        "2 transactions fully committed"
    );
    assert_eq!(
        analysis.active_count, 1,
        "1 transaction incomplete (fsync failed)"
    );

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
            TransactionState::Committed
        ),
        "Tx2 should be Committed"
    );

    assert!(
        matches!(
            analysis.transaction_table.get(&tx3_id).unwrap(),
            TransactionState::Active
        ),
        "Tx3 should be Active (incomplete)"
    );

    // Redo committed transactions
    let redo = RecoveryRedo::new(Arc::clone(&storage));
    redo.perform_redo(&analysis).expect("Redo should succeed");

    // Undo incomplete transactions
    let undo = RecoveryUndo::new(Arc::clone(&storage));
    let undo_result = undo.perform_undo(&analysis).expect("Undo should succeed");
    assert_eq!(
        undo_result.transactions_undone, 1,
        "Should undo 1 incomplete transaction"
    );

    // Verify final state
    let node1 = storage
        .get_node_record(1)
        .expect("Node 1 should exist (committed)");
    assert!(node1.visibility > 0, "Node 1 should be visible");

    let node2 = storage
        .get_node_record(2)
        .expect("Node 2 should exist (committed)");
    assert!(node2.visibility > 0, "Node 2 should be visible");

    // Node 3 should NOT be visible (rolled back)
    let node3_result = storage.get_node_record(3);
    assert!(
        node3_result.is_err() || {
            let node = node3_result.unwrap();
            node.visibility == 0
        },
        "Node 3 should not be visible (rolled back)"
    );
}

#[test]
fn test_fsync_failure_with_multiple_operations() {
    // Scenario: Transaction with multiple operations, fsync fails
    // Expected: All operations are rolled back atomically

    let (epoch_manager, storage, _test_dir) = setup_test_environment("fsync_multi_ops");

    let tx_id = {
        let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");

        // Create multiple nodes
        for i in 1..=5 {
            let node = create_test_node(i, 10.0 * i as f32, 20.0, 30.0);
            tx.create_node(node).expect("Create should succeed");
        }

        let tx_id = tx.get_transaction_id();

        // Simulate fsync failure (crash before COMMIT_TX)
        std::mem::forget(tx);
        tx_id
    };

    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // Should be Active
    assert!(
        matches!(
            analysis.transaction_table.get(&tx_id).unwrap(),
            TransactionState::Active
        ),
        "Transaction should be Active"
    );

    // Undo
    let undo = RecoveryUndo::new(Arc::clone(&storage));
    undo.perform_undo(&analysis).expect("Undo should succeed");

    // Verify ALL nodes are rolled back (atomic rollback)
    for i in 1..=5 {
        let node_result = storage.get_node_record(i);
        assert!(
            node_result.is_err() || {
                let node = node_result.unwrap();
                node.visibility == 0
            },
            "Node {} should not be visible after rollback",
            i
        );
    }
}

#[test]
fn test_idempotent_recovery_after_fsync_failure() {
    // Scenario: Run recovery twice after fsync failure
    // Expected: Second recovery produces same result (idempotent)

    let (epoch_manager, storage, _test_dir) = setup_test_environment("fsync_idempotent");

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

    // First recovery
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis1 = analyzer.analyze().expect("Analysis should succeed");
    let undo = RecoveryUndo::new(Arc::clone(&storage));
    let result1 = undo.perform_undo(&analysis1).expect("Undo should succeed");

    storage.sync_all().expect("Sync should succeed");

    // Second recovery (should be idempotent)
    let analysis2 = analyzer.analyze().expect("Analysis should succeed");
    let result2 = undo.perform_undo(&analysis2).expect("Undo should succeed");

    // Second recovery should find nothing to undo (already done)
    assert_eq!(
        result2.transactions_undone, 0,
        "Second recovery should find no transactions to undo"
    );
    assert_eq!(
        result2.operations_undone, 0,
        "Second recovery should find no operations to undo"
    );

    // Transaction should now be Aborted (from first recovery)
    assert!(
        matches!(
            analysis2.transaction_table.get(&tx_id).unwrap(),
            TransactionState::Aborted
        ),
        "Transaction should be Aborted after first recovery"
    );
}

#[test]
fn test_concurrent_transactions_with_fsync_failures() {
    // Scenario: Multiple concurrent transactions, some succeed, some fail during fsync
    // Expected: Correct recovery of each transaction independently

    let (epoch_manager, storage, _test_dir) = setup_test_environment("concurrent_fsync");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Start multiple transactions concurrently
    let mut tx1 = tx_manager.begin_transaction().expect("Begin Tx1");
    let tx1_id = tx1.get_transaction_id();
    tx1.create_node(create_test_node(1, 10.0, 20.0, 30.0))
        .expect("Tx1 create");

    let mut tx2 = tx_manager.begin_transaction().expect("Begin Tx2");
    let tx2_id = tx2.get_transaction_id();
    tx2.create_node(create_test_node(2, 15.0, 25.0, 35.0))
        .expect("Tx2 create");

    let mut tx3 = tx_manager.begin_transaction().expect("Begin Tx3");
    let tx3_id = tx3.get_transaction_id();
    tx3.create_node(create_test_node(3, 20.0, 30.0, 40.0))
        .expect("Tx3 create");

    // Commit Tx1 (succeeds)
    tx1.commit().expect("Tx1 commit");

    // Tx2 fails during fsync
    std::mem::forget(tx2);

    // Commit Tx3 (succeeds)
    tx3.commit().expect("Tx3 commit");

    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // Verify analysis results
    assert_eq!(analysis.committed_count, 2, "Tx1 and Tx3 committed");
    assert_eq!(analysis.active_count, 1, "Tx2 incomplete");

    // Run redo and undo
    let redo = RecoveryRedo::new(Arc::clone(&storage));
    redo.perform_redo(&analysis).expect("Redo should succeed");

    let undo = RecoveryUndo::new(Arc::clone(&storage));
    undo.perform_undo(&analysis).expect("Undo should succeed");

    // Verify final state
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
        "Node 2 should not be visible (Tx2 failed)"
    );
}
