//! Integration tests for RCU-SI MVCC with spatial operations (Task 8)
//!
//! Tests validate that RCU-SI generation-based snapshot isolation works correctly
//! for concurrent spatial queries and updates.

use geographdb_prototype::acceleration::rcu_si::{RcusiMvcc, ThermalPolicy, ThermalState};
use geographdb_prototype::concurrency::epoch::EpochManager;
use geographdb_prototype::spatial::octree::{BoundingBox, Octree};
use geographdb_prototype::storage::data_structures::NodePoint;
use glam::Vec3;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// Helper function to create a populated octree for testing
fn create_test_octree() -> Octree {
    let bounds = BoundingBox::new(
        Vec3::new(-100.0, -100.0, -100.0),
        Vec3::new(100.0, 100.0, 100.0),
    );
    let mut octree = Octree::new(bounds);

    // Populate with 100 spatial nodes in a grid
    for i in 0..100 {
        let x = (i % 10) as f32 * 20.0 - 90.0;
        let y = ((i / 10) % 10) as f32 * 20.0 - 90.0;
        let z = (i / 100) as f32 * 20.0 - 90.0;
        let node = NodePoint { id: i, x, y, z };
        octree.insert(node);
    }

    octree
}

#[test]
fn test_rcu_si_concurrent_spatial_queries() {
    // Test RCU-SI with concurrent spatial queries (simulating pathfinding/BFS workload)

    let epoch_manager = Arc::new(EpochManager::new());
    let octree = create_test_octree();
    let rcu_mvcc = Arc::new(RcusiMvcc::new(octree, epoch_manager.clone()));

    // Get a snapshot before queries
    let snapshot1 = rcu_mvcc.get_spatial_snapshot();
    let gen_id_before = snapshot1.generation_id();

    // Simulate multiple concurrent spatial queries (like pathfinding algorithms)
    let mut handles = vec![];

    for thread_id in 0..5 {
        let rcu_clone = Arc::clone(&rcu_mvcc);
        let handle = thread::spawn(move || {
            for query_id in 0..10 {
                let snap = rcu_clone.get_spatial_snapshot();

                // Simulate spatial query operations
                let center = Vec3::new(
                    (thread_id * 20) as f32 - 50.0,
                    (query_id * 10) as f32 - 50.0,
                    0.0,
                );
                let _nodes = snap.query_sphere(center, 30.0);

                thread::sleep(Duration::from_micros(100));
            }
        });
        handles.push(handle);
    }

    for handle in handles {
        handle.join().unwrap();
    }

    // Original snapshot should still be valid
    assert_eq!(snapshot1.generation_id(), gen_id_before);

    // Thermal tracking should show accesses (5 threads * 10 queries = 50+)
    let stats = rcu_mvcc.get_thermal_stats().unwrap();
    assert!(
        stats.access_count >= 50,
        "Should track at least 50 accesses: {}",
        stats.access_count
    );

    println!(
        "Concurrent queries test: {} accesses tracked",
        stats.access_count
    );

    drop(snapshot1);
}

#[test]
fn test_rcu_si_voxel_frontier_simulation() {
    // Test RCU-SI with voxel-based spatial traversal (simulating VFBFS)

    let epoch_manager = Arc::new(EpochManager::new());
    let octree = create_test_octree();
    let rcu_mvcc = Arc::new(RcusiMvcc::new(octree, epoch_manager.clone()));

    // Get snapshot for traversal
    let snapshot = rcu_mvcc.get_spatial_snapshot();
    let gen_id = snapshot.generation_id();

    // Simulate voxel-frontier BFS: query expanding regions
    // Note: test nodes are all at z=-90 (see create_test_octree)
    let mut visited_voxels = 0;
    for radius in (10..=50).step_by(10) {
        let center = Vec3::new(0.0, 0.0, -90.0);
        let nodes = snapshot.query_sphere(center, radius as f32);
        visited_voxels += nodes.len();
    }

    println!("VFBFS simulation: visited {} voxel regions", visited_voxels);

    // Snapshot should remain consistent throughout traversal
    assert_eq!(snapshot.generation_id(), gen_id);

    // Thermal stats should show activity
    let stats = rcu_mvcc.get_thermal_stats().unwrap();
    assert!(stats.access_count > 0);

    drop(snapshot);
}

#[test]
fn test_rcu_si_k_hop_neighborhood_simulation() {
    // Test RCU-SI with k-hop neighborhood queries (simulating OAKN)

    let epoch_manager = Arc::new(EpochManager::new());
    let octree = create_test_octree();
    let rcu_mvcc = Arc::new(RcusiMvcc::new(octree, epoch_manager.clone()));

    // Simulate k-hop queries at different spatial scales
    // Note: test nodes are all at z=-90 (see create_test_octree)
    let centers = vec![
        Vec3::new(0.0, 0.0, -90.0),
        Vec3::new(40.0, 40.0, -90.0),
        Vec3::new(-40.0, -40.0, -90.0),
    ];

    for (i, center) in centers.iter().enumerate() {
        let snapshot = rcu_mvcc.get_spatial_snapshot();

        // Simulate k-hop with spatial radius pruning
        let radius = 20.0 + (i as f32 * 10.0);
        let neighbors = snapshot.query_sphere(*center, radius);

        println!(
            "OAKN simulation {}: found {} neighbors within radius {}",
            i,
            neighbors.len(),
            radius
        );

        // Verify spatial pruning is effective
        assert!(neighbors.len() > 0, "Should find some neighbors");
    }

    // Thermal tracking should show all queries
    let stats = rcu_mvcc.get_thermal_stats().unwrap();
    assert!(
        stats.access_count >= 3,
        "Should track at least 3 k-hop queries"
    );
}

#[test]
fn test_rcu_si_concurrent_readers_no_blocking() {
    // Test that concurrent readers never block each other

    let epoch_manager = Arc::new(EpochManager::new());
    let octree = create_test_octree();
    let rcu_mvcc = Arc::new(RcusiMvcc::new(octree, epoch_manager.clone()));

    // Spawn many concurrent readers
    let mut handles = vec![];

    for i in 0..10 {
        let rcu_clone = Arc::clone(&rcu_mvcc);
        let handle = thread::spawn(move || {
            let snap = rcu_clone.get_spatial_snapshot();
            let gen_id = snap.generation_id();

            // Hold snapshot for a while (simulating long query)
            thread::sleep(Duration::from_millis(10));

            // Perform some spatial queries
            for j in 0..5 {
                let center = Vec3::new((i * 10) as f32, (j * 10) as f32, 0.0);
                let _nodes = snap.query_sphere(center, 15.0);
            }

            gen_id
        });
        handles.push(handle);
    }

    // All readers should complete without blocking
    let mut gen_ids = vec![];
    for handle in handles {
        gen_ids.push(handle.join().unwrap());
    }

    // All readers should see the same generation (no writes occurred)
    let first_gen = gen_ids[0];
    for gen_id in gen_ids {
        assert_eq!(gen_id, first_gen, "All readers should see same generation");
    }

    println!("All 10 concurrent readers completed without blocking");
}

#[test]
fn test_rcu_si_writer_during_queries() {
    // Test that writers can create new generations while readers are active

    let epoch_manager = Arc::new(EpochManager::new());
    let octree = create_test_octree();
    let rcu_mvcc = Arc::new(RcusiMvcc::new(octree, epoch_manager.clone()));

    // Reader gets snapshot (generation 0)
    let reader_snapshot = rcu_mvcc.get_spatial_snapshot();
    let reader_gen_id = reader_snapshot.generation_id();

    // Writer creates new generation while reader is active
    let mut updater = rcu_mvcc.begin_spatial_update().unwrap();
    let new_node = NodePoint {
        id: 9999,
        x: 50.0,
        y: 50.0,
        z: 50.0,
    };
    updater.add_node(&new_node).unwrap();
    updater.commit().unwrap();

    // Reader snapshot should still see old generation (isolation)
    assert_eq!(reader_snapshot.generation_id(), reader_gen_id);

    // Reader can still query its consistent snapshot
    let nodes = reader_snapshot.query_sphere(Vec3::new(0.0, 0.0, 0.0), 100.0);
    let has_new_node = nodes.iter().any(|n| n.id == 9999);
    assert!(!has_new_node, "Old snapshot should not see new node");

    // New reader should see new generation
    let new_snapshot = rcu_mvcc.get_spatial_snapshot();
    assert_eq!(new_snapshot.generation_id(), reader_gen_id + 1);

    let new_nodes = new_snapshot.query_sphere(Vec3::new(50.0, 50.0, 50.0), 10.0);
    let has_new_node_in_new_snap = new_nodes.iter().any(|n| n.id == 9999);
    assert!(has_new_node_in_new_snap, "New snapshot should see new node");

    drop(reader_snapshot);
    drop(new_snapshot);
}

#[test]
fn test_rcu_si_thermal_tracking_during_workload() {
    // Test that thermal tracking accurately captures access patterns

    let epoch_manager = Arc::new(EpochManager::new());
    let octree = create_test_octree();

    // Use custom thermal policy with low thresholds for testing
    let thermal_policy = ThermalPolicy::with_thresholds(10.0, 2.0);
    let rcu_mvcc = Arc::new(RcusiMvcc::new_with_thermal_policy(
        octree,
        epoch_manager,
        thermal_policy,
    ));

    // Initial state should have no accesses
    let initial_stats = rcu_mvcc.get_thermal_stats().unwrap();
    assert_eq!(initial_stats.access_count, 0);

    // Simulate moderate workload
    for _ in 0..25 {
        let snap = rcu_mvcc.get_spatial_snapshot();
        let _nodes = snap.query_sphere(Vec3::new(0.0, 0.0, 0.0), 50.0);
    }

    // Thermal stats should reflect workload
    let stats = rcu_mvcc.get_thermal_stats().unwrap();
    assert_eq!(stats.access_count, 25);
    assert!(stats.access_frequency > 0.0);
    assert!(
        stats.access_recency > 0.5,
        "Recent access should have high recency: {}",
        stats.access_recency
    );

    println!(
        "Thermal tracking: {} accesses, frequency: {:.2}, recency: {:.2}",
        stats.access_count, stats.access_frequency, stats.access_recency
    );

    // Verify thermal state is reasonable
    let thermal_state = rcu_mvcc.get_thermal_state();
    assert!(matches!(
        thermal_state,
        ThermalState::Hot | ThermalState::Warm
    ));
}

#[test]
fn test_rcu_si_hot_data_detection() {
    // Test that hot data is correctly detected and NOT recommended for migration

    let epoch_manager = Arc::new(EpochManager::new());
    let octree = create_test_octree();

    // Use policy with thresholds suitable for this test
    let thermal_policy = ThermalPolicy::with_thresholds(15.0, 5.0);
    let rcu_mvcc = Arc::new(RcusiMvcc::new_with_thermal_policy(
        octree,
        epoch_manager,
        thermal_policy,
    ));

    // Simulate high-frequency access pattern
    for _ in 0..100 {
        let _snap = rcu_mvcc.get_spatial_snapshot();
    }

    let stats = rcu_mvcc.get_thermal_stats().unwrap();
    println!(
        "Hot data test: frequency = {:.2}, state = {:?}",
        stats.access_frequency, stats.thermal_state
    );

    // Should NOT recommend migration to cold storage
    assert!(
        !rcu_mvcc.should_migrate_to_cold(),
        "Hot data should not migrate to cold"
    );

    // State should be Hot or Warm
    assert!(matches!(
        stats.thermal_state,
        ThermalState::Hot | ThermalState::Warm
    ));
}

#[test]
fn test_rcu_si_cold_data_detection() {
    // Test that cold data is correctly detected and recommended for migration

    let epoch_manager = Arc::new(EpochManager::new());
    let octree = create_test_octree();

    let thermal_policy = ThermalPolicy::with_thresholds(20.0, 10.0);
    let rcu_mvcc = Arc::new(RcusiMvcc::new_with_thermal_policy(
        octree,
        epoch_manager,
        thermal_policy,
    ));

    // Single access, then let time pass
    let _snap = rcu_mvcc.get_spatial_snapshot();

    // Advance time significantly (simulate aging) by calling get_thermal_stats
    // which internally advances the epoch
    for _ in 0..5000 {
        rcu_mvcc.get_thermal_stats();
    }

    let stats = rcu_mvcc.get_thermal_stats().unwrap();
    println!(
        "Cold data test: frequency = {:.2}, recency = {:.4}, state = {:?}",
        stats.access_frequency, stats.access_recency, stats.thermal_state
    );

    // Should have very low frequency and recency
    assert!(stats.access_frequency < 1.0);
    assert!(stats.access_recency < 0.01);

    // Should recommend migration to cold storage (LSTS)
    assert!(
        rcu_mvcc.should_migrate_to_cold(),
        "Cold data should migrate to LSTS"
    );
    assert_eq!(stats.thermal_state, ThermalState::Cold);
}
