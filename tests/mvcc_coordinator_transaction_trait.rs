//! Test suite for TransactionalMvcc trait (Task 44)
//!
//! Tests that all 5 MVCC mode coordinators implement a common TransactionalMvcc trait:
//! - TupleMvccCoordinator
//! - AdMvccCoordinator
//! - RcuSiCoordinator
//! - LstsMvccCoordinator
//! - ScrdtMvccCoordinator
//!
//! Verifies consistent transaction API across all modes:
//! - create_version_uncommitted(): Create invisible versions
//! - publish(): Make versions visible atomically
//! - rollback(): Mark versions as aborted
//! - gc_aborted_versions(): Garbage collect aborted versions

use geographdb_prototype::acceleration::ad_mvcc::AdMvcc;
use geographdb_prototype::acceleration::lsts_mvcc::LstsMvcc;
use geographdb_prototype::acceleration::rcu_si::RcusiMvcc;
use geographdb_prototype::acceleration::scrdt_mvcc::ScrdtMvcc;
use geographdb_prototype::concurrency::epoch::EpochManager;
use geographdb_prototype::mvcc::coordinator::{
    AdMvccCoordinator, GcStats, LstsMvccCoordinator, MvccMode, RcuSiCoordinator,
    ScrdtMvccCoordinator, TransactionalMvcc, TupleMvccCoordinator,
};
use geographdb_prototype::spatial::octree::{BoundingBox, Octree};
use geographdb_prototype::storage::data_structures::{
    NodeRec, VERSION_ABORTED, VERSION_COMMITTED, VERSION_UNCOMMITTED,
};
use geographdb_prototype::storage::manager::StorageManager;
use glam::Vec3;
use parking_lot::RwLock;
use std::path::PathBuf;
use std::sync::Arc;

fn setup_test_storage(test_name: &str) -> Arc<StorageManager> {
    let base_path = PathBuf::from(format!("./data/test_mvcc_trait_{}", test_name));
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

fn test_world_bounds() -> BoundingBox {
    BoundingBox::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1000.0, 1000.0, 1000.0))
}

#[test]
fn test_tuple_mvcc_implements_trait() {
    // RED: This will fail because TransactionalMvcc trait doesn't exist yet

    let storage = setup_test_storage("tuple_trait");
    let coordinator = TupleMvccCoordinator::new(Arc::clone(&storage));

    // Type check: coordinator should implement TransactionalMvcc
    let _: &dyn TransactionalMvcc = &coordinator;

    // Test transaction methods through trait
    let node = create_test_node(1, 10.0, 20.0, 30.0, 42, VERSION_UNCOMMITTED);
    coordinator
        .create_version_uncommitted(node)
        .expect("Create should succeed");
    coordinator.publish(42).expect("Publish should succeed");
    coordinator.rollback(43).expect("Rollback should succeed");
    let stats = coordinator
        .gc_aborted_versions()
        .expect("GC should succeed");
    assert!(stats.versions_collected >= 0);
}

#[test]
fn test_ad_mvcc_implements_trait() {
    // RED: AdMvccCoordinator doesn't implement TransactionalMvcc yet

    let epoch_manager = Arc::new(EpochManager::new());
    let ad_mvcc = Arc::new(RwLock::new(AdMvcc::new(
        Arc::clone(&epoch_manager),
        test_world_bounds(),
    )));
    let coordinator = AdMvccCoordinator::new(ad_mvcc);

    // Type check: coordinator should implement TransactionalMvcc
    let _: &dyn TransactionalMvcc = &coordinator;

    // Test transaction methods through trait
    let node = create_test_node(1, 10.0, 20.0, 30.0, 42, VERSION_UNCOMMITTED);
    coordinator
        .create_version_uncommitted(node)
        .expect("Create should succeed");
    coordinator.publish(42).expect("Publish should succeed");
    coordinator.rollback(43).expect("Rollback should succeed");
    let stats = coordinator
        .gc_aborted_versions()
        .expect("GC should succeed");
    assert!(stats.versions_collected >= 0);
}

#[test]
fn test_rcu_si_implements_trait() {
    // RED: RcuSiCoordinator doesn't implement TransactionalMvcc yet

    let epoch_manager = Arc::new(EpochManager::new());
    let rcu_si = Arc::new(RcusiMvcc::new(
        Octree::new(test_world_bounds()),
        Arc::clone(&epoch_manager),
    ));
    let coordinator = RcuSiCoordinator::new(rcu_si);

    // Type check: coordinator should implement TransactionalMvcc
    let _: &dyn TransactionalMvcc = &coordinator;

    // Test transaction methods through trait
    let node = create_test_node(1, 10.0, 20.0, 30.0, 42, VERSION_UNCOMMITTED);
    coordinator
        .create_version_uncommitted(node)
        .expect("Create should succeed");
    coordinator.publish(42).expect("Publish should succeed");
    coordinator.rollback(43).expect("Rollback should succeed");
    let stats = coordinator
        .gc_aborted_versions()
        .expect("GC should succeed");
    assert!(stats.versions_collected >= 0);
}

#[test]
fn test_lsts_mvcc_implements_trait() {
    // RED: LstsMvccCoordinator doesn't implement TransactionalMvcc yet

    let epoch_manager = Arc::new(EpochManager::new());
    let lsts_mvcc = Arc::new(LstsMvcc::new(
        1000,
        test_world_bounds(),
        Arc::clone(&epoch_manager),
    ));
    let coordinator = LstsMvccCoordinator::new(lsts_mvcc);

    // Type check: coordinator should implement TransactionalMvcc
    let _: &dyn TransactionalMvcc = &coordinator;

    // Test transaction methods through trait
    let node = create_test_node(1, 10.0, 20.0, 30.0, 42, VERSION_UNCOMMITTED);
    coordinator
        .create_version_uncommitted(node)
        .expect("Create should succeed");
    coordinator.publish(42).expect("Publish should succeed");
    coordinator.rollback(43).expect("Rollback should succeed");
    let stats = coordinator
        .gc_aborted_versions()
        .expect("GC should succeed");
    assert!(stats.versions_collected >= 0);
}

#[test]
fn test_scrdt_mvcc_implements_trait() {
    // RED: ScrdtMvccCoordinator doesn't implement TransactionalMvcc yet

    let epoch_manager = Arc::new(EpochManager::new());
    let scrdt_mvcc = Arc::new(ScrdtMvcc::new(
        "replica-1".to_string(),
        test_world_bounds(),
        Arc::clone(&epoch_manager),
    ));
    let coordinator = ScrdtMvccCoordinator::new(scrdt_mvcc);

    // Type check: coordinator should implement TransactionalMvcc
    let _: &dyn TransactionalMvcc = &coordinator;

    // Test transaction methods through trait
    let node = create_test_node(1, 10.0, 20.0, 30.0, 42, VERSION_UNCOMMITTED);
    coordinator
        .create_version_uncommitted(node)
        .expect("Create should succeed");
    coordinator.publish(42).expect("Publish should succeed");
    coordinator.rollback(43).expect("Rollback should succeed");
    let stats = coordinator
        .gc_aborted_versions()
        .expect("GC should succeed");
    assert!(stats.versions_collected >= 0);
}

#[test]
fn test_polymorphic_transaction_usage() {
    // RED: Tests that we can use TransactionalMvcc trait polymorphically

    let storage = setup_test_storage("polymorphic");
    let tuple_coordinator = TupleMvccCoordinator::new(Arc::clone(&storage));

    // Use coordinator through trait reference
    let transactional: &dyn TransactionalMvcc = &tuple_coordinator;

    let node = create_test_node(1, 10.0, 20.0, 30.0, 42, VERSION_UNCOMMITTED);
    transactional
        .create_version_uncommitted(node)
        .expect("Create should succeed");
    transactional.publish(42).expect("Publish should succeed");

    // Verify GC stats type
    let stats = transactional
        .gc_aborted_versions()
        .expect("GC should succeed");
    assert!(stats.versions_collected >= 0);
    assert!(stats.bytes_reclaimed >= 0);
}

#[test]
fn test_transaction_trait_consistency() {
    // RED: Verifies all coordinators expose same transaction interface

    let storage = setup_test_storage("consistency");
    let epoch_manager = Arc::new(EpochManager::new());

    // Create all 5 coordinators
    let tuple = TupleMvccCoordinator::new(Arc::clone(&storage));
    let ad = AdMvccCoordinator::new(Arc::new(RwLock::new(AdMvcc::new(
        Arc::clone(&epoch_manager),
        test_world_bounds(),
    ))));
    let rcu = RcuSiCoordinator::new(Arc::new(RcusiMvcc::new(
        Octree::new(test_world_bounds()),
        Arc::clone(&epoch_manager),
    )));
    let lsts = LstsMvccCoordinator::new(Arc::new(LstsMvcc::new(
        1000,
        test_world_bounds(),
        Arc::clone(&epoch_manager),
    )));
    let scrdt = ScrdtMvccCoordinator::new(Arc::new(ScrdtMvcc::new(
        "replica-1".to_string(),
        test_world_bounds(),
        Arc::clone(&epoch_manager),
    )));

    // Collect all as trait objects
    let coordinators: Vec<&dyn TransactionalMvcc> = vec![
        &tuple as &dyn TransactionalMvcc,
        &ad as &dyn TransactionalMvcc,
        &rcu as &dyn TransactionalMvcc,
        &lsts as &dyn TransactionalMvcc,
        &scrdt as &dyn TransactionalMvcc,
    ];

    // Verify all support the same transaction operations
    for (i, coordinator) in coordinators.iter().enumerate() {
        let node = create_test_node(
            (i + 1) as u64,
            10.0,
            20.0,
            30.0,
            100 + i as u64,
            VERSION_UNCOMMITTED,
        );
        coordinator
            .create_version_uncommitted(node)
            .expect("Create should succeed");
        coordinator
            .publish(100 + i as u64)
            .expect("Publish should succeed");
        coordinator
            .rollback(200 + i as u64)
            .expect("Rollback should succeed");
        let _stats = coordinator
            .gc_aborted_versions()
            .expect("GC should succeed");
    }
}
