//! Test suite for LSTS-MVCC Transaction API (Task 42)
//!
//! Tests the transaction-aware methods for Log-Structured Temporal Slices:
//! - create_version_uncommitted(): Create invisible log operations
//! - publish(): Make log operations visible atomically
//! - rollback(): Remove uncommitted log operations
//! - gc_aborted_versions(): Garbage collect aborted operations
//!
//! LSTS uses log-structured storage with temporal slices, unlike:
//! - Tuple-MVCC (record-level), A+D-MVCC (delta-level), or RCU-SI (generation-level)

use geographdb_prototype::acceleration::lsts_mvcc::TemporalSliceManager;
use geographdb_prototype::concurrency::epoch::EpochManager;
use geographdb_prototype::spatial::octree::BoundingBox;
use geographdb_prototype::storage::data_structures::NodeRec;
use glam::Vec3;
use std::sync::Arc;

// Visibility constants
const VERSION_UNCOMMITTED: u8 = 0;
const VERSION_COMMITTED: u8 = 1;
const _VERSION_ABORTED: u8 = 2;

fn setup_lsts() -> (Arc<EpochManager>, TemporalSliceManager) {
    let epoch_manager = Arc::new(EpochManager::new());
    let world_bounds =
        BoundingBox::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1000.0, 1000.0, 1000.0));
    let lsts = TemporalSliceManager::new(
        1000, // slice_threshold_epochs
        world_bounds,
        Arc::clone(&epoch_manager),
    );
    (epoch_manager, lsts)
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
fn test_create_uncommitted_log_operation() {
    // RED: This test will fail because create_version_uncommitted() doesn't exist yet

    let (epoch_manager, lsts) = setup_lsts();

    // Create committed node first
    let committed_node = create_test_node(1, 10.0, 20.0, 30.0, 1, VERSION_COMMITTED);
    let epoch1 = epoch_manager.next_timestamp();
    lsts.write_node(1, committed_node, epoch1)
        .expect("Write should succeed");

    // Create uncommitted node (different ID to avoid conflict)
    let uncommitted_node = create_test_node(2, 15.0, 25.0, 35.0, 42, VERSION_UNCOMMITTED);
    let result = lsts.create_version_uncommitted(uncommitted_node, epoch1);
    assert!(result.is_ok(), "create_version_uncommitted should succeed");

    // Verify uncommitted operation exists but is invisible
    let node = lsts.read_node(2, epoch_manager.next_timestamp());
    assert!(node.is_none(), "Uncommitted node should be invisible");
}

#[test]
fn test_uncommitted_invisible_to_historical_queries() {
    // RED: Historical queries need to skip uncommitted operations

    let (epoch_manager, lsts) = setup_lsts();

    // Create committed nodes at different epochs
    for i in 1..=3 {
        let node = create_test_node(i, 10.0 * i as f32, 20.0, 30.0, i, VERSION_COMMITTED);
        let epoch = epoch_manager.next_timestamp();
        lsts.write_node(i, node, epoch)
            .expect("Write should succeed");
    }

    // Create uncommitted node
    let uncommitted_node = create_test_node(4, 40.0, 20.0, 30.0, 100, VERSION_UNCOMMITTED);
    lsts.create_version_uncommitted(uncommitted_node, epoch_manager.next_timestamp())
        .expect("Create should succeed");

    // Historical query should only see committed nodes (3, not 4)
    let start_epoch = epoch_manager.next_timestamp();
    let end_epoch = epoch_manager.next_timestamp();
    let nodes = lsts.query_temporal_range(start_epoch, end_epoch);

    assert_eq!(
        nodes.len(),
        3,
        "Should only see 3 committed nodes, not uncommitted"
    );
}

#[test]
fn test_publish_makes_operations_visible() {
    // RED: publish() method doesn't exist yet

    let (epoch_manager, lsts) = setup_lsts();

    // Create uncommitted node
    let uncommitted_node = create_test_node(1, 10.0, 20.0, 30.0, 42, VERSION_UNCOMMITTED);
    let epoch = epoch_manager.next_timestamp();
    lsts.create_version_uncommitted(uncommitted_node, epoch)
        .expect("Create should succeed");

    // Verify invisible before publish
    let node_before = lsts.read_node(1, epoch_manager.next_timestamp());
    assert!(node_before.is_none(), "Should be invisible before publish");

    // Publish transaction 42
    let result = lsts.publish(42);
    assert!(result.is_ok(), "publish should succeed");

    // Verify visible after publish
    let node_after = lsts.read_node(1, epoch_manager.next_timestamp());
    assert!(node_after.is_some(), "Should be visible after publish");

    let node = node_after.unwrap();
    assert_eq!(
        node.visibility, VERSION_COMMITTED,
        "Should be committed after publish"
    );
    assert_eq!(node.tx_id, 42, "Transaction ID should be preserved");
}

#[test]
fn test_rollback_marks_operations_aborted() {
    // RED: rollback() method doesn't exist yet

    let (epoch_manager, lsts) = setup_lsts();

    // Create uncommitted node
    let uncommitted_node = create_test_node(1, 10.0, 20.0, 30.0, 42, VERSION_UNCOMMITTED);
    lsts.create_version_uncommitted(uncommitted_node, epoch_manager.next_timestamp())
        .expect("Create should succeed");

    // Rollback transaction 42
    let result = lsts.rollback(42);
    assert!(result.is_ok(), "rollback should succeed");

    // Aborted operation should remain invisible
    let node = lsts.read_node(1, epoch_manager.next_timestamp());
    assert!(node.is_none(), "Aborted operation should be invisible");
}

#[test]
fn test_gc_aborted_operations() {
    // RED: gc_aborted_versions() doesn't exist yet

    let (epoch_manager, lsts) = setup_lsts();

    // Create and rollback multiple operations
    for i in 1..=5 {
        let node = create_test_node(i, 10.0 * i as f32, 20.0, 30.0, 100 + i, VERSION_UNCOMMITTED);
        lsts.create_version_uncommitted(node, epoch_manager.next_timestamp())
            .expect("Create should succeed");
        lsts.rollback(100 + i).expect("Rollback should succeed");
    }

    // Run GC
    let gc_stats = lsts.gc_aborted_versions().expect("GC should succeed");

    // Verify GC collected aborted operations
    assert_eq!(
        gc_stats.versions_collected, 5,
        "Should collect 5 aborted operations"
    );
    assert!(gc_stats.bytes_reclaimed > 0, "Should reclaim bytes");

    // Verify operations are gone
    for i in 1..=5 {
        let node = lsts.read_node(i, epoch_manager.next_timestamp());
        assert!(node.is_none(), "Aborted operations should be removed");
    }
}

#[test]
fn test_publish_atomicity_multiple_operations() {
    // RED: Publish needs to be atomic across multiple log operations

    let (epoch_manager, lsts) = setup_lsts();

    // Create multiple uncommitted operations with same tx_id
    for i in 1..=10 {
        let node = create_test_node(i, 10.0 * i as f32, 20.0, 30.0, 42, VERSION_UNCOMMITTED);
        lsts.create_version_uncommitted(node, epoch_manager.next_timestamp())
            .expect("Create should succeed");
    }

    // Publish all operations atomically
    lsts.publish(42).expect("Publish should succeed");

    // All operations should be visible
    for i in 1..=10 {
        let node = lsts.read_node(i, epoch_manager.next_timestamp());
        assert!(
            node.is_some(),
            "All operations should be visible after atomic publish"
        );
        assert_eq!(
            node.unwrap().visibility,
            VERSION_COMMITTED,
            "All should be committed"
        );
    }
}

#[test]
fn test_temporal_slice_with_transactions() {
    // Verify that transactions work correctly across temporal slices

    let (epoch_manager, lsts) = setup_lsts();

    // Create nodes in different temporal slices
    let epoch1 = epoch_manager.next_timestamp();
    let node1 = create_test_node(1, 10.0, 20.0, 30.0, 1, VERSION_COMMITTED);
    lsts.write_node(1, node1, epoch1)
        .expect("Write should succeed");

    // Advance many epochs to force new slice
    for _ in 0..1010 {
        epoch_manager.next_timestamp();
    }

    let epoch2 = epoch_manager.next_timestamp();
    let node2 = create_test_node(2, 15.0, 25.0, 35.0, 2, VERSION_COMMITTED);
    lsts.write_node(2, node2, epoch2)
        .expect("Write should succeed");

    // Create uncommitted in second slice
    let uncommitted = create_test_node(3, 20.0, 30.0, 40.0, 100, VERSION_UNCOMMITTED);
    lsts.create_version_uncommitted(uncommitted, epoch2)
        .expect("Create should succeed");

    // Query should see committed nodes from both slices, not uncommitted
    let nodes = lsts.query_temporal_range(epoch1, epoch_manager.next_timestamp());
    assert_eq!(nodes.len(), 2, "Should see 2 committed nodes across slices");

    // Publish the uncommitted operation
    lsts.publish(100).expect("Publish should succeed");

    // Now should see all 3 nodes
    let nodes_after = lsts.query_temporal_range(epoch1, epoch_manager.next_timestamp());
    assert_eq!(nodes_after.len(), 3, "Should see all 3 nodes after publish");
}
