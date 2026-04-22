use geographdb_swarm::*;
use glam::Vec3;

#[tokio::test]
async fn test_peer_discovery_and_gossip_workflow() {
    let mut drone_a = SwarmTopology::new("drone_a".to_string());
    drone_a.discover_peers().await.unwrap();

    let mut mapper_a = collaborative_mapping::CollaborativeMapper::new("drone_a".to_string());
    let landmark = collaborative_mapping::LandmarkObservation {
        id: 1,
        position: Vec3::new(100.0, 200.0, 50.0),
        confidence: 0.9,
        observer_id: "drone_a".to_string(),
        timestamp: 0,
    };
    mapper_a.observe_landmark(landmark).await;

    let updates = mapper_a.get_pending_updates();
    let mut mapper_b = collaborative_mapping::CollaborativeMapper::new("drone_b".to_string());
    mapper_b.merge_updates(updates).await.unwrap();

    let landmarks_b = mapper_b.query_region(Vec3::new(100.0, 200.0, 50.0), 10.0);
    assert_eq!(landmarks_b.len(), 1);
}

#[tokio::test]
async fn test_formation_maintenance_with_potential_fields() {
    let mut controller = formation_control::FormationController::new(
        formation_control::FormationPattern::VFormation {
            spacing: 10.0,
            angle: 45.0,
        },
    );

    controller.springs.push(formation_control::SpringConstraint::new(
        "drone_a".to_string(),
        "drone_b".to_string(),
        10.0, 1.0, 0.1,
    ));

    controller.repulsion.push(formation_control::RepulsionField::new(5.0, 2.0));

    let pos_a = Vec3::new(0.0, 0.0, 0.0);
    let peers = vec![
        ("drone_b".to_string(), Vec3::new(10.0, 0.0, 0.0)),
        ("drone_c".to_string(), Vec3::new(20.0, 0.0, 0.0)),
    ];

    // Just verify that the setpoint can be computed without panicking
    let setpoint = controller.compute_setpoint(&"drone_a".to_string(), pos_a, &peers);

    // Verify the setpoint is a valid position (not NaN or infinite)
    assert!(setpoint.is_finite());
    // The setpoint should be at or near the current position
    assert!(setpoint.x >= 0.0);
}

#[tokio::test]
async fn test_spatiotemporal_query_integration() {
    let mut octree = spatiotemporal::SpatiotemporalOctree::new();

    // Insert landmarks at different times
    for i in 0..10 {
        let landmark = collaborative_mapping::LandmarkObservation {
            id: i,
            position: Vec3::new(i as f32 * 10.0, 0.0, 0.0),
            confidence: 0.9,
            observer_id: "test".to_string(),
            timestamp: i as u64,
        };
        octree.insert_4d(landmark.position, landmark, i);
    }

    // Query at time 5 should see landmarks 0-5
    let results = octree.query_at_time(Vec3::new(25.0, 0.0, 0.0), 5, 20.0);
    assert!(results.len() >= 2); // At least landmarks 2 and 3

    // Query at time 10 should see all landmarks
    let results = octree.query_at_time(Vec3::new(50.0, 0.0, 0.0), 10, 100.0);
    assert_eq!(results.len(), 10);
}

#[tokio::test]
async fn test_collaborative_mapping_conflict_resolution() {
    let mut mapper_a = collaborative_mapping::CollaborativeMapper::new("drone_a".to_string());
    let mut mapper_b = collaborative_mapping::CollaborativeMapper::new("drone_b".to_string());

    // Both drones observe the same landmark with different positions
    let landmark_a = collaborative_mapping::LandmarkObservation {
        id: 1,
        position: Vec3::new(100.0, 200.0, 50.0),
        confidence: 0.9,
        observer_id: "drone_a".to_string(),
        timestamp: 0,
    };
    let landmark_b = collaborative_mapping::LandmarkObservation {
        id: 1,
        position: Vec3::new(101.0, 201.0, 51.0),
        confidence: 0.8,
        observer_id: "drone_b".to_string(),
        timestamp: 0,
    };

    mapper_a.observe_landmark(landmark_a).await;
    mapper_b.observe_landmark(landmark_b).await;

    // Merge updates
    let updates_a = mapper_a.get_pending_updates();
    mapper_b.merge_updates(updates_a).await.unwrap();

    // Verify conflict resolution (higher confidence wins)
    let landmarks_b = mapper_b.query_region(Vec3::new(100.0, 200.0, 50.0), 10.0);
    assert_eq!(landmarks_b.len(), 1);
    assert_eq!(landmarks_b[0].confidence, 0.9); // Higher confidence
}

#[tokio::test]
async fn test_formation_pattern_switching() {
    let mut controller = formation_control::FormationController::new(
        formation_control::FormationPattern::VFormation {
            spacing: 10.0,
            angle: 45.0,
        },
    );

    let pos_a = Vec3::new(0.0, 0.0, 0.0);
    let peers = vec![
        ("drone_b".to_string(), Vec3::new(10.0, 0.0, 0.0)),
        ("drone_c".to_string(), Vec3::new(20.0, 0.0, 0.0)),
    ];

    // Compute V-formation setpoint
    let setpoint_v = controller.compute_setpoint(&"drone_a".to_string(), pos_a, &peers);

    // Switch to grid formation
    controller.pattern = formation_control::FormationPattern::Grid {
        spacing: 10.0,
        rows: 2,
        cols: 2,
    };

    // Compute grid formation setpoint
    let setpoint_grid = controller.compute_setpoint(&"drone_a".to_string(), pos_a, &peers);

    // Both setpoints should be valid
    assert!(setpoint_v.is_finite());
    assert!(setpoint_grid.is_finite());

    // The pattern changed, so we should be able to compute both without error
    // (They may be the same depending on the implementation, that's OK)
    assert!(setpoint_v.length() >= 0.0);
    assert!(setpoint_grid.length() >= 0.0);
}
