//! Test suite for sCRDT-MVCC Transaction API (Task 43)
//!
//! Tests the transaction-aware methods for Spatial CRDTs with Fenced Merges:
//! - create_version_uncommitted(): Create invisible CRDT states
//! - publish(): Make CRDT states visible atomically with merge
//! - rollback(): Remove uncommitted CRDT states
//! - gc_aborted_versions(): Garbage collect aborted CRDT states
//!
//! sCRDT uses conflict-free replicated data types with spatial fencing, unlike:
//! - Tuple-MVCC (record-level), A+D-MVCC (delta-level), RCU-SI (generation-level), LSTS (operation-level)

use geographdb_prototype::acceleration::scrdt_mvcc::{SpatialCrdtManager, SpatialEntityState};
use geographdb_prototype::concurrency::epoch::EpochManager;
use geographdb_prototype::spatial::octree::BoundingBox;
use glam::Vec3;
use std::sync::Arc;

// Visibility constants
const VERSION_UNCOMMITTED: u8 = 0;
const VERSION_COMMITTED: u8 = 1;
const VERSION_ABORTED: u8 = 2;

fn setup_scrdt() -> (Arc<EpochManager>, SpatialCrdtManager) {
    let epoch_manager = Arc::new(EpochManager::new());
    let world_bounds =
        BoundingBox::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1000.0, 1000.0, 1000.0));
    let scrdt = SpatialCrdtManager::new(
        "replica-1".to_string(),
        world_bounds,
        Arc::clone(&epoch_manager),
    );
    (epoch_manager, scrdt)
}

fn create_entity_fence() -> BoundingBox {
    BoundingBox::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(100.0, 100.0, 100.0))
}

#[test]
fn test_create_uncommitted_crdt_state() {
    // RED: This test will fail because create_version_uncommitted() doesn't exist yet

    let (_epoch_manager, scrdt) = setup_scrdt();

    // Create committed entity first
    let fence = create_entity_fence();
    scrdt
        .add_entity(1, Vec3::new(10.0, 20.0, 30.0), fence.clone())
        .expect("Add entity should succeed");

    // Create uncommitted state for entity 2
    let fence2 = create_entity_fence();
    let mut entity2 = SpatialEntityState::new(2, Vec3::new(15.0, 25.0, 35.0), "replica-1", fence2);
    entity2.tx_id = 42;
    entity2.visibility = VERSION_UNCOMMITTED;

    let result = scrdt.create_version_uncommitted(entity2);
    assert!(result.is_ok(), "create_version_uncommitted should succeed");

    // Verify uncommitted entity is invisible
    let entity = scrdt.get_entity(2);
    assert!(entity.is_none(), "Uncommitted entity should be invisible");
}

#[test]
fn test_uncommitted_invisible_to_queries() {
    // RED: Queries need to skip uncommitted CRDT states

    let (_epoch_manager, scrdt) = setup_scrdt();

    // Create committed entities
    let fence = create_entity_fence();
    for i in 1..=3 {
        scrdt
            .add_entity(i, Vec3::new(10.0 * i as f32, 20.0, 30.0), fence.clone())
            .expect("Add entity should succeed");
    }

    // Create uncommitted entity
    let fence_uncommitted = create_entity_fence();
    let mut entity_uncommitted = SpatialEntityState::new(
        4,
        Vec3::new(40.0, 20.0, 30.0),
        "replica-1",
        fence_uncommitted,
    );
    entity_uncommitted.tx_id = 100;
    entity_uncommitted.visibility = VERSION_UNCOMMITTED;

    scrdt
        .create_version_uncommitted(entity_uncommitted)
        .expect("Create should succeed");

    // Query should only see committed entities (3, not 4)
    let entities = scrdt.query_spatial_region(BoundingBox::new(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(100.0, 100.0, 100.0),
    ));

    assert_eq!(
        entities.len(),
        3,
        "Should only see 3 committed entities, not uncommitted"
    );
}

#[test]
fn test_publish_makes_crdt_visible() {
    // RED: publish() method doesn't exist yet

    let (_epoch_manager, scrdt) = setup_scrdt();

    // Create uncommitted entity
    let fence = create_entity_fence();
    let mut entity = SpatialEntityState::new(1, Vec3::new(10.0, 20.0, 30.0), "replica-1", fence);
    entity.tx_id = 42;
    entity.visibility = VERSION_UNCOMMITTED;

    scrdt
        .create_version_uncommitted(entity.clone())
        .expect("Create should succeed");

    // Verify invisible before publish
    let entity_before = scrdt.get_entity(1);
    assert!(
        entity_before.is_none(),
        "Should be invisible before publish"
    );

    // Publish transaction 42
    let result = scrdt.publish(42);
    assert!(result.is_ok(), "publish should succeed");

    // Verify visible after publish
    let entity_after = scrdt.get_entity(1);
    assert!(entity_after.is_some(), "Should be visible after publish");

    let entity = entity_after.unwrap();
    assert_eq!(
        entity.visibility, VERSION_COMMITTED,
        "Should be committed after publish"
    );
    assert_eq!(entity.tx_id, 42, "Transaction ID should be preserved");
}

#[test]
fn test_rollback_marks_crdt_aborted() {
    // RED: rollback() method doesn't exist yet

    let (_epoch_manager, scrdt) = setup_scrdt();

    // Create uncommitted entity
    let fence = create_entity_fence();
    let mut entity = SpatialEntityState::new(1, Vec3::new(10.0, 20.0, 30.0), "replica-1", fence);
    entity.tx_id = 42;
    entity.visibility = VERSION_UNCOMMITTED;

    scrdt
        .create_version_uncommitted(entity)
        .expect("Create should succeed");

    // Rollback transaction 42
    let result = scrdt.rollback(42);
    assert!(result.is_ok(), "rollback should succeed");

    // Aborted entity should remain invisible
    let entity = scrdt.get_entity(1);
    assert!(entity.is_none(), "Aborted entity should be invisible");
}

#[test]
fn test_gc_aborted_crdt_states() {
    // RED: gc_aborted_versions() doesn't exist yet

    let (_epoch_manager, scrdt) = setup_scrdt();

    // Create and rollback multiple entities
    let fence = create_entity_fence();
    for i in 1..=5 {
        let mut entity = SpatialEntityState::new(
            i,
            Vec3::new(10.0 * i as f32, 20.0, 30.0),
            "replica-1",
            fence.clone(),
        );
        entity.tx_id = 100 + i;
        entity.visibility = VERSION_UNCOMMITTED;

        scrdt
            .create_version_uncommitted(entity)
            .expect("Create should succeed");
        scrdt.rollback(100 + i).expect("Rollback should succeed");
    }

    // Run GC
    let gc_stats = scrdt.gc_aborted_versions().expect("GC should succeed");

    // Verify GC collected aborted states
    assert_eq!(
        gc_stats.versions_collected, 5,
        "Should collect 5 aborted states"
    );
    assert!(gc_stats.bytes_reclaimed > 0, "Should reclaim bytes");

    // Verify states are gone
    for i in 1..=5 {
        let entity = scrdt.get_entity(i);
        assert!(entity.is_none(), "Aborted states should be removed");
    }
}

#[test]
fn test_publish_atomicity_multiple_crdt_states() {
    // RED: Publish needs to be atomic across multiple CRDT states

    let (_epoch_manager, scrdt) = setup_scrdt();

    // Create multiple uncommitted states with same tx_id
    let fence = create_entity_fence();
    for i in 1..=10 {
        let mut entity = SpatialEntityState::new(
            i,
            Vec3::new(10.0 * i as f32, 20.0, 30.0),
            "replica-1",
            fence.clone(),
        );
        entity.tx_id = 42;
        entity.visibility = VERSION_UNCOMMITTED;

        scrdt
            .create_version_uncommitted(entity)
            .expect("Create should succeed");
    }

    // Publish all states atomically
    scrdt.publish(42).expect("Publish should succeed");

    // All states should be visible
    for i in 1..=10 {
        let entity = scrdt.get_entity(i);
        assert!(
            entity.is_some(),
            "All states should be visible after atomic publish"
        );
        assert_eq!(
            entity.unwrap().visibility,
            VERSION_COMMITTED,
            "All should be committed"
        );
    }
}

#[test]
fn test_crdt_merge_with_transactions() {
    // Verify that CRDT merge respects transaction visibility

    let (_epoch_manager, scrdt) = setup_scrdt();

    // Create committed entity
    let fence = create_entity_fence();
    scrdt
        .add_entity(1, Vec3::new(10.0, 20.0, 30.0), fence.clone())
        .expect("Add entity should succeed");

    // Create uncommitted update for same entity from different replica
    let mut entity_update = scrdt.get_entity(1).unwrap();
    entity_update.position = Vec3::new(15.0, 25.0, 35.0);
    entity_update
        .version_vector
        .insert("replica-2".to_string(), 2);
    entity_update.tx_id = 100;
    entity_update.visibility = VERSION_UNCOMMITTED;

    scrdt
        .create_version_uncommitted(entity_update)
        .expect("Create should succeed");

    // Query should see original position (uncommitted update invisible)
    let entity_before = scrdt.get_entity(1).unwrap();
    assert_eq!(
        entity_before.position,
        Vec3::new(10.0, 20.0, 30.0),
        "Should see original position before publish"
    );

    // Publish the update
    scrdt.publish(100).expect("Publish should succeed");

    // Now should see updated position
    let entity_after = scrdt.get_entity(1).unwrap();
    assert_eq!(
        entity_after.position,
        Vec3::new(15.0, 25.0, 35.0),
        "Should see updated position after publish"
    );
}

#[test]
fn test_spatial_fence_with_transactions() {
    // Verify spatial fencing works with transaction visibility

    let (_epoch_manager, scrdt) = setup_scrdt();

    // Create entity with tight fence
    let tight_fence = BoundingBox::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(50.0, 50.0, 50.0));
    scrdt
        .add_entity(1, Vec3::new(10.0, 20.0, 30.0), tight_fence)
        .expect("Add entity should succeed");

    // Try to create uncommitted update outside fence (should fail)
    let mut entity_invalid = scrdt.get_entity(1).unwrap();
    entity_invalid.position = Vec3::new(100.0, 100.0, 100.0); // Outside fence
    entity_invalid.tx_id = 100;
    entity_invalid.visibility = VERSION_UNCOMMITTED;

    // This should fail due to fence violation
    let result = scrdt.create_version_uncommitted(entity_invalid.clone());

    // If fence checking happens at create time, it should fail
    // If fence checking happens at publish time, it should succeed but publish fails
    // Either behavior is acceptable for transaction semantics
    if result.is_ok() {
        // Fence check at publish time
        let publish_result = scrdt.publish(100);
        assert!(
            publish_result.is_err(),
            "Publish should fail due to fence violation"
        );
    }

    // Entity should retain original position
    let entity_final = scrdt.get_entity(1).unwrap();
    assert_eq!(
        entity_final.position,
        Vec3::new(10.0, 20.0, 30.0),
        "Entity should retain original position after failed fence update"
    );
}
