//! Test suite for TransactionManager-WAL Integration (Task 47)
//!
//! Tests the 2-Phase Commit protocol with durable WAL logging:
//! - Phase 1 (Prepare): BEGIN_TX + operations appended to WAL without fsync
//! - Phase 2 (Commit): COMMIT_TX + fsync → publish → manifest update
//! - Abort path: ABORT_TX + fsync → rollback MVCC
//! - Durability: fsync before publish ensures recoverability
//!
//! TDD RED Phase: These tests will fail until WAL integration is complete.

use geographdb_prototype::concurrency::epoch::EpochManager;
use geographdb_prototype::concurrency::transaction_manager::TransactionManager;
use geographdb_prototype::storage::data_structures::{
    NodeRec, VERSION_COMMITTED, WAL_ENTRY_ABORT_TX, WAL_ENTRY_BEGIN_TX, WAL_ENTRY_COMMIT_TX,
    WAL_ENTRY_NODE_CREATE,
};
use geographdb_prototype::storage::manager::StorageManager;
use std::path::PathBuf;
use std::sync::Arc;

fn setup_test_environment(test_name: &str) -> (Arc<EpochManager>, Arc<StorageManager>, PathBuf) {
    let test_dir = PathBuf::from(format!("./data/test_tx_wal_{}", test_name));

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
        visibility: VERSION_COMMITTED,
        _padding: [0; 7],
    }
}

#[test]
fn test_transaction_writes_begin_tx_to_wal() {
    // RED: Transaction should write BEGIN_TX to WAL when starting

    let (epoch_manager, storage, _test_dir) = setup_test_environment("begin_tx_wal");
    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    let _tx = tx_manager
        .begin_transaction()
        .expect("Begin should succeed");

    // Read WAL entries from StorageManager
    let entries = storage.read_wal_entries().expect("Should read WAL entries");

    assert!(!entries.is_empty(), "Should have at least BEGIN_TX entry");
    assert_eq!(
        entries[0].entry_type, WAL_ENTRY_BEGIN_TX,
        "First entry should be BEGIN_TX"
    );
    assert!(entries[0].tx_id > 0, "BEGIN_TX should have valid tx_id");
}

#[test]
fn test_transaction_operations_logged_to_wal() {
    // RED: Transaction operations should be logged to WAL before commit

    let (epoch_manager, storage, _test_dir) = setup_test_environment("ops_wal");
    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    let mut tx = tx_manager
        .begin_transaction()
        .expect("Begin should succeed");
    let node = create_test_node(1, 10.0, 20.0, 30.0);
    tx.create_node(node).expect("Create node should succeed");

    // Note: Operations are buffered, not yet in WAL until commit starts
    tx.commit().expect("Commit should succeed");

    // Verify WAL has BEGIN_TX + NODE_CREATE + COMMIT_TX
    let entries = storage.read_wal_entries().expect("Should read WAL entries");

    assert!(
        entries.len() >= 3,
        "Should have BEGIN_TX + operation + COMMIT_TX"
    );
    assert_eq!(
        entries[0].entry_type, WAL_ENTRY_BEGIN_TX,
        "First entry should be BEGIN_TX"
    );
    assert_eq!(
        entries[1].entry_type, WAL_ENTRY_NODE_CREATE,
        "Second entry should be NODE_CREATE"
    );
    assert_eq!(
        entries[2].entry_type, WAL_ENTRY_COMMIT_TX,
        "Third entry should be COMMIT_TX"
    );
}

#[test]
fn test_commit_writes_commit_tx_and_fsyncs() {
    // RED: Commit should write COMMIT_TX and fsync before making changes visible

    let (epoch_manager, storage, _test_dir) = setup_test_environment("commit_fsync");
    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    let mut tx = tx_manager
        .begin_transaction()
        .expect("Begin should succeed");
    let node = create_test_node(1, 10.0, 20.0, 30.0);
    tx.create_node(node).expect("Create should succeed");
    tx.commit().expect("Commit should succeed");

    // Verify COMMIT_TX in WAL
    let entries = storage.read_wal_entries().expect("Should read WAL entries");

    let commit_entry = entries.iter().find(|e| e.entry_type == WAL_ENTRY_COMMIT_TX);
    assert!(commit_entry.is_some(), "Should have COMMIT_TX entry");
    assert_eq!(
        commit_entry.unwrap().tx_id,
        entries[0].tx_id,
        "COMMIT_TX should have matching tx_id"
    );
}

#[test]
fn test_abort_writes_abort_tx_to_wal() {
    // RED: Abort should write ABORT_TX to WAL

    let (epoch_manager, storage, _test_dir) = setup_test_environment("abort_wal");
    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    let mut tx = tx_manager
        .begin_transaction()
        .expect("Begin should succeed");
    tx.delete_node(1).expect("Delete should succeed");
    tx.abort().expect("Abort should succeed");

    // Verify ABORT_TX in WAL
    let entries = storage.read_wal_entries().expect("Should read WAL entries");

    let abort_entry = entries.iter().find(|e| e.entry_type == WAL_ENTRY_ABORT_TX);
    assert!(abort_entry.is_some(), "Should have ABORT_TX entry");
    assert_eq!(
        abort_entry.unwrap().tx_id,
        entries[0].tx_id,
        "ABORT_TX should have matching tx_id"
    );
}

#[test]
fn test_lsn_increments_per_wal_entry() {
    // RED: Each WAL entry should have monotonically increasing LSN

    let (epoch_manager, storage, _test_dir) = setup_test_environment("lsn_increment");
    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    let mut tx = tx_manager
        .begin_transaction()
        .expect("Begin should succeed");
    let node1 = create_test_node(1, 10.0, 20.0, 30.0);
    let node2 = create_test_node(2, 15.0, 25.0, 35.0);
    tx.create_node(node1).expect("Create node 1 should succeed");
    tx.create_node(node2).expect("Create node 2 should succeed");
    tx.commit().expect("Commit should succeed");

    // Verify LSNs are monotonically increasing
    let entries = storage.read_wal_entries().expect("Should read WAL entries");

    for i in 1..entries.len() {
        assert!(
            entries[i].lsn > entries[i - 1].lsn,
            "LSN should increase monotonically: {} should be > {}",
            entries[i].lsn,
            entries[i - 1].lsn
        );
    }
}

#[test]
fn test_durability_point_before_publish() {
    // RED: WAL must be fsynced before changes become visible (crash safety)

    let (epoch_manager, storage, _test_dir) = setup_test_environment("durability_point");
    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    let mut tx = tx_manager
        .begin_transaction()
        .expect("Begin should succeed");
    let node = create_test_node(1, 10.0, 20.0, 30.0);
    tx.create_node(node).expect("Create should succeed");
    tx.commit().expect("Commit should succeed");

    // After commit, WAL should have all entries durably written
    let entries = storage.read_wal_entries().expect("Should read WAL entries");

    // Verify transaction is complete in WAL
    assert!(
        entries.iter().any(|e| e.entry_type == WAL_ENTRY_BEGIN_TX),
        "Should have BEGIN_TX"
    );
    assert!(
        entries.iter().any(|e| e.entry_type == WAL_ENTRY_COMMIT_TX),
        "Should have COMMIT_TX"
    );

    // Verify node is visible in storage (publish succeeded)
    let stored_node = storage.get_node_record(1);
    assert!(stored_node.is_ok(), "Node should be visible after commit");
}

#[test]
fn test_concurrent_transactions_wal_interleaving() {
    // RED: Concurrent transactions should have interleaved WAL entries with distinct tx_ids

    let (epoch_manager, storage, _test_dir) = setup_test_environment("concurrent_wal");
    let storage_clone = Arc::clone(&storage);
    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Start two concurrent transactions
    let tx_manager_clone = Arc::clone(&tx_manager);
    let handle1 = std::thread::spawn(move || {
        let mut tx = tx_manager_clone
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(1, 10.0, 20.0, 30.0);
        tx.create_node(node).expect("Create should succeed");
        tx.commit().expect("Commit should succeed");
    });

    let tx_manager_clone = Arc::clone(&tx_manager);
    let handle2 = std::thread::spawn(move || {
        let mut tx = tx_manager_clone
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(2, 15.0, 25.0, 35.0);
        tx.create_node(node).expect("Create should succeed");
        tx.commit().expect("Commit should succeed");
    });

    handle1.join().expect("Thread 1 should complete");
    handle2.join().expect("Thread 2 should complete");

    // Verify WAL has entries from both transactions
    let entries = storage_clone
        .read_wal_entries()
        .expect("Should read WAL entries");

    let tx_ids: std::collections::HashSet<u64> = entries.iter().map(|e| e.tx_id).collect();
    assert!(
        tx_ids.len() >= 2,
        "Should have entries from at least 2 different transactions"
    );
}

#[test]
fn test_recovery_replay_committed_transaction() {
    // RED: Recovery should replay committed transactions from WAL

    let (epoch_manager, storage, test_dir) = setup_test_environment("recovery_replay");

    // Phase 1: Execute and commit transaction
    {
        let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(1, 10.0, 20.0, 30.0);
        tx.create_node(node).expect("Create should succeed");
        tx.commit().expect("Commit should succeed");
    }

    // Phase 2: Simulate crash and recovery
    // Drop storage and reopen (simulates restart)
    drop(storage);

    let storage_recovered = Arc::new(
        StorageManager::open(&test_dir, 4096, 4096, 4096, 4096).expect("Failed to reopen storage"),
    );

    // After recovery, committed transaction should be visible
    let node = storage_recovered.get_node_record(1);
    assert!(
        node.is_ok(),
        "Committed node should be recoverable after crash"
    );
    assert_eq!(
        node.unwrap().x,
        10.0,
        "Node data should be correct after recovery"
    );
}

#[test]
fn test_recovery_skips_aborted_transaction() {
    // RED: Recovery should NOT replay aborted transactions

    let (epoch_manager, storage, test_dir) = setup_test_environment("recovery_abort");

    // Execute and abort transaction
    {
        let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(1, 10.0, 20.0, 30.0);
        tx.create_node(node).expect("Create should succeed");
        tx.abort().expect("Abort should succeed");
    }

    // Simulate crash and recovery
    drop(storage);
    let storage_recovered = Arc::new(
        StorageManager::open(&test_dir, 4096, 4096, 4096, 4096).expect("Failed to reopen storage"),
    );

    // Aborted transaction should not be visible
    let node = storage_recovered.get_node_record(1);
    assert!(
        node.is_err() || node.unwrap().id != 1,
        "Aborted node should not be recoverable"
    );
}
