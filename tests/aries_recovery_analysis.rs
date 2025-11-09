//! Test suite for ARIES Recovery Analysis Phase (Task 53)
//!
//! Tests the Analysis phase of ARIES recovery protocol:
//! - Scan WAL from last checkpoint
//! - Build transaction state map (Active/Committed/Aborted)
//! - Identify partial transactions (missing COMMIT_TX)
//! - Handle CRC validation and corruption detection
//!
//! TDD RED Phase: These tests will fail until RecoveryAnalyzer is implemented.

use geographdb_prototype::concurrency::epoch::EpochManager;
use geographdb_prototype::concurrency::recovery::{
    AnalysisResult, RecoveryAnalyzer, TransactionState,
};
use geographdb_prototype::concurrency::transaction_manager::TransactionManager;
use geographdb_prototype::storage::data_structures::{NodeRec, VERSION_UNCOMMITTED};
use geographdb_prototype::storage::manager::StorageManager;
use std::path::PathBuf;
use std::sync::Arc;

fn setup_test_environment(test_name: &str) -> (Arc<EpochManager>, Arc<StorageManager>, PathBuf) {
    let test_dir = PathBuf::from(format!("./data/test_recovery_analysis_{}", test_name));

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
fn test_recovery_analyzer_struct_exists() {
    // RED: RecoveryAnalyzer should exist with basic API

    let (_epoch_manager, storage, _test_dir) = setup_test_environment("analyzer_exists");

    // Should be able to create analyzer
    let _analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
}

#[test]
fn test_analysis_result_structure() {
    // RED: AnalysisResult should contain transaction table and metadata

    let (_epoch_manager, storage, _test_dir) = setup_test_environment("result_structure");
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));

    // Should be able to run analysis
    let result = analyzer.analyze().expect("Analysis should succeed");

    // Result should have transaction table
    let _tx_table = &result.transaction_table;

    // Result should have last LSN
    let _last_lsn = result.last_lsn;

    // Result should have count of transactions by state
    let _committed_count = result.committed_count;
    let _aborted_count = result.aborted_count;
    let _active_count = result.active_count;
}

#[test]
fn test_empty_wal_analysis() {
    // RED: Analysis of empty WAL should succeed with no transactions

    let (_epoch_manager, storage, _test_dir) = setup_test_environment("empty_wal");
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));

    let result = analyzer
        .analyze()
        .expect("Empty WAL analysis should succeed");

    assert_eq!(
        result.transaction_table.len(),
        0,
        "Empty WAL should have no transactions"
    );
    assert_eq!(result.committed_count, 0, "No committed transactions");
    assert_eq!(result.aborted_count, 0, "No aborted transactions");
    assert_eq!(result.active_count, 0, "No active transactions");
}

#[test]
fn test_single_committed_transaction_analysis() {
    // RED: Single committed transaction should be identified correctly

    let (epoch_manager, storage, _test_dir) = setup_test_environment("single_committed");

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

    // Ensure WAL is synced
    storage.sync_all().expect("Sync should succeed");

    // Analyze WAL
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let result = analyzer.analyze().expect("Analysis should succeed");

    // Should find one committed transaction
    assert_eq!(
        result.transaction_table.len(),
        1,
        "Should have 1 transaction"
    );
    assert_eq!(
        result.committed_count, 1,
        "Should have 1 committed transaction"
    );
    assert_eq!(
        result.aborted_count, 0,
        "Should have 0 aborted transactions"
    );
    assert_eq!(result.active_count, 0, "Should have 0 active transactions");

    // Verify transaction state
    let tx_state = result
        .transaction_table
        .get(&tx_id)
        .expect("Transaction should be in table");
    assert!(
        matches!(tx_state, TransactionState::Committed),
        "Transaction should be Committed, got {:?}",
        tx_state
    );
}

#[test]
fn test_single_aborted_transaction_analysis() {
    // RED: Single aborted transaction should be identified correctly

    let (epoch_manager, storage, _test_dir) = setup_test_environment("single_aborted");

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

    // Ensure WAL is synced
    storage.sync_all().expect("Sync should succeed");

    // Analyze WAL
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let result = analyzer.analyze().expect("Analysis should succeed");

    // Should find one aborted transaction
    assert_eq!(
        result.transaction_table.len(),
        1,
        "Should have 1 transaction"
    );
    assert_eq!(
        result.committed_count, 0,
        "Should have 0 committed transactions"
    );
    assert_eq!(result.aborted_count, 1, "Should have 1 aborted transaction");
    assert_eq!(result.active_count, 0, "Should have 0 active transactions");

    // Verify transaction state
    let tx_state = result
        .transaction_table
        .get(&tx_id)
        .expect("Transaction should be in table");
    assert!(
        matches!(tx_state, TransactionState::Aborted),
        "Transaction should be Aborted, got {:?}",
        tx_state
    );
}

#[test]
fn test_partial_transaction_analysis() {
    // RED: Partial transaction (BEGIN but no COMMIT/ABORT) should be Active

    let (epoch_manager, storage, _test_dir) = setup_test_environment("partial_transaction");

    // Create a transaction but don't commit/abort (simulate crash)
    let tx_id = {
        let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(1, 10.0, 20.0, 30.0);
        tx.create_node(node).expect("Create should succeed");
        let tx_id = tx.get_transaction_id();

        // Simulate crash - don't commit or abort, just drop
        std::mem::forget(tx); // Prevent automatic cleanup
        tx_id
    };

    // Ensure WAL is synced before "crash"
    storage.sync_all().expect("Sync should succeed");

    // IMPORTANT: Analyze BEFORE reopening storage
    // (Reopening triggers automatic WAL replay which clears entries)
    // In real ARIES recovery (Task 54/55), we'll disable automatic replay
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let result = analyzer.analyze().expect("Analysis should succeed");

    // Should find one active/partial transaction
    assert_eq!(
        result.transaction_table.len(),
        1,
        "Should have 1 transaction"
    );
    assert_eq!(
        result.committed_count, 0,
        "Should have 0 committed transactions"
    );
    assert_eq!(
        result.aborted_count, 0,
        "Should have 0 aborted transactions"
    );
    assert_eq!(
        result.active_count, 1,
        "Should have 1 active/partial transaction"
    );

    // Verify transaction state is Active (needs to be rolled back)
    let tx_state = result
        .transaction_table
        .get(&tx_id)
        .expect("Transaction should be in table");
    assert!(
        matches!(tx_state, TransactionState::Active),
        "Partial transaction should be Active, got {:?}",
        tx_state
    );
}

#[test]
fn test_multiple_transactions_mixed_states() {
    // RED: Multiple transactions in different states should all be tracked

    let (epoch_manager, storage, _test_dir) = setup_test_environment("mixed_states");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Transaction 1: Committed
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

    // Transaction 2: Aborted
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

    // Transaction 3: Partial (simulate crash)
    let tx3_id = {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(3, 20.0, 30.0, 40.0);
        tx.create_node(node).expect("Create should succeed");
        let tx_id = tx.get_transaction_id();
        std::mem::forget(tx); // Don't commit/abort
        tx_id
    };

    // Sync before "crash"
    storage.sync_all().expect("Sync should succeed");

    // IMPORTANT: Analyze BEFORE reopening storage
    // (Reopening triggers automatic WAL replay which clears entries)
    // In real ARIES recovery (Task 54/55), we'll disable automatic replay
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let result = analyzer.analyze().expect("Analysis should succeed");

    // Should find all three transactions
    assert_eq!(
        result.transaction_table.len(),
        3,
        "Should have 3 transactions"
    );
    assert_eq!(result.committed_count, 1, "Should have 1 committed");
    assert_eq!(result.aborted_count, 1, "Should have 1 aborted");
    assert_eq!(result.active_count, 1, "Should have 1 active");

    // Verify each transaction's state
    assert!(
        matches!(
            result.transaction_table.get(&tx1_id).unwrap(),
            TransactionState::Committed
        ),
        "Tx1 should be Committed"
    );

    assert!(
        matches!(
            result.transaction_table.get(&tx2_id).unwrap(),
            TransactionState::Aborted
        ),
        "Tx2 should be Aborted"
    );

    assert!(
        matches!(
            result.transaction_table.get(&tx3_id).unwrap(),
            TransactionState::Active
        ),
        "Tx3 should be Active (partial)"
    );
}

#[test]
fn test_lsn_tracking_during_analysis() {
    // RED: Analysis should track the last LSN processed

    let (epoch_manager, storage, _test_dir) = setup_test_environment("lsn_tracking");

    // Create multiple transactions
    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    for i in 0..5 {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(i, 10.0, 20.0, 30.0);
        tx.create_node(node).expect("Create should succeed");
        tx.commit().expect("Commit should succeed");
    }

    storage.sync_all().expect("Sync should succeed");

    // Analyze WAL
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let result = analyzer.analyze().expect("Analysis should succeed");

    // Last LSN should be > 0 (multiple entries written)
    assert!(
        result.last_lsn > 0,
        "Last LSN should be set after processing entries"
    );

    // Should have found all 5 committed transactions
    assert_eq!(
        result.committed_count, 5,
        "Should have 5 committed transactions"
    );
}

#[test]
fn test_transaction_state_enum_exists() {
    // RED: TransactionState enum should exist with proper variants

    let _state_active = TransactionState::Active;
    let _state_committed = TransactionState::Committed;
    let _state_aborted = TransactionState::Aborted;

    // Should implement Debug
    let state = TransactionState::Active;
    let _debug_str = format!("{:?}", state);
}

#[test]
fn test_concurrent_transactions_interleaved() {
    // RED: Analysis should handle interleaved transaction operations

    let (epoch_manager, storage, _test_dir) = setup_test_environment("interleaved");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Start Tx1
    let mut tx1 = tx_manager.begin_transaction().expect("Begin Tx1");
    let tx1_id = tx1.get_transaction_id();

    // Start Tx2 (interleaved)
    let mut tx2 = tx_manager.begin_transaction().expect("Begin Tx2");
    let tx2_id = tx2.get_transaction_id();

    // Tx1 operation
    tx1.create_node(create_test_node(1, 10.0, 20.0, 30.0))
        .expect("Tx1 create");

    // Tx2 operation
    tx2.create_node(create_test_node(2, 15.0, 25.0, 35.0))
        .expect("Tx2 create");

    // Commit Tx2 first
    tx2.commit().expect("Tx2 commit");

    // Then commit Tx1
    tx1.commit().expect("Tx1 commit");

    storage.sync_all().expect("Sync should succeed");

    // Analyze
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let result = analyzer.analyze().expect("Analysis should succeed");

    // Both should be committed
    assert_eq!(result.committed_count, 2, "Both transactions committed");
    assert!(matches!(
        result.transaction_table.get(&tx1_id).unwrap(),
        TransactionState::Committed
    ));
    assert!(matches!(
        result.transaction_table.get(&tx2_id).unwrap(),
        TransactionState::Committed
    ));
}
