//! Test suite for RCU-SI Transaction API (Task 41)
//!
//! Tests the transaction-aware methods for Read-Copy-Update Snapshot Isolation:
//! - create_version_uncommitted(): Create invisible generation
//! - publish(): Make generation visible atomically via RCU swap
//! - rollback(): Mark generation as aborted
//! - gc_aborted_versions(): Garbage collect aborted generations
//!
//! RCU-SI uses generation-based versioning with atomic pointer swaps,
//! unlike Tuple-MVCC (record-level) or A+D-MVCC (delta-level) approaches.

use geographdb_prototype::acceleration::rcu_si::RcusiMvcc;
use geographdb_prototype::concurrency::epoch::EpochManager;
use geographdb_prototype::spatial::octree::{BoundingBox, Octree};
use glam::Vec3;
use std::sync::Arc;

// Visibility constants
const _VERSION_UNCOMMITTED: u8 = 0;
const _VERSION_COMMITTED: u8 = 1;
const _VERSION_ABORTED: u8 = 2;

fn setup_rcu_si() -> (Arc<EpochManager>, RcusiMvcc) {
    let epoch_manager = Arc::new(EpochManager::new());
    let world_bounds =
        BoundingBox::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1000.0, 1000.0, 1000.0));
    let octree = Octree::new(world_bounds);
    let rcu_si = RcusiMvcc::new(octree, Arc::clone(&epoch_manager));
    (epoch_manager, rcu_si)
}

#[test]
fn test_create_uncommitted_generation() {
    // RED: This test will fail because create_version_uncommitted() doesn't exist yet

    let (epoch_manager, mut rcu_si) = setup_rcu_si();

    // Insert some nodes into current generation
    rcu_si
        .insert_node(1, [10.0, 20.0, 30.0])
        .expect("Insert should succeed");
    rcu_si
        .insert_node(2, [15.0, 25.0, 35.0])
        .expect("Insert should succeed");

    // Create uncommitted generation with tx_id 42
    let result = rcu_si.create_version_uncommitted(42);
    assert!(result.is_ok(), "create_version_uncommitted should succeed");

    // Verify generation exists but is uncommitted
    // Snapshots should still see the old committed generation, not the uncommitted one
    let snapshot_epoch = epoch_manager.next_timestamp();
    let nodes = rcu_si.range_query([10.0, 20.0, 30.0], 50.0, snapshot_epoch);

    // Should see 2 nodes from the original committed generation
    assert_eq!(nodes.len(), 2, "Uncommitted generation should be invisible");
}

#[test]
fn test_uncommitted_generation_invisible_to_snapshots() {
    // RED: Visibility checking needs to skip uncommitted generations

    let (epoch_manager, mut rcu_si) = setup_rcu_si();

    // Create committed generation with 2 nodes
    rcu_si
        .insert_node(1, [10.0, 20.0, 30.0])
        .expect("Insert should succeed");
    rcu_si
        .insert_node(2, [15.0, 25.0, 35.0])
        .expect("Insert should succeed");

    // Create uncommitted generation (clone current + add node)
    rcu_si
        .create_version_uncommitted(100)
        .expect("Create should succeed");
    // Manually add node to uncommitted generation (for testing - real code would use transaction context)
    // This is testing internal state, not public API

    // Snapshot should see only the committed generation (2 nodes)
    let snapshot_epoch = epoch_manager.next_timestamp();
    let nodes = rcu_si.range_query([10.0, 20.0, 30.0], 100.0, snapshot_epoch);

    assert_eq!(nodes.len(), 2, "Should only see committed generation nodes");
}

#[test]
fn test_publish_makes_generation_visible() {
    // RED: publish() method doesn't exist yet

    let (epoch_manager, mut rcu_si) = setup_rcu_si();

    // Create initial committed generation
    rcu_si
        .insert_node(1, [10.0, 20.0, 30.0])
        .expect("Insert should succeed");

    // Create uncommitted generation
    rcu_si
        .create_version_uncommitted(42)
        .expect("Create should succeed");

    // Verify invisible before publish
    let snapshot_before = epoch_manager.next_timestamp();
    let nodes_before = rcu_si.range_query([10.0, 20.0, 30.0], 100.0, snapshot_before);
    assert_eq!(
        nodes_before.len(),
        1,
        "Should see only committed generation before publish"
    );

    // Publish transaction 42 (atomic RCU swap)
    let result = rcu_si.publish(42);
    assert!(result.is_ok(), "publish should succeed");

    // Verify visible after publish
    let snapshot_after = epoch_manager.next_timestamp();
    let nodes_after = rcu_si.range_query([10.0, 20.0, 30.0], 100.0, snapshot_after);

    // After publish, new generation becomes current
    // This test assumes the uncommitted generation had modifications
    assert!(
        !nodes_after.is_empty(),
        "Published generation should be visible"
    );
}

#[test]
fn test_rollback_marks_generation_aborted() {
    // RED: rollback() method doesn't exist yet

    let (epoch_manager, mut rcu_si) = setup_rcu_si();

    // Create initial generation
    rcu_si
        .insert_node(1, [10.0, 20.0, 30.0])
        .expect("Insert should succeed");

    // Create uncommitted generation
    rcu_si
        .create_version_uncommitted(42)
        .expect("Create should succeed");

    // Rollback transaction 42
    let result = rcu_si.rollback(42);
    assert!(result.is_ok(), "rollback should succeed");

    // Aborted generation should remain invisible
    let snapshot = epoch_manager.next_timestamp();
    let nodes = rcu_si.range_query([10.0, 20.0, 30.0], 100.0, snapshot);

    // Should still see original committed generation
    assert_eq!(nodes.len(), 1, "Aborted generation should be invisible");
}

#[test]
fn test_gc_aborted_generations() {
    // RED: gc_aborted_versions() doesn't exist yet

    let (epoch_manager, mut rcu_si) = setup_rcu_si();

    // Create initial generation
    rcu_si
        .insert_node(1, [10.0, 20.0, 30.0])
        .expect("Insert should succeed");

    // Create and rollback multiple generations
    for i in 1..=5 {
        rcu_si
            .create_version_uncommitted(100 + i)
            .expect("Create should succeed");
        rcu_si.rollback(100 + i).expect("Rollback should succeed");
    }

    // Run GC
    let gc_stats = rcu_si.gc_aborted_versions().expect("GC should succeed");

    // Verify GC collected aborted generations
    assert_eq!(
        gc_stats.versions_collected, 5,
        "Should collect 5 aborted generations"
    );
    assert!(gc_stats.bytes_reclaimed > 0, "Should reclaim bytes");

    // Verify snapshots still see committed generation
    let snapshot = epoch_manager.next_timestamp();
    let nodes = rcu_si.range_query([10.0, 20.0, 30.0], 100.0, snapshot);
    assert_eq!(
        nodes.len(),
        1,
        "Should still see committed generation after GC"
    );
}

#[test]
fn test_publish_atomicity_rcu_swap() {
    // RED: Publish needs to be atomic via RCU pointer swap

    let (epoch_manager, mut rcu_si) = setup_rcu_si();

    // Create initial generation with 3 nodes
    rcu_si
        .insert_node(1, [10.0, 20.0, 30.0])
        .expect("Insert should succeed");
    rcu_si
        .insert_node(2, [15.0, 25.0, 35.0])
        .expect("Insert should succeed");
    rcu_si
        .insert_node(3, [20.0, 30.0, 40.0])
        .expect("Insert should succeed");

    // Create uncommitted generation (in real usage, transaction would modify octree)
    rcu_si
        .create_version_uncommitted(42)
        .expect("Create should succeed");

    // Publish should be atomic - all readers see old or new generation, never partial
    rcu_si.publish(42).expect("Publish should succeed");

    // After publish, all subsequent snapshots see the new generation
    let snapshot = epoch_manager.next_timestamp();
    let nodes = rcu_si.range_query([0.0, 0.0, 0.0], 1000.0, snapshot);

    // Should see consistent state (either all old or all new nodes, no partial state)
    assert!(
        nodes.len() >= 3,
        "Should see consistent generation after atomic publish"
    );
}

#[test]
fn test_generation_based_isolation() {
    // Verify readers see stable generation during concurrent updates

    let (_epoch_manager, mut rcu_si) = setup_rcu_si();

    // Create initial generation
    rcu_si
        .insert_node(1, [10.0, 20.0, 30.0])
        .expect("Insert should succeed");
    rcu_si
        .insert_node(2, [15.0, 25.0, 35.0])
        .expect("Insert should succeed");

    // Take snapshot using RCU-SI's native snapshot API (captures current generation)
    let old_snapshot = rcu_si.get_spatial_snapshot();

    // Create and publish new generation, then add more nodes
    rcu_si
        .create_version_uncommitted(100)
        .expect("Create should succeed");
    rcu_si.publish(100).expect("Publish should succeed");
    rcu_si
        .insert_node(3, [20.0, 30.0, 40.0])
        .expect("Insert to new generation should succeed");

    // Original snapshot should still see only the 2 original nodes (generation isolation)
    let nodes_old_snapshot = old_snapshot.query_sphere(glam::Vec3::new(0.0, 0.0, 0.0), 1000.0);
    assert_eq!(
        nodes_old_snapshot.len(),
        2,
        "Old snapshot should see original generation"
    );

    // New snapshot should see updated generation with 3 nodes
    let new_snapshot = rcu_si.get_spatial_snapshot();
    let nodes_new_snapshot = new_snapshot.query_sphere(glam::Vec3::new(0.0, 0.0, 0.0), 1000.0);
    assert_eq!(
        nodes_new_snapshot.len(),
        3,
        "New snapshot should see updated generation"
    );
}
