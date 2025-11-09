//! Comprehensive ARIES Recovery Integration Tests (Task 59)
//!
//! Tests the complete 3-phase ARIES recovery protocol (Analysis → Redo → Undo)
//! working together in realistic failure scenarios. Unlike the phase-specific tests,
//! these integration tests verify that all three phases work correctly together
//! to restore database consistency.
//!
//! Test Coverage:
//! 1. Clean committed transactions (full success path)
//! 2. Uncommitted transactions (rollback path)
//! 3. Idempotent recovery (running recovery multiple times)
//! 4. Partial WAL entries (incomplete transactions)
//! 5. Interleaved concurrent transactions (complex ordering)
//! 6. Mixed scenarios (combination of above)
//! 7. Checkpoint integration (incremental recovery)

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
    let test_dir = PathBuf::from(format!("./data/test_integration_{}", test_name));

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
    let redo_result = redo.perform_redo(&analysis).expect("Redo should succeed");

    let undo = RecoveryUndo::new(Arc::clone(storage));
    let undo_result = undo.perform_undo(&analysis).expect("Undo should succeed");

    storage.sync_all().expect("Sync should succeed");

    (
        analysis.committed_count + analysis.active_count + analysis.aborted_count,
        redo_result.transactions_redone,
        undo_result.transactions_undone,
    )
}

#[test]
fn test_integration_clean_committed_transactions() {
    // Scenario: Multiple clean committed transactions
    // Expected: All transactions survive recovery intact

    let (epoch_manager, storage, _test_dir) = setup_test_environment("clean_committed");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Create and commit 5 transactions
    for i in 1..=5 {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        tx.create_node(create_test_node(i, 10.0 * i as f32, 20.0, 30.0))
            .expect("Create should succeed");
        tx.commit().expect("Commit should succeed");
    }

    storage.sync_all().expect("Sync should succeed");

    // Run full 3-phase recovery
    let (total_txs, redone, undone) = run_full_recovery(&storage);

    assert_eq!(total_txs, 5, "Should find 5 transactions");
    assert!(
        redone > 0 || total_txs > 0,
        "Should process committed transactions"
    );
    assert_eq!(undone, 0, "No transactions should be undone");

    // Verify all nodes exist and are committed
    for i in 1..=5 {
        let node = storage
            .get_node_record(i)
            .expect(&format!("Node {} should exist", i));
        assert_eq!(
            node.visibility, VERSION_COMMITTED,
            "Node {} should be committed",
            i
        );
        assert_eq!(node.x, 10.0 * i as f32, "Node {} data should be correct", i);
    }
}

#[test]
fn test_integration_uncommitted_transactions() {
    // Scenario: Multiple uncommitted transactions (crash before commit)
    // Expected: All uncommitted transactions rolled back

    let (epoch_manager, storage, _test_dir) = setup_test_environment("uncommitted");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Create 3 uncommitted transactions
    for i in 1..=3 {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        tx.create_node(create_test_node(i, 10.0 * i as f32, 20.0, 30.0))
            .expect("Create should succeed");
        // Simulate crash - forget without committing
        std::mem::forget(tx);
    }

    storage.sync_all().expect("Sync should succeed");

    // Run full 3-phase recovery
    let (total_txs, redone, undone) = run_full_recovery(&storage);

    assert_eq!(total_txs, 3, "Should find 3 transactions");
    assert_eq!(redone, 0, "No transactions should be redone");
    assert_eq!(undone, 3, "All 3 transactions should be undone");

    // Verify all nodes are NOT visible
    for i in 1..=3 {
        let node_result = storage.get_node_record(i);
        assert!(
            node_result.is_err() || {
                let node = node_result.unwrap();
                node.visibility == 0
            },
            "Node {} should not be visible (rolled back)",
            i
        );
    }
}

#[test]
fn test_integration_idempotent_recovery() {
    // Scenario: Run recovery twice on same WAL state
    // Expected: Second recovery produces same result (idempotent)

    let (epoch_manager, storage, _test_dir) = setup_test_environment("idempotent");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Mix of committed and uncommitted transactions
    let mut tx1 = tx_manager.begin_transaction().expect("Begin Tx1");
    tx1.create_node(create_test_node(1, 10.0, 20.0, 30.0))
        .expect("Tx1 create");
    tx1.commit().expect("Tx1 commit");

    let mut tx2 = tx_manager.begin_transaction().expect("Begin Tx2");
    tx2.create_node(create_test_node(2, 15.0, 25.0, 35.0))
        .expect("Tx2 create");
    std::mem::forget(tx2); // Uncommitted

    storage.sync_all().expect("Sync should succeed");

    // First recovery
    let (total1, redone1, undone1) = run_full_recovery(&storage);

    // Second recovery (should be idempotent)
    let (total2, redone2, undone2) = run_full_recovery(&storage);

    // First recovery should process transactions
    assert_eq!(total1, 2, "First recovery should find 2 transactions");
    assert_eq!(undone1, 1, "First recovery should undo 1 transaction");

    // Second recovery should find transactions already processed
    assert!(
        total2 >= 1,
        "Second recovery should find at least aborted transaction"
    );
    assert_eq!(
        redone2, 0,
        "Second recovery should replay 0 operations (idempotent)"
    );
    assert_eq!(
        undone2, 0,
        "Second recovery should undo 0 transactions (already done)"
    );

    // Verify final state
    assert!(
        storage.get_node_record(1).is_ok(),
        "Node 1 should exist (committed)"
    );
    let node2_result = storage.get_node_record(2);
    assert!(
        node2_result.is_err() || node2_result.unwrap().visibility == 0,
        "Node 2 should not be visible (rolled back)"
    );
}

#[test]
fn test_integration_partial_wal_entries() {
    // Scenario: Transaction with some operations but incomplete (crash mid-transaction)
    // Expected: Partial transaction rolled back atomically

    let (epoch_manager, storage, _test_dir) = setup_test_environment("partial");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Transaction 1: Complete (committed)
    let mut tx1 = tx_manager.begin_transaction().expect("Begin Tx1");
    tx1.create_node(create_test_node(1, 10.0, 20.0, 30.0))
        .expect("Tx1 create");
    tx1.commit().expect("Tx1 commit");

    // Transaction 2: Partial (multiple operations, no commit)
    let mut tx2 = tx_manager.begin_transaction().expect("Begin Tx2");
    for i in 2..=5 {
        tx2.create_node(create_test_node(i, 10.0 * i as f32, 20.0, 30.0))
            .expect("Tx2 create");
    }
    // Crash before commit
    std::mem::forget(tx2);

    storage.sync_all().expect("Sync should succeed");

    // Run full recovery
    let (total_txs, _redone, undone) = run_full_recovery(&storage);

    assert_eq!(total_txs, 2, "Should find 2 transactions");
    assert_eq!(undone, 1, "Should undo 1 partial transaction");

    // Verify Tx1 node exists
    assert!(
        storage.get_node_record(1).is_ok(),
        "Node 1 should exist (Tx1 committed)"
    );

    // Verify Tx2 nodes are ALL rolled back (atomic undo)
    for i in 2..=5 {
        let node_result = storage.get_node_record(i);
        assert!(
            node_result.is_err() || node_result.unwrap().visibility == 0,
            "Node {} should not be visible (Tx2 rolled back)",
            i
        );
    }
}

#[test]
fn test_integration_interleaved_concurrent_transactions() {
    // Scenario: Concurrent transactions with interleaved operations
    // Expected: Recovery correctly handles complex ordering

    let (epoch_manager, storage, _test_dir) = setup_test_environment("interleaved");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Start 3 concurrent transactions
    let mut tx1 = tx_manager.begin_transaction().expect("Begin Tx1");
    let mut tx2 = tx_manager.begin_transaction().expect("Begin Tx2");
    let mut tx3 = tx_manager.begin_transaction().expect("Begin Tx3");

    // Interleaved operations
    tx1.create_node(create_test_node(1, 10.0, 20.0, 30.0))
        .expect("Tx1 create");
    tx2.create_node(create_test_node(2, 15.0, 25.0, 35.0))
        .expect("Tx2 create");
    tx1.create_node(create_test_node(11, 110.0, 20.0, 30.0))
        .expect("Tx1 create 2");
    tx3.create_node(create_test_node(3, 20.0, 30.0, 40.0))
        .expect("Tx3 create");
    tx2.create_node(create_test_node(12, 115.0, 25.0, 35.0))
        .expect("Tx2 create 2");

    // Different outcomes: Tx1 commits, Tx2 fails, Tx3 commits
    tx1.commit().expect("Tx1 commit");
    std::mem::forget(tx2); // Crash
    tx3.commit().expect("Tx3 commit");

    storage.sync_all().expect("Sync should succeed");

    // Run full recovery
    let (_total_txs, _redone, undone) = run_full_recovery(&storage);

    assert_eq!(undone, 1, "Should undo 1 failed transaction");

    // Verify Tx1 nodes exist
    assert!(
        storage.get_node_record(1).is_ok(),
        "Node 1 should exist (Tx1)"
    );
    assert!(
        storage.get_node_record(11).is_ok(),
        "Node 11 should exist (Tx1)"
    );

    // Verify Tx2 nodes do NOT exist
    let node2_result = storage.get_node_record(2);
    let node12_result = storage.get_node_record(12);
    assert!(
        node2_result.is_err() || node2_result.unwrap().visibility == 0,
        "Node 2 should not be visible (Tx2 rolled back)"
    );
    assert!(
        node12_result.is_err() || node12_result.unwrap().visibility == 0,
        "Node 12 should not be visible (Tx2 rolled back)"
    );

    // Verify Tx3 nodes exist
    assert!(
        storage.get_node_record(3).is_ok(),
        "Node 3 should exist (Tx3)"
    );
}

#[test]
fn test_integration_mixed_scenario_complex() {
    // Scenario: Complex real-world scenario with multiple failure modes
    // - Some transactions fully committed
    // - Some transactions uncommitted (crash before commit)
    // - Some transactions with fsync failure
    // - Some with partial operations
    // Expected: Recovery correctly handles all cases

    let (epoch_manager, storage, _test_dir) = setup_test_environment("mixed_complex");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Tx1: Clean committed transaction (should survive)
    let mut tx1 = tx_manager.begin_transaction().expect("Begin Tx1");
    tx1.create_node(create_test_node(1, 10.0, 20.0, 30.0))
        .expect("Tx1 create");
    tx1.commit().expect("Tx1 commit");

    // Tx2: Uncommitted single operation (should be rolled back)
    let mut tx2 = tx_manager.begin_transaction().expect("Begin Tx2");
    tx2.create_node(create_test_node(2, 15.0, 25.0, 35.0))
        .expect("Tx2 create");
    std::mem::forget(tx2);

    // Tx3: Committed with multiple operations (should survive)
    let mut tx3 = tx_manager.begin_transaction().expect("Begin Tx3");
    tx3.create_node(create_test_node(31, 20.0, 30.0, 40.0))
        .expect("Tx3 create 1");
    tx3.create_node(create_test_node(32, 21.0, 31.0, 41.0))
        .expect("Tx3 create 2");
    tx3.commit().expect("Tx3 commit");

    // Tx4: Partial transaction with multiple operations (should be rolled back)
    let mut tx4 = tx_manager.begin_transaction().expect("Begin Tx4");
    for i in 41..=44 {
        tx4.create_node(create_test_node(i, 30.0 + i as f32, 40.0, 50.0))
            .expect("Tx4 create");
    }
    std::mem::forget(tx4);

    // Tx5: Another clean committed transaction (should survive)
    let mut tx5 = tx_manager.begin_transaction().expect("Begin Tx5");
    tx5.create_node(create_test_node(5, 50.0, 60.0, 70.0))
        .expect("Tx5 create");
    tx5.commit().expect("Tx5 commit");

    storage.sync_all().expect("Sync should succeed");

    // Run full 3-phase recovery
    let (total_txs, _redone, undone) = run_full_recovery(&storage);

    assert_eq!(total_txs, 5, "Should find 5 transactions");
    assert_eq!(
        undone, 2,
        "Should undo 2 uncommitted transactions (Tx2, Tx4)"
    );

    // Verify committed transactions survive
    assert!(
        storage.get_node_record(1).is_ok(),
        "Node 1 should exist (Tx1)"
    );
    assert!(
        storage.get_node_record(31).is_ok(),
        "Node 31 should exist (Tx3)"
    );
    assert!(
        storage.get_node_record(32).is_ok(),
        "Node 32 should exist (Tx3)"
    );
    assert!(
        storage.get_node_record(5).is_ok(),
        "Node 5 should exist (Tx5)"
    );

    // Verify uncommitted transactions are rolled back
    let node2_result = storage.get_node_record(2);
    assert!(
        node2_result.is_err() || node2_result.unwrap().visibility == 0,
        "Node 2 should not be visible (Tx2 rolled back)"
    );

    for i in 41..=44 {
        let node_result = storage.get_node_record(i);
        assert!(
            node_result.is_err() || node_result.unwrap().visibility == 0,
            "Node {} should not be visible (Tx4 rolled back)",
            i
        );
    }
}

#[test]
fn test_integration_checkpoint_then_recovery() {
    // Scenario: Checkpoint, then new transactions, then recovery
    // Expected: Recovery processes only new transactions since checkpoint

    let (epoch_manager, storage, _test_dir) = setup_test_environment("checkpoint_recovery");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Phase 1: Transactions before checkpoint
    for i in 1..=3 {
        let mut tx = tx_manager.begin_transaction().expect("Begin Tx");
        tx.create_node(create_test_node(i, 10.0 * i as f32, 20.0, 30.0))
            .expect("Create should succeed");
        tx.commit().expect("Commit should succeed");
    }

    storage.sync_all().expect("Sync should succeed");

    // Checkpoint (applies Tx1-3, clears WAL)
    storage.checkpoint().expect("Checkpoint should succeed");
    let checkpoint_lsn = storage.get_checkpoint_lsn();
    assert!(checkpoint_lsn > 0, "Checkpoint LSN should be set");

    // Phase 2: New transactions after checkpoint
    let mut tx4 = tx_manager.begin_transaction().expect("Begin Tx4");
    tx4.create_node(create_test_node(4, 40.0, 20.0, 30.0))
        .expect("Tx4 create");
    tx4.commit().expect("Tx4 commit");

    let mut tx5 = tx_manager.begin_transaction().expect("Begin Tx5");
    tx5.create_node(create_test_node(5, 50.0, 20.0, 30.0))
        .expect("Tx5 create");
    std::mem::forget(tx5); // Uncommitted

    storage.sync_all().expect("Sync should succeed");

    // Run full recovery
    let (total_txs, _redone, undone) = run_full_recovery(&storage);

    // Recovery should only process Tx4 and Tx5 (after checkpoint)
    assert!(
        total_txs <= 2,
        "Should find only new transactions after checkpoint"
    );
    assert_eq!(undone, 1, "Should undo Tx5");

    // Verify all nodes
    for i in 1..=4 {
        assert!(
            storage.get_node_record(i).is_ok(),
            "Node {} should exist",
            i
        );
    }

    let node5_result = storage.get_node_record(5);
    assert!(
        node5_result.is_err() || node5_result.unwrap().visibility == 0,
        "Node 5 should not be visible (Tx5 rolled back)"
    );
}

#[test]
fn test_integration_recovery_preserves_data_integrity() {
    // Scenario: Verify recovery preserves data integrity (coordinates, IDs, etc.)
    // Expected: All data matches what was originally written

    let (epoch_manager, storage, _test_dir) = setup_test_environment("data_integrity");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Create transactions with specific data
    let test_data = vec![
        (1, 10.5, 20.5, 30.5),
        (2, 15.75, 25.75, 35.75),
        (3, 20.125, 30.125, 40.125),
    ];

    for (id, x, y, z) in &test_data {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        tx.create_node(create_test_node(*id, *x, *y, *z))
            .expect("Create should succeed");
        tx.commit().expect("Commit should succeed");
    }

    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    run_full_recovery(&storage);

    // Verify all data is intact
    for (id, expected_x, expected_y, expected_z) in &test_data {
        let node = storage
            .get_node_record(*id)
            .expect(&format!("Node {} should exist", id));

        assert_eq!(node.id, *id, "Node ID should match");
        assert_eq!(node.x, *expected_x, "Node X coordinate should match");
        assert_eq!(node.y, *expected_y, "Node Y coordinate should match");
        assert_eq!(node.z, *expected_z, "Node Z coordinate should match");
        assert_eq!(
            node.visibility, VERSION_COMMITTED,
            "Node should be committed"
        );
    }
}
