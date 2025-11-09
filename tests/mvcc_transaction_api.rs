//! Test suite for MVCC Coordinator Transaction API (Task 39)
//!
//! Tests the transaction-aware methods for Tuple-MVCC:
//! - create_version_uncommitted(): Create invisible versions
//! - publish(): Make versions visible atomically
//! - rollback(): Remove uncommitted versions
//! - gc_aborted_versions(): Garbage collect aborted versions
//! - Snapshot isolation updates to skip uncommitted/aborted versions

use geographdb_prototype::concurrency::epoch::EpochManager;
use geographdb_prototype::mvcc::coordinator::{ModeCoordinator, TupleMvccCoordinator};
use geographdb_prototype::storage::data_structures::{
    NodeRec, VERSION_ABORTED, VERSION_COMMITTED, VERSION_UNCOMMITTED,
};
use geographdb_prototype::storage::manager::StorageManager;
use std::path::PathBuf;
use std::sync::Arc;

fn setup_test_storage(test_name: &str) -> Arc<StorageManager> {
    let base_path = PathBuf::from(format!("./data/test_mvcc_tx_api_{}", test_name));
    std::env::set_var("GEODB_BASE_PATH", base_path.to_str().unwrap());
    std::env::set_var("GEODB_RESET", "1");

    Arc::new(
        StorageManager::open(&base_path, 4096, 4096, 4096, 4096).expect("Failed to open storage"),
    )
}

fn create_test_node(id: u64, x: f32, y: f32, z: f32, tx_id: u64, visibility: u8) -> NodeRec {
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
        tx_id,
        visibility,
        _padding: [0; 7],
    }
}

#[test]
fn test_create_version_uncommitted() {
    // RED: This test will fail because create_version_uncommitted() doesn't exist yet

    let storage = setup_test_storage("create_uncommitted");
    let coordinator = TupleMvccCoordinator::new(Arc::clone(&storage));

    // Create an uncommitted version
    let node = create_test_node(1, 10.0, 20.0, 30.0, 42, VERSION_UNCOMMITTED);
    let result = coordinator.create_version_uncommitted(node);

    assert!(result.is_ok(), "create_version_uncommitted should succeed");

    // Verify node was written to storage with uncommitted visibility
    let stored_node = storage
        .get_node_record(1)
        .expect("Node should exist in storage");
    assert_eq!(stored_node.tx_id, 42, "Transaction ID should be preserved");
    assert_eq!(
        stored_node.visibility, VERSION_UNCOMMITTED,
        "Visibility should be UNCOMMITTED"
    );
    assert_eq!(stored_node.x, 10.0, "Position should be preserved");
}

#[test]
fn test_uncommitted_invisible_to_snapshots() {
    // RED: This test will fail because snapshot visibility checking doesn't skip uncommitted versions

    let storage = setup_test_storage("uncommitted_invisible");
    let epoch_manager = Arc::new(EpochManager::new());
    let coordinator = TupleMvccCoordinator::new(Arc::clone(&storage));

    // Create an uncommitted version
    let uncommitted_node = create_test_node(1, 10.0, 20.0, 30.0, 42, VERSION_UNCOMMITTED);
    coordinator
        .create_version_uncommitted(uncommitted_node)
        .expect("Create should succeed");

    // Take a snapshot
    let snapshot = coordinator
        .begin_snapshot(epoch_manager.next_timestamp())
        .expect("Snapshot creation should succeed");

    // Uncommitted version should be INVISIBLE
    let read_result = snapshot.read_node(1).expect("Read should not error");
    assert!(
        read_result.is_none(),
        "Uncommitted version should be invisible to snapshot"
    );
}

#[test]
fn test_publish_makes_version_visible() {
    // RED: This test will fail because publish() doesn't exist yet

    let storage = setup_test_storage("publish_visible");
    let epoch_manager = Arc::new(EpochManager::new());
    let coordinator = TupleMvccCoordinator::new(Arc::clone(&storage));

    // Create an uncommitted version
    let uncommitted_node = create_test_node(1, 10.0, 20.0, 30.0, 42, VERSION_UNCOMMITTED);
    coordinator
        .create_version_uncommitted(uncommitted_node)
        .expect("Create should succeed");

    // Verify invisible before publish
    let snapshot_before = coordinator
        .begin_snapshot(epoch_manager.next_timestamp())
        .expect("Snapshot should succeed");
    assert!(
        snapshot_before.read_node(1).unwrap().is_none(),
        "Should be invisible before publish"
    );

    // Publish the version (tx_id 42)
    let result = coordinator.publish(42);
    assert!(result.is_ok(), "publish should succeed");

    // Verify visible after publish
    let snapshot_after = coordinator
        .begin_snapshot(epoch_manager.next_timestamp())
        .expect("Snapshot should succeed");
    let read_result = snapshot_after.read_node(1).expect("Read should not error");
    assert!(read_result.is_some(), "Published version should be visible");

    let node = read_result.unwrap();
    assert_eq!(
        node.visibility, VERSION_COMMITTED,
        "Visibility should be COMMITTED after publish"
    );
    assert_eq!(node.tx_id, 42, "Transaction ID should be preserved");
}

#[test]
fn test_rollback_makes_version_aborted() {
    // RED: This test will fail because rollback() doesn't exist yet

    let storage = setup_test_storage("rollback_aborted");
    let epoch_manager = Arc::new(EpochManager::new());
    let coordinator = TupleMvccCoordinator::new(Arc::clone(&storage));

    // Create an uncommitted version
    let uncommitted_node = create_test_node(1, 10.0, 20.0, 30.0, 42, VERSION_UNCOMMITTED);
    coordinator
        .create_version_uncommitted(uncommitted_node)
        .expect("Create should succeed");

    // Rollback the version (tx_id 42)
    let result = coordinator.rollback(42);
    assert!(result.is_ok(), "rollback should succeed");

    // Verify version is marked as aborted
    let stored_node = storage.get_node_record(1).expect("Node should exist");
    assert_eq!(
        stored_node.visibility, VERSION_ABORTED,
        "Visibility should be ABORTED after rollback"
    );
    assert_eq!(stored_node.tx_id, 42, "Transaction ID should be preserved");

    // Aborted version should be invisible to snapshots
    let snapshot = coordinator
        .begin_snapshot(epoch_manager.next_timestamp())
        .expect("Snapshot should succeed");
    let read_result = snapshot.read_node(1).expect("Read should not error");
    assert!(read_result.is_none(), "Aborted version should be invisible");
}

#[test]
fn test_gc_aborted_versions() {
    // RED: This test will fail because gc_aborted_versions() doesn't exist yet

    let storage = setup_test_storage("gc_aborted");
    let epoch_manager = Arc::new(EpochManager::new());
    let coordinator = TupleMvccCoordinator::new(Arc::clone(&storage));

    // Create and rollback multiple versions
    for i in 1..=5 {
        let node = create_test_node(i, 10.0 * i as f32, 20.0, 30.0, 100 + i, VERSION_UNCOMMITTED);
        coordinator
            .create_version_uncommitted(node)
            .expect("Create should succeed");
        coordinator
            .rollback(100 + i)
            .expect("Rollback should succeed");
    }

    // Verify nodes are aborted before GC
    for i in 1..=5 {
        let node = storage
            .get_node_record(i)
            .expect("Node should exist before GC");
        assert_eq!(
            node.visibility, VERSION_ABORTED,
            "Node should be marked as aborted"
        );
    }

    // Run garbage collection
    let gc_stats = coordinator
        .gc_aborted_versions()
        .expect("GC should succeed");

    // Verify GC stats
    assert_eq!(
        gc_stats.versions_collected, 5,
        "Should collect 5 aborted versions"
    );
    assert!(gc_stats.bytes_reclaimed > 0, "Should reclaim some bytes");

    // After checkpoint, tombstoned nodes are physically removed from storage
    // So we should NOT be able to read them anymore
    // Verify snapshots cannot see aborted versions (they were already invisible, now they're gone)
    let snapshot = coordinator
        .begin_snapshot(epoch_manager.next_timestamp())
        .expect("Snapshot should succeed");
    for i in 1..=5 {
        let read_result = snapshot.read_node(i).expect("Read should not error");
        assert!(
            read_result.is_none(),
            "Aborted/collected versions should not be visible"
        );
    }
}

#[test]
fn test_multiple_transactions_isolation() {
    // RED: This test will fail because visibility isolation doesn't work yet

    let storage = setup_test_storage("multi_tx_isolation");
    let epoch_manager = Arc::new(EpochManager::new());
    let coordinator = TupleMvccCoordinator::new(Arc::clone(&storage));

    // Transaction 1: Create committed node (node ID 1)
    let committed_node = create_test_node(1, 10.0, 20.0, 30.0, 1, VERSION_COMMITTED);
    coordinator
        .apply_write(1, committed_node, epoch_manager.next_timestamp())
        .expect("Write should succeed");

    // Transaction 2: Create uncommitted node (different node ID to avoid overwrite)
    let uncommitted_node = create_test_node(2, 15.0, 25.0, 35.0, 2, VERSION_UNCOMMITTED);
    coordinator
        .create_version_uncommitted(uncommitted_node)
        .expect("Create should succeed");

    // Snapshot should see only the committed node (ID 1), not the uncommitted one (ID 2)
    let snapshot = coordinator
        .begin_snapshot(epoch_manager.next_timestamp())
        .expect("Snapshot should succeed");

    // Committed node (ID 1) should be visible
    let read_result_1 = snapshot.read_node(1).expect("Read should not error");
    assert!(read_result_1.is_some(), "Should see committed node");
    let node1 = read_result_1.unwrap();
    assert_eq!(node1.tx_id, 1, "Should see transaction 1's committed node");
    assert_eq!(
        node1.visibility, VERSION_COMMITTED,
        "Node 1 should be committed"
    );

    // Uncommitted node (ID 2) should be invisible
    let read_result_2 = snapshot.read_node(2).expect("Read should not error");
    assert!(
        read_result_2.is_none(),
        "Should not see uncommitted node from transaction 2"
    );
}

#[test]
fn test_publish_atomicity() {
    // RED: This test will fail because publish() needs to be atomic

    let storage = setup_test_storage("publish_atomicity");
    let epoch_manager = Arc::new(EpochManager::new());
    let coordinator = TupleMvccCoordinator::new(Arc::clone(&storage));

    // Create multiple uncommitted versions with same tx_id
    for i in 1..=10 {
        let node = create_test_node(i, 10.0 * i as f32, 20.0, 30.0, 42, VERSION_UNCOMMITTED);
        coordinator
            .create_version_uncommitted(node)
            .expect("Create should succeed");
    }

    // Publish all versions with tx_id 42
    coordinator.publish(42).expect("Publish should succeed");

    // All versions should be visible now
    let snapshot = coordinator
        .begin_snapshot(epoch_manager.next_timestamp())
        .expect("Snapshot should succeed");

    for i in 1..=10 {
        let read_result = snapshot.read_node(i).expect("Read should not error");
        assert!(
            read_result.is_some(),
            "All published versions should be visible"
        );
        assert_eq!(
            read_result.unwrap().visibility,
            VERSION_COMMITTED,
            "All should be committed"
        );
    }
}
