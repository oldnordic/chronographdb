//! Test suite for A+D-MVCC Transaction API (Task 40)
//!
//! Tests the transaction-aware methods for Anchor+Delta MVCC:
//! - create_version_uncommitted(): Create invisible property deltas
//! - publish(): Make deltas visible atomically
//! - rollback(): Remove uncommitted deltas
//! - gc_aborted_versions(): Garbage collect aborted deltas

use geographdb_prototype::acceleration::ad_mvcc::{AdMvcc, PropertyDelta};
use geographdb_prototype::concurrency::epoch::EpochManager;
use geographdb_prototype::spatial::octree::BoundingBox;
use glam::Vec3;
use std::sync::Arc;

// Visibility constants
const VERSION_UNCOMMITTED: u8 = 0;
const VERSION_COMMITTED: u8 = 1;
const VERSION_ABORTED: u8 = 2;

fn setup_ad_mvcc() -> (Arc<EpochManager>, AdMvcc) {
    let epoch_manager = Arc::new(EpochManager::new());
    let world_bounds =
        BoundingBox::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1000.0, 1000.0, 1000.0));
    let ad_mvcc = AdMvcc::new(Arc::clone(&epoch_manager), world_bounds);
    (epoch_manager, ad_mvcc)
}

#[test]
fn test_create_uncommitted_delta() {
    // RED: This test will fail because create_version_uncommitted() doesn't exist yet

    let (epoch_manager, mut ad_mvcc) = setup_ad_mvcc();

    // Register anchor first (anchors are immutable)
    ad_mvcc
        .register_anchor(1, [10.0, 20.0, 30.0], 0)
        .expect("Anchor registration should succeed");

    // Create uncommitted property delta
    let result = ad_mvcc.create_version_uncommitted(1, 42, 5.5, 100);
    assert!(result.is_ok(), "create_version_uncommitted should succeed");

    // Verify delta exists but is uncommitted
    let snapshot_epoch = epoch_manager.next_timestamp();
    let delta = ad_mvcc.get_current_properties(1, snapshot_epoch);

    // Uncommitted delta should be invisible to snapshots
    assert!(delta.is_none(), "Uncommitted delta should be invisible");
}

#[test]
fn test_uncommitted_delta_invisible_to_snapshots() {
    // RED: Visibility checking needs to skip uncommitted deltas

    let (epoch_manager, mut ad_mvcc) = setup_ad_mvcc();

    // Create anchor and committed delta
    ad_mvcc
        .register_anchor(1, [10.0, 20.0, 30.0], 0)
        .expect("Anchor registration should succeed");
    ad_mvcc
        .update_property(1, 10, 1.0, 1)
        .expect("Update should succeed");

    // Create uncommitted delta for same node
    ad_mvcc
        .create_version_uncommitted(1, 20, 2.0, 2)
        .expect("Create uncommitted should succeed");

    // Snapshot should see only the committed delta
    let snapshot_epoch = epoch_manager.next_timestamp();
    let delta = ad_mvcc.get_current_properties(1, snapshot_epoch);

    assert!(delta.is_some(), "Should see committed delta");
    let delta = delta.unwrap();
    assert_eq!(delta.tx_id, 1, "Should see first transaction's delta");
    assert_eq!(
        delta.flags, 10,
        "Should see committed flags, not uncommitted"
    );
}

#[test]
fn test_publish_makes_deltas_visible() {
    // RED: publish() method doesn't exist yet

    let (epoch_manager, mut ad_mvcc) = setup_ad_mvcc();

    ad_mvcc
        .register_anchor(1, [10.0, 20.0, 30.0], 0)
        .expect("Anchor registration should succeed");

    // Create uncommitted delta
    ad_mvcc
        .create_version_uncommitted(1, 42, 5.5, 100)
        .expect("Create should succeed");

    // Verify invisible before publish
    let snapshot_before = epoch_manager.next_timestamp();
    assert!(
        ad_mvcc.get_current_properties(1, snapshot_before).is_none(),
        "Should be invisible before publish"
    );

    // Publish transaction 100
    let result = ad_mvcc.publish(100);
    assert!(result.is_ok(), "publish should succeed");

    // Verify visible after publish
    let snapshot_after = epoch_manager.next_timestamp();
    let delta = ad_mvcc.get_current_properties(1, snapshot_after);
    assert!(delta.is_some(), "Should be visible after publish");

    let delta = delta.unwrap();
    assert_eq!(
        delta.visibility, VERSION_COMMITTED,
        "Should be committed after publish"
    );
    assert_eq!(delta.tx_id, 100, "Transaction ID should be preserved");
}

#[test]
fn test_rollback_aborts_deltas() {
    // RED: rollback() method doesn't exist yet

    let (epoch_manager, mut ad_mvcc) = setup_ad_mvcc();

    ad_mvcc
        .register_anchor(1, [10.0, 20.0, 30.0], 0)
        .expect("Anchor registration should succeed");

    // Create uncommitted delta
    ad_mvcc
        .create_version_uncommitted(1, 42, 5.5, 100)
        .expect("Create should succeed");

    // Rollback transaction 100
    let result = ad_mvcc.rollback(100);
    assert!(result.is_ok(), "rollback should succeed");

    // Aborted delta should remain invisible
    let snapshot = epoch_manager.next_timestamp();
    let delta = ad_mvcc.get_current_properties(1, snapshot);
    assert!(delta.is_none(), "Aborted delta should be invisible");
}

#[test]
fn test_gc_aborted_deltas() {
    // RED: gc_aborted_versions() doesn't exist yet

    let (epoch_manager, mut ad_mvcc) = setup_ad_mvcc();

    // Create and abort multiple deltas
    for i in 1..=5 {
        ad_mvcc
            .register_anchor(i, [10.0 * i as f32, 20.0, 30.0], 0)
            .expect("Anchor registration should succeed");
        ad_mvcc
            .create_version_uncommitted(i, 10 + i as u32, 1.0, 100 + i)
            .expect("Create should succeed");
        ad_mvcc.rollback(100 + i).expect("Rollback should succeed");
    }

    // Run GC
    let gc_stats = ad_mvcc.gc_aborted_versions().expect("GC should succeed");

    // Verify GC collected aborted deltas
    assert_eq!(
        gc_stats.versions_collected, 5,
        "Should collect 5 aborted deltas"
    );
    assert!(gc_stats.bytes_reclaimed > 0, "Should reclaim bytes");

    // Verify deltas are gone
    let snapshot = epoch_manager.next_timestamp();
    for i in 1..=5 {
        assert!(
            ad_mvcc.get_current_properties(i, snapshot).is_none(),
            "Aborted deltas should be removed"
        );
    }
}

#[test]
fn test_publish_atomicity_multiple_deltas() {
    // RED: Publish needs to be atomic across multiple deltas

    let (epoch_manager, mut ad_mvcc) = setup_ad_mvcc();

    // Create multiple uncommitted deltas with same tx_id
    for i in 1..=10 {
        ad_mvcc
            .register_anchor(i, [10.0 * i as f32, 20.0, 30.0], 0)
            .expect("Anchor registration should succeed");
        ad_mvcc
            .create_version_uncommitted(i, 100 + i as u32, 1.0, 42)
            .expect("Create should succeed");
    }

    // Publish all deltas atomically
    ad_mvcc.publish(42).expect("Publish should succeed");

    // All deltas should be visible
    let snapshot = epoch_manager.next_timestamp();
    for i in 1..=10 {
        let delta = ad_mvcc.get_current_properties(i, snapshot);
        assert!(
            delta.is_some(),
            "All deltas should be visible after atomic publish"
        );
        assert_eq!(
            delta.unwrap().visibility,
            VERSION_COMMITTED,
            "All should be committed"
        );
    }
}

#[test]
fn test_anchor_delta_separation() {
    // Verify that anchors remain stable while deltas are versioned

    let (epoch_manager, mut ad_mvcc) = setup_ad_mvcc();

    // Register anchor (immutable position)
    ad_mvcc
        .register_anchor(1, [10.0, 20.0, 30.0], 0)
        .expect("Anchor registration should succeed");

    // Create multiple property versions
    ad_mvcc
        .update_property(1, 10, 1.0, 1)
        .expect("Update 1 should succeed");
    ad_mvcc
        .update_property(1, 20, 2.0, 2)
        .expect("Update 2 should succeed");
    ad_mvcc
        .create_version_uncommitted(1, 30, 3.0, 3)
        .expect("Create uncommitted should succeed");

    // Anchor position should remain unchanged
    let anchor = ad_mvcc.get_anchor(1);
    assert!(anchor.is_some(), "Anchor should exist");
    let anchor = anchor.unwrap();
    assert_eq!(
        anchor.position,
        [10.0, 20.0, 30.0],
        "Anchor position should be immutable"
    );

    // Only committed deltas should be visible
    let snapshot = epoch_manager.next_timestamp();
    let delta = ad_mvcc.get_current_properties(1, snapshot);
    assert!(delta.is_some(), "Should see a committed delta");
    assert_eq!(
        delta.unwrap().flags,
        20,
        "Should see second committed delta, not uncommitted one"
    );
}
