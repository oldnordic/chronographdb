//! Test suite for ARIES Recovery Checkpoint Integration (Task 58)
//!
//! Tests checkpoint-based incremental recovery:
//! - Checkpoint records last LSN in manifest
//! - Recovery uses checkpoint to skip already-applied entries
//! - Recovery after checkpoint with no new WAL entries
//! - Recovery after checkpoint with new WAL entries since checkpoint
//! - Multiple checkpoint cycles
//!
//! Validates that checkpoint integration enables incremental recovery instead of
//! replaying the entire WAL from the beginning.

use geographdb_prototype::concurrency::epoch::EpochManager;
use geographdb_prototype::concurrency::recovery::{RecoveryAnalyzer, RecoveryRedo, RecoveryUndo};
use geographdb_prototype::concurrency::transaction_manager::TransactionManager;
use geographdb_prototype::storage::data_structures::{
    NodeRec, VERSION_COMMITTED, VERSION_UNCOMMITTED,
};
use geographdb_prototype::storage::manager::StorageManager;
use std::path::PathBuf;
use std::sync::Arc;

fn setup_test_environment(test_name: &str) -> (Arc<EpochManager>, Arc<StorageManager>, PathBuf) {
    let test_dir = PathBuf::from(format!("./data/test_checkpoint_{}", test_name));

    // Clean up
    if test_dir.exists() {
        std::fs::remove_dir_all(&test_dir).ok();
    }
    std::fs::create_dir_all(&test_dir).expect("Failed to create test directory");

    let epoch_manager = Arc::new(EpochManager::new());
    // Larger WAL size for checkpoint tests (16KB instead of 4KB)
    let storage = Arc::new(
        StorageManager::open(&test_dir, 4096, 4096, 4096, 16384).expect("Failed to open storage"),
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
fn test_checkpoint_records_lsn() {
    // Verify that checkpoint() records the number of WAL entries processed

    let (epoch_manager, storage, _test_dir) = setup_test_environment("records_lsn");

    // Initially, no checkpoint
    assert_eq!(
        storage.get_checkpoint_lsn(),
        0,
        "Initial checkpoint LSN should be 0"
    );

    // Create and commit a transaction
    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));
    let mut tx = tx_manager
        .begin_transaction()
        .expect("Begin should succeed");
    let node = create_test_node(1, 10.0, 20.0, 30.0);
    tx.create_node(node).expect("Create should succeed");
    tx.commit().expect("Commit should succeed");

    storage.sync_all().expect("Sync should succeed");

    // Check WAL has entries before checkpoint
    let wal_entries = storage.read_wal_entries().expect("Should read WAL");
    let expected_lsn = wal_entries.len() as u64;
    assert!(
        expected_lsn > 0,
        "WAL should have entries before checkpoint"
    );

    // Run checkpoint
    storage.checkpoint().expect("Checkpoint should succeed");

    // Verify checkpoint LSN was recorded
    let checkpoint_lsn = storage.get_checkpoint_lsn();
    assert_eq!(
        checkpoint_lsn, expected_lsn,
        "Checkpoint LSN should match WAL entry count"
    );

    // Verify WAL was cleared after checkpoint
    let wal_after = storage.read_wal_entries().expect("Should read WAL");
    assert_eq!(wal_after.len(), 0, "WAL should be empty after checkpoint");
}

#[test]
fn test_recovery_after_checkpoint_empty_wal() {
    // Recovery after checkpoint with no new transactions
    // Should recognize checkpoint and skip WAL replay

    let (epoch_manager, storage, _test_dir) = setup_test_environment("empty_wal");

    // Create and commit transaction
    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));
    let mut tx = tx_manager
        .begin_transaction()
        .expect("Begin should succeed");
    let node = create_test_node(1, 10.0, 20.0, 30.0);
    tx.create_node(node).expect("Create should succeed");
    tx.commit().expect("Commit should succeed");

    storage.sync_all().expect("Sync should succeed");

    // Checkpoint
    storage.checkpoint().expect("Checkpoint should succeed");

    let checkpoint_lsn = storage.get_checkpoint_lsn();
    assert!(checkpoint_lsn > 0, "Checkpoint LSN should be set");

    // Run recovery (should find empty WAL)
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // No transactions to recover (WAL is empty)
    assert_eq!(
        analysis.committed_count, 0,
        "No committed transactions in empty WAL"
    );
    assert_eq!(
        analysis.active_count, 0,
        "No active transactions in empty WAL"
    );
    assert_eq!(
        analysis.aborted_count, 0,
        "No aborted transactions in empty WAL"
    );

    // last_lsn should reflect checkpoint
    assert_eq!(
        analysis.last_lsn, checkpoint_lsn,
        "Last LSN should be checkpoint LSN"
    );

    // Node should still exist (applied during checkpoint)
    let node = storage.get_node_record(1).expect("Node should exist");
    assert_eq!(
        node.visibility, VERSION_COMMITTED,
        "Node should be committed"
    );
}

#[test]
fn test_recovery_after_checkpoint_with_new_entries() {
    // Recovery after checkpoint with new WAL entries
    // Should process only new entries since checkpoint

    let (epoch_manager, storage, _test_dir) = setup_test_environment("new_entries");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Transaction 1: Before checkpoint
    {
        let mut tx = tx_manager.begin_transaction().expect("Begin Tx1");
        let node = create_test_node(1, 10.0, 20.0, 30.0);
        tx.create_node(node).expect("Tx1 create");
        tx.commit().expect("Tx1 commit");
    }

    storage.sync_all().expect("Sync should succeed");

    // Checkpoint
    storage.checkpoint().expect("Checkpoint should succeed");
    let checkpoint_lsn = storage.get_checkpoint_lsn();
    assert!(checkpoint_lsn > 0, "Checkpoint LSN should be set");

    // Transaction 2: After checkpoint
    {
        let mut tx = tx_manager.begin_transaction().expect("Begin Tx2");
        let node = create_test_node(2, 15.0, 25.0, 35.0);
        tx.create_node(node).expect("Tx2 create");
        tx.commit().expect("Tx2 commit");
    }

    storage.sync_all().expect("Sync should succeed");

    // Run recovery
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    // Should find Tx2 in WAL (Tx1 already applied via checkpoint)
    assert_eq!(
        analysis.committed_count, 1,
        "Should find 1 committed transaction (Tx2)"
    );

    // last_lsn should be checkpoint_lsn + new entries
    assert!(
        analysis.last_lsn > checkpoint_lsn,
        "Last LSN should include new entries"
    );

    // Redo should process Tx2
    let redo = RecoveryRedo::new(Arc::clone(&storage));
    redo.perform_redo(&analysis).expect("Redo should succeed");

    // Both nodes should exist
    assert!(
        storage.get_node_record(1).is_ok(),
        "Node 1 should exist (from checkpoint)"
    );
    assert!(
        storage.get_node_record(2).is_ok(),
        "Node 2 should exist (from new WAL)"
    );
}

#[test]
fn test_analyze_from_checkpoint_validation() {
    // Test analyze_from_checkpoint() with LSN validation

    let (epoch_manager, storage, _test_dir) = setup_test_environment("checkpoint_validation");

    // Create transaction and checkpoint
    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));
    let mut tx = tx_manager
        .begin_transaction()
        .expect("Begin should succeed");
    let node = create_test_node(1, 10.0, 20.0, 30.0);
    tx.create_node(node).expect("Create should succeed");
    tx.commit().expect("Commit should succeed");

    storage.sync_all().expect("Sync should succeed");
    storage.checkpoint().expect("Checkpoint should succeed");

    let checkpoint_lsn = storage.get_checkpoint_lsn();

    // Test with correct checkpoint LSN
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer
        .analyze_from_checkpoint(checkpoint_lsn)
        .expect("Should succeed with correct checkpoint LSN");

    assert_eq!(
        analysis.last_lsn, checkpoint_lsn,
        "Should use checkpoint LSN"
    );

    // Test with incorrect checkpoint LSN (should still work but log warning)
    let analysis2 = analyzer
        .analyze_from_checkpoint(checkpoint_lsn + 100)
        .expect("Should succeed even with mismatched LSN");

    assert_eq!(
        analysis2.last_lsn, checkpoint_lsn,
        "Should use actual checkpoint LSN"
    );
}

#[test]
fn test_multiple_checkpoint_cycles() {
    // Multiple checkpoint cycles should correctly track LSN

    let (epoch_manager, storage, _test_dir) = setup_test_environment("multiple_checkpoints");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Cycle 1: Transaction + Checkpoint
    {
        let mut tx = tx_manager.begin_transaction().expect("Begin Tx1");
        tx.create_node(create_test_node(1, 10.0, 20.0, 30.0))
            .expect("Tx1 create");
        tx.commit().expect("Tx1 commit");
    }
    storage.sync_all().expect("Sync 1");
    storage.checkpoint().expect("Checkpoint 1");
    let checkpoint_lsn_1 = storage.get_checkpoint_lsn();
    assert!(checkpoint_lsn_1 > 0, "First checkpoint should set LSN");

    // Cycle 2: Transaction + Checkpoint
    {
        let mut tx = tx_manager.begin_transaction().expect("Begin Tx2");
        tx.create_node(create_test_node(2, 15.0, 25.0, 35.0))
            .expect("Tx2 create");
        tx.commit().expect("Tx2 commit");
    }
    storage.sync_all().expect("Sync 2");
    storage.checkpoint().expect("Checkpoint 2");
    let checkpoint_lsn_2 = storage.get_checkpoint_lsn();
    assert!(
        checkpoint_lsn_2 > checkpoint_lsn_1,
        "Second checkpoint LSN should be higher"
    );

    // Cycle 3: Transaction + Checkpoint
    {
        let mut tx = tx_manager.begin_transaction().expect("Begin Tx3");
        tx.create_node(create_test_node(3, 20.0, 30.0, 40.0))
            .expect("Tx3 create");
        tx.commit().expect("Tx3 commit");
    }
    storage.sync_all().expect("Sync 3");
    storage.checkpoint().expect("Checkpoint 3");
    let checkpoint_lsn_3 = storage.get_checkpoint_lsn();
    assert!(
        checkpoint_lsn_3 > checkpoint_lsn_2,
        "Third checkpoint LSN should be highest"
    );

    // Recovery should find empty WAL (all checkpointed)
    let analyzer = RecoveryAnalyzer::new(Arc::clone(&storage));
    let analysis = analyzer.analyze().expect("Analysis should succeed");

    assert_eq!(
        analysis.committed_count, 0,
        "No transactions in WAL after checkpoints"
    );
    assert_eq!(
        analysis.last_lsn, checkpoint_lsn_3,
        "Should use latest checkpoint LSN"
    );

    // All nodes should exist
    assert!(storage.get_node_record(1).is_ok(), "Node 1 should exist");
    assert!(storage.get_node_record(2).is_ok(), "Node 2 should exist");
    assert!(storage.get_node_record(3).is_ok(), "Node 3 should exist");
}

#[test]
fn test_checkpoint_lsn_increments_correctly() {
    // Verify checkpoint LSN increments by the correct amount

    let (epoch_manager, storage, _test_dir) = setup_test_environment("lsn_increments");

    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Create 3 transactions
    for i in 1..=3 {
        let mut tx = tx_manager.begin_transaction().expect("Begin");
        tx.create_node(create_test_node(i, 10.0 * i as f32, 20.0, 30.0))
            .expect("Create");
        tx.commit().expect("Commit");
    }

    storage.sync_all().expect("Sync");

    // Count WAL entries before checkpoint
    let wal_entries_before = storage.read_wal_entries().expect("Read WAL");
    let expected_increment = wal_entries_before.len() as u64;

    // Checkpoint
    storage.checkpoint().expect("Checkpoint");
    let checkpoint_lsn = storage.get_checkpoint_lsn();

    assert_eq!(
        checkpoint_lsn, expected_increment,
        "Checkpoint LSN should equal WAL entry count"
    );

    // Add more transactions
    for i in 4..=6 {
        let mut tx = tx_manager.begin_transaction().expect("Begin");
        tx.create_node(create_test_node(i, 10.0 * i as f32, 20.0, 30.0))
            .expect("Create");
        tx.commit().expect("Commit");
    }

    storage.sync_all().expect("Sync");
    let wal_entries_after = storage.read_wal_entries().expect("Read WAL");
    let new_entries_count = wal_entries_after.len() as u64;

    // Second checkpoint
    storage.checkpoint().expect("Checkpoint 2");
    let checkpoint_lsn_2 = storage.get_checkpoint_lsn();

    assert_eq!(
        checkpoint_lsn_2,
        checkpoint_lsn + new_entries_count,
        "Second checkpoint LSN should increment by new entry count"
    );
}
