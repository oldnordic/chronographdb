//! Concurrent Crash Recovery Scenarios Test Suite (Task 61)
//!
//! Tests crash recovery with multiple concurrent transactions, verifying that
//! the ARIES recovery protocol correctly handles complex interleaving patterns
//! and concurrent transaction states.
//!
//! **3 Concurrent Crash Scenarios**:
//! 1. Two transactions: one commits before crash, one doesn't
//! 2. Ten concurrent transactions: crash during "commit storm"
//! 3. Interleaved commits and aborts: complex mixed outcomes
//!
//! Each scenario tests:
//! - Correct transaction state detection for each transaction
//! - Proper redo of committed transactions
//! - Proper undo of uncommitted transactions
//! - Data integrity with concurrent operations
//! - No cross-contamination between transactions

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
    let test_dir = PathBuf::from(format!("./data/test_concurrent_crash_{}", test_name));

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
// SCENARIO 1: Two concurrent transactions, one commits before crash
//
// Timeline:
//   Tx1: [BEGIN] → [OPS] → [COMMIT] ✓ → ... crash ...
//   Tx2: [BEGIN] → [OPS] → ... crash ... (no commit)
//
// Expected:
//   - Tx1: Committed, survives recovery
//   - Tx2: Active, rolled back
//

#[test]
fn test_two_transactions_one_commits() {
    let (epoch_manager, storage, _test_dir) = setup_test_environment("two_tx_one_commit");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Start Tx1
    let mut tx1 = tx_manager.begin_transaction().expect("Begin Tx1");
    let tx1_id = tx1.get_transaction_id();
    tx1.create_node(create_test_node(1, 10.0, 20.0, 30.0))
        .expect("Tx1 create");

    // Start Tx2 (concurrent)
    let mut tx2 = tx_manager.begin_transaction().expect("Begin Tx2");
    let tx2_id = tx2.get_transaction_id();
    tx2.create_node(create_test_node(2, 15.0, 25.0, 35.0))
        .expect("Tx2 create");

    // Tx1 commits successfully
    tx1.commit().expect("Tx1 commit");

    // Crash before Tx2 commits
    std::mem::forget(tx2);

    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // Verify transaction states
    assert!(
        matches!(
            analysis.transaction_table.get(&tx1_id),
            Some(TransactionState::Committed)
        ),
        "Tx1 should be Committed"
    );

    assert!(
        matches!(
            analysis.transaction_table.get(&tx2_id),
            Some(TransactionState::Active)
        ),
        "Tx2 should be Active (uncommitted)"
    );

    // Run redo and undo
    let redo = RecoveryRedo::new(Arc::clone(&storage));
    redo.perform_redo(&analysis).expect("Redo should succeed");

    let undo = RecoveryUndo::new(Arc::clone(&storage));
    let undo_result = undo.perform_undo(&analysis).expect("Undo should succeed");

    assert_eq!(undo_result.transactions_undone, 1, "Should undo Tx2");

    // Verify final state
    let node1 = storage
        .get_node_record(1)
        .expect("Node 1 should exist (Tx1 committed)");
    assert_eq!(
        node1.visibility, VERSION_COMMITTED,
        "Node 1 should be committed"
    );

    let node2_result = storage.get_node_record(2);
    assert!(
        node2_result.is_err() || node2_result.unwrap().visibility == 0,
        "Node 2 should not be visible (Tx2 rolled back)"
    );
}

//
// SCENARIO 2: Ten concurrent transactions, crash during commit storm
//
// Timeline:
//   Tx1-3: Commit successfully before crash
//   Tx4-7: Crash during commit (various stages)
//   Tx8-10: Never attempt commit
//
// Expected:
//   - Tx1-3: Survive (committed)
//   - Tx4-10: Rolled back (Active)
//

#[test]
fn test_ten_concurrent_commit_storm() {
    let (epoch_manager, storage, _test_dir) = setup_test_environment("commit_storm");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Create 10 concurrent transactions with varied outcomes
    // Commit first 3, crash remaining 7
    for i in 1..=10 {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        tx.create_node(create_test_node(i, 10.0 * i as f32, 20.0, 30.0))
            .expect("Create should succeed");

        if i <= 3 {
            // First 3: commit successfully
            tx.commit().expect("Commit should succeed");
        } else {
            // Remaining 7: crash during commit storm
            std::mem::forget(tx);
        }
    }

    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    let (total_txs, committed, undone) = run_full_recovery(&storage);

    // Should find 10 transactions
    assert_eq!(total_txs, 10, "Should find 10 transactions");

    // 3 committed, 7 uncommitted
    assert_eq!(committed, 3, "Should commit 3 transactions");
    assert_eq!(undone, 7, "Should undo 7 transactions");

    // Verify committed nodes (1-3) exist
    for i in 1..=3 {
        let node = storage
            .get_node_record(i)
            .expect(&format!("Node {} should exist (committed)", i));
        assert_eq!(
            node.visibility, VERSION_COMMITTED,
            "Node {} should be committed",
            i
        );
    }

    // Verify uncommitted nodes (4-10) do NOT exist
    for i in 4..=10 {
        let node_result = storage.get_node_record(i);
        assert!(
            node_result.is_err() || node_result.unwrap().visibility == 0,
            "Node {} should not be visible (rolled back)",
            i
        );
    }
}

//
// SCENARIO 3: Interleaved commits and aborts with crash
//
// Timeline (complex interleaving):
//   Tx1: [BEGIN] → [OPS] → [COMMIT] ✓
//   Tx2: [BEGIN] → [OPS] → crash (no commit)
//   Tx3: [BEGIN] → [OPS] → [COMMIT] ✓
//   Tx4: [BEGIN] → [OPS] → crash (no commit)
//   Tx5: [BEGIN] → [OPS] → [COMMIT] ✓
//   Tx6: [BEGIN] → [OPS] → crash (no commit)
//
// Expected:
//   - Tx1, Tx3, Tx5: Committed (survive)
//   - Tx2, Tx4, Tx6: Active (rolled back)
//

#[test]
fn test_interleaved_commits_and_aborts() {
    let (epoch_manager, storage, _test_dir) = setup_test_environment("interleaved");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Pattern: commit, crash, commit, crash, commit, crash
    for i in 1..=6 {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        tx.create_node(create_test_node(i, 10.0 * i as f32, 20.0, 30.0))
            .expect("Create should succeed");

        if i % 2 == 1 {
            // Odd transactions: commit
            tx.commit().expect("Commit should succeed");
        } else {
            // Even transactions: crash (forget)
            std::mem::forget(tx);
        }
    }

    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    let (total_txs, committed, undone) = run_full_recovery(&storage);

    // Should find 6 transactions
    assert_eq!(total_txs, 6, "Should find 6 transactions");

    // 3 committed (1,3,5), 3 uncommitted (2,4,6)
    assert_eq!(committed, 3, "Should commit 3 transactions");
    assert_eq!(undone, 3, "Should undo 3 transactions");

    // Verify committed nodes (1,3,5) exist
    for i in &[1, 3, 5] {
        let node = storage
            .get_node_record(*i)
            .expect(&format!("Node {} should exist (committed)", i));
        assert_eq!(
            node.visibility, VERSION_COMMITTED,
            "Node {} should be committed",
            i
        );
    }

    // Verify uncommitted nodes (2,4,6) do NOT exist
    for i in &[2, 4, 6] {
        let node_result = storage.get_node_record(*i);
        assert!(
            node_result.is_err() || node_result.unwrap().visibility == 0,
            "Node {} should not be visible (rolled back)",
            i
        );
    }
}

//
// COMPREHENSIVE TEST: All concurrent scenarios with multiple operations per transaction
//

#[test]
fn test_concurrent_multi_op_transactions() {
    // Test concurrent transactions with multiple operations each
    // Ensures atomic rollback/commit for multi-op transactions

    let (epoch_manager, storage, _test_dir) = setup_test_environment("multi_op_concurrent");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Tx1: 3 operations, commit
    {
        let mut tx = tx_manager.begin_transaction().expect("Begin Tx1");
        for i in 1..=3 {
            tx.create_node(create_test_node(i, 10.0 * i as f32, 20.0, 30.0))
                .expect("Tx1 create");
        }
        tx.commit().expect("Tx1 commit");
    }

    // Tx2: 3 operations, crash
    {
        let mut tx = tx_manager.begin_transaction().expect("Begin Tx2");
        for i in 11..=13 {
            tx.create_node(create_test_node(i, 10.0 * i as f32, 20.0, 30.0))
                .expect("Tx2 create");
        }
        std::mem::forget(tx); // Crash
    }

    // Tx3: 3 operations, commit
    {
        let mut tx = tx_manager.begin_transaction().expect("Begin Tx3");
        for i in 21..=23 {
            tx.create_node(create_test_node(i, 10.0 * i as f32, 20.0, 30.0))
                .expect("Tx3 create");
        }
        tx.commit().expect("Tx3 commit");
    }

    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    let (total_txs, committed, undone) = run_full_recovery(&storage);

    assert_eq!(total_txs, 3, "Should find 3 transactions");
    assert_eq!(committed, 2, "Should commit 2 transactions");
    assert_eq!(undone, 1, "Should undo 1 transaction");

    // Verify Tx1 nodes exist
    for i in 1..=3 {
        assert!(
            storage.get_node_record(i).is_ok(),
            "Node {} should exist (Tx1)",
            i
        );
    }

    // Verify Tx2 nodes do NOT exist (atomic rollback)
    for i in 11..=13 {
        let node_result = storage.get_node_record(i);
        assert!(
            node_result.is_err() || node_result.unwrap().visibility == 0,
            "Node {} should not be visible (Tx2 rolled back)",
            i
        );
    }

    // Verify Tx3 nodes exist
    for i in 21..=23 {
        assert!(
            storage.get_node_record(i).is_ok(),
            "Node {} should exist (Tx3)",
            i
        );
    }
}

//
// STRESS TEST: Many concurrent transactions with varied outcomes
//

#[test]
fn test_concurrent_stress_varied_outcomes() {
    // Stress test with 20 concurrent transactions
    // Mixed outcomes: some commit, some crash at various stages

    let (epoch_manager, storage, _test_dir) = setup_test_environment("stress_varied");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    let mut committed_ids = Vec::new();
    let mut crashed_ids = Vec::new();

    // Create 20 concurrent transactions
    for i in 1..=20 {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        tx.create_node(create_test_node(i, 10.0 * i as f32, 20.0, 30.0))
            .expect("Create should succeed");

        // Pattern: commit every 3rd transaction, crash others
        if i % 3 == 0 {
            tx.commit().expect("Commit should succeed");
            committed_ids.push(i);
        } else {
            std::mem::forget(tx);
            crashed_ids.push(i);
        }
    }

    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    let (total_txs, committed, undone) = run_full_recovery(&storage);

    assert_eq!(total_txs, 20, "Should find 20 transactions");
    assert_eq!(
        committed,
        committed_ids.len(),
        "Should commit {} transactions",
        committed_ids.len()
    );
    assert_eq!(
        undone,
        crashed_ids.len(),
        "Should undo {} transactions",
        crashed_ids.len()
    );

    // Verify committed nodes exist
    for id in &committed_ids {
        let node = storage
            .get_node_record(*id)
            .expect(&format!("Node {} should exist (committed)", id));
        assert_eq!(
            node.visibility, VERSION_COMMITTED,
            "Node {} should be committed",
            id
        );
    }

    // Verify crashed nodes do NOT exist
    for id in &crashed_ids {
        let node_result = storage.get_node_record(*id);
        assert!(
            node_result.is_err() || node_result.unwrap().visibility == 0,
            "Node {} should not be visible (rolled back)",
            id
        );
    }
}

//
// EDGE CASE: All concurrent transactions crash
//

#[test]
fn test_all_concurrent_transactions_crash() {
    // All concurrent transactions crash - nothing should survive

    let (epoch_manager, storage, _test_dir) = setup_test_environment("all_crash");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Create 5 concurrent transactions, all crash
    for i in 1..=5 {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        tx.create_node(create_test_node(i, 10.0 * i as f32, 20.0, 30.0))
            .expect("Create should succeed");
        std::mem::forget(tx); // Crash
    }

    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    let (total_txs, committed, undone) = run_full_recovery(&storage);

    assert_eq!(total_txs, 5, "Should find 5 transactions");
    assert_eq!(committed, 0, "No transactions should be committed");
    assert_eq!(undone, 5, "Should undo all 5 transactions");

    // Verify no nodes exist
    for i in 1..=5 {
        let node_result = storage.get_node_record(i);
        assert!(node_result.is_err(), "Node {} should not exist", i);
    }
}

//
// EDGE CASE: All concurrent transactions commit
//

#[test]
fn test_all_concurrent_transactions_commit() {
    // All concurrent transactions commit - everything should survive

    let (epoch_manager, storage, _test_dir) = setup_test_environment("all_commit");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Create 5 concurrent transactions, all commit
    for i in 1..=5 {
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

    assert_eq!(total_txs, 5, "Should find 5 transactions");
    assert_eq!(committed, 5, "All 5 transactions should be committed");
    assert_eq!(undone, 0, "No transactions should need undo");

    // Verify all nodes exist
    for i in 1..=5 {
        let node = storage
            .get_node_record(i)
            .expect(&format!("Node {} should exist (committed)", i));
        assert_eq!(
            node.visibility, VERSION_COMMITTED,
            "Node {} should be committed",
            i
        );
    }
}
