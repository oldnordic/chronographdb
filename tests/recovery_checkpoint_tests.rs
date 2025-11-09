//! Comprehensive recovery and checkpoint tests.
//!
//! These tests verify that the storage layer can correctly recover from
//! crashes and checkpoints work as expected.

use geographdb_prototype::storage::data_structures::{
    EdgeRec, NodeRec, WalEntry, WAL_ENTRY_EDGE_CREATE, WAL_ENTRY_NODE_CREATE,
};
use geographdb_prototype::storage::manager::StorageManager;
use std::path::PathBuf;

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
        tx_id: 0,         // Added for Task 38
        visibility: 1,    // VERSION_COMMITTED
        _padding: [0; 7], // Added for alignment
    }
}

#[test]
fn test_checkpoint_basic() {
    let path = PathBuf::from("/tmp/test_checkpoint_basic");
    let _ = std::fs::remove_dir_all(&path);

    let storage = StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap();

    // Write some nodes
    storage
        .write_node_at(&create_test_node(1, 1.0, 2.0, 3.0))
        .unwrap();
    storage
        .write_node_at(&create_test_node(2, 4.0, 5.0, 6.0))
        .unwrap();

    // Checkpoint should succeed
    assert!(storage.checkpoint().is_ok());

    // Data should still be readable
    let node1 = storage.get_node_record(1).unwrap();
    assert!((node1.x - 1.0).abs() < f32::EPSILON);
}

#[test]
fn test_recovery_after_crash_with_wal() {
    let path = PathBuf::from("/tmp/test_recovery_crash_wal");
    let _ = std::fs::remove_dir_all(&path);

    // Initial session - write data
    {
        let storage = StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap();

        let wal_entry = WalEntry {
            timestamp: 1,
            node_id: 1,
            edge_dst: 0,
            x: 10.0,
            y: 20.0,
            z: 30.0,
            edge_w: 0.0,
            entry_type: WAL_ENTRY_NODE_CREATE,
            _padding: [0; 7],
            tx_id: 0, // Added for Task 38 - auto-commit mode
            lsn: 0,   // Added for Task 38
        };

        storage.append_wal_entry(&wal_entry).unwrap();
        storage.sync_all().unwrap();

        // Simulate crash - drop without checkpoint
    }

    // Recovery session - data should be recovered from WAL
    {
        let storage = StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap();

        // WAL should have been replayed automatically
        let node = storage.get_node_record(1).unwrap();
        assert!((node.x - 10.0).abs() < f32::EPSILON);
        assert!((node.y - 20.0).abs() < f32::EPSILON);
        assert!((node.z - 30.0).abs() < f32::EPSILON);
    }
}

#[test]
fn test_checkpoint_then_recovery() {
    let path = PathBuf::from("/tmp/test_checkpoint_recovery");
    let _ = std::fs::remove_dir_all(&path);

    // Write data and checkpoint
    {
        let storage = StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap();

        storage
            .write_node_at(&create_test_node(1, 1.0, 2.0, 3.0))
            .unwrap();
        storage
            .write_node_at(&create_test_node(2, 4.0, 5.0, 6.0))
            .unwrap();
        storage
            .write_node_at(&create_test_node(3, 7.0, 8.0, 9.0))
            .unwrap();

        storage.checkpoint().unwrap();
        storage.sync_all().unwrap();
    }

    // Reopen - should recover from checkpoint
    {
        let storage = StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap();

        let node1 = storage.get_node_record(1).unwrap();
        let node2 = storage.get_node_record(2).unwrap();
        let node3 = storage.get_node_record(3).unwrap();

        assert_eq!(node1.id, 1);
        assert_eq!(node2.id, 2);
        assert_eq!(node3.id, 3);
    }
}

#[test]
fn test_multiple_checkpoints() {
    let path = PathBuf::from("/tmp/test_multiple_checkpoints");
    let _ = std::fs::remove_dir_all(&path);

    let storage = StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap();

    // First checkpoint
    storage
        .write_node_at(&create_test_node(1, 1.0, 2.0, 3.0))
        .unwrap();
    storage.checkpoint().unwrap();

    // Second checkpoint
    storage
        .write_node_at(&create_test_node(2, 4.0, 5.0, 6.0))
        .unwrap();
    storage.checkpoint().unwrap();

    // Third checkpoint
    storage
        .write_node_at(&create_test_node(3, 7.0, 8.0, 9.0))
        .unwrap();
    storage.checkpoint().unwrap();

    // All data should be present
    assert!(storage.get_node_record(1).is_ok());
    assert!(storage.get_node_record(2).is_ok());
    assert!(storage.get_node_record(3).is_ok());
}

#[test]
fn test_recovery_with_edges() {
    let path = PathBuf::from("/tmp/test_recovery_edges");
    let _ = std::fs::remove_dir_all(&path);

    {
        let storage = StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap();

        // Write node via WAL
        let node_wal = WalEntry {
            timestamp: 1,
            node_id: 0,
            edge_dst: 0,
            x: 1.0,
            y: 2.0,
            z: 3.0,
            edge_w: 0.0,
            entry_type: WAL_ENTRY_NODE_CREATE,
            _padding: [0; 7],
            tx_id: 0, // Added for Task 38 - auto-commit mode
            lsn: 0,   // Added for Task 38
        };
        storage.append_wal_entry(&node_wal).unwrap();

        // Write edge via WAL
        let edge_wal = WalEntry {
            timestamp: 2,
            node_id: 0,
            edge_dst: 1,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            edge_w: 2.5,
            entry_type: WAL_ENTRY_EDGE_CREATE,
            _padding: [0; 7],
            tx_id: 0, // Added for Task 38 - auto-commit mode
            lsn: 0,   // Added for Task 38
        };
        storage.append_wal_entry(&edge_wal).unwrap();

        storage.sync_all().unwrap();
    }

    // Reopen and verify recovery
    {
        let storage = StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap();

        let node = storage.get_node_record(0).unwrap();
        assert!((node.x - 1.0).abs() < f32::EPSILON);

        let edge = storage.read_edge_raw(0).unwrap();
        assert_eq!(edge.dst, 1);
        assert!((edge.w - 2.5).abs() < f32::EPSILON);
    }
}

#[test]
fn test_checkpoint_clears_wal() {
    let path = PathBuf::from("/tmp/test_checkpoint_clears_wal");
    let _ = std::fs::remove_dir_all(&path);

    let storage = StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap();

    // Write data
    storage
        .write_node_at(&create_test_node(1, 1.0, 2.0, 3.0))
        .unwrap();

    // Checkpoint should clear WAL (by replaying it)
    storage.checkpoint().unwrap();

    // Further writes should still work
    storage
        .write_node_at(&create_test_node(2, 4.0, 5.0, 6.0))
        .unwrap();

    assert!(storage.get_node_record(1).is_ok());
    assert!(storage.get_node_record(2).is_ok());
}

#[test]
fn test_large_checkpoint() {
    let path = PathBuf::from("/tmp/test_large_checkpoint");
    let _ = std::fs::remove_dir_all(&path);

    let storage = StorageManager::open(&path, 8192, 8192, 8192, 8192).unwrap();

    // Write many nodes
    for i in 0..100 {
        storage
            .write_node_at(&create_test_node(
                i,
                i as f32,
                i as f32 * 2.0,
                i as f32 * 3.0,
            ))
            .unwrap();
    }

    // Checkpoint large dataset
    assert!(storage.checkpoint().is_ok());

    // Verify all nodes are present
    for i in 0..100 {
        assert!(storage.get_node_record(i).is_ok());
    }
}

#[test]
fn test_recovery_partial_wal() {
    let path = PathBuf::from("/tmp/test_recovery_partial");
    let _ = std::fs::remove_dir_all(&path);

    {
        let storage = StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap();

        // Write first entry
        let wal1 = WalEntry {
            timestamp: 1,
            node_id: 0,
            edge_dst: 0,
            x: 1.0,
            y: 2.0,
            z: 3.0,
            edge_w: 0.0,
            entry_type: WAL_ENTRY_NODE_CREATE,
            _padding: [0; 7],
            tx_id: 0, // Added for Task 38 - auto-commit mode
            lsn: 0,   // Added for Task 38
        };
        storage.append_wal_entry(&wal1).unwrap();
        storage.sync_all().unwrap();

        // Write second entry
        let wal2 = WalEntry {
            timestamp: 2,
            node_id: 1,
            edge_dst: 0,
            x: 4.0,
            y: 5.0,
            z: 6.0,
            edge_w: 0.0,
            entry_type: WAL_ENTRY_NODE_CREATE,
            _padding: [0; 7],
            tx_id: 0, // Added for Task 38 - auto-commit mode
            lsn: 0,   // Added for Task 38
        };
        storage.append_wal_entry(&wal2).unwrap();
        storage.sync_all().unwrap();

        // Simulate crash
    }

    // Reopen - both entries should be replayed
    {
        let storage = StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap();

        let node0 = storage.get_node_record(0).unwrap();
        let node1 = storage.get_node_record(1).unwrap();

        assert_eq!(node0.id, 0);
        assert_eq!(node1.id, 1);
    }
}

#[test]
fn test_checkpoint_idempotent() {
    let path = PathBuf::from("/tmp/test_checkpoint_idempotent");
    let _ = std::fs::remove_dir_all(&path);

    let storage = StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap();

    storage
        .write_node_at(&create_test_node(1, 1.0, 2.0, 3.0))
        .unwrap();

    // Multiple checkpoints should be idempotent
    storage.checkpoint().unwrap();
    storage.checkpoint().unwrap();
    storage.checkpoint().unwrap();

    // Data should still be correct
    let node = storage.get_node_record(1).unwrap();
    assert_eq!(node.id, 1);
}

#[test]
fn test_recovery_empty_database() {
    let path = PathBuf::from("/tmp/test_recovery_empty");
    let _ = std::fs::remove_dir_all(&path);

    // Open and close immediately
    {
        let _storage = StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap();
    }

    // Reopen empty database
    {
        let storage = StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap();

        // Should be able to write after recovery
        storage
            .write_node_at(&create_test_node(1, 1.0, 2.0, 3.0))
            .unwrap();

        assert!(storage.get_node_record(1).is_ok());
    }
}

#[test]
fn test_sync_ensures_durability() {
    let path = PathBuf::from("/tmp/test_sync_durability");
    let _ = std::fs::remove_dir_all(&path);

    {
        let storage = StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap();

        storage
            .write_node_at(&create_test_node(1, 1.0, 2.0, 3.0))
            .unwrap();

        // Sync should ensure durability
        storage.sync_all().unwrap();
    }

    // After crash, data should be present
    {
        let storage = StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap();
        assert!(storage.get_node_record(1).is_ok());
    }
}
