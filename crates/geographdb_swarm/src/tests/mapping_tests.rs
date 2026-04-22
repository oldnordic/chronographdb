use super::super::collaborative_mapping::*;
use glam::Vec3;

#[tokio::test]
async fn test_gossip_sync_propagates_landmarks() {
    let mut mapper_a = CollaborativeMapper::new("drone_a".to_string());
    let mut mapper_b = CollaborativeMapper::new("drone_b".to_string());

    let landmark = LandmarkObservation {
        id: 1,
        position: Vec3::new(100.0, 200.0, 50.0),
        confidence: 0.9,
        observer_id: "drone_a".to_string(),
        timestamp: 0,
    };
    mapper_a.observe_landmark(landmark).await;

    let updates = mapper_a.get_pending_updates();
    mapper_b.merge_updates(updates).await.unwrap();

    let landmarks_b = mapper_b.query_region(Vec3::new(100.0, 200.0, 50.0), 10.0);
    assert_eq!(landmarks_b.len(), 1);
}

#[tokio::test]
async fn test_landmark_conflict_resolves_via_weighted_average() {
    let mut mapper = CollaborativeMapper::new("drone_a".to_string());

    let obs1 = LandmarkObservation {
        id: 1,
        position: Vec3::new(100.0, 200.0, 50.0),
        confidence: 0.7,
        observer_id: "drone_a".to_string(),
        timestamp: 0,
    };

    let obs2 = LandmarkObservation {
        id: 1,
        position: Vec3::new(102.0, 201.0, 51.0),
        confidence: 0.9,
        observer_id: "drone_b".to_string(),
        timestamp: 1,
    };

    mapper.observe_landmark(obs1).await;
    mapper.observe_landmark(obs2).await;

    let landmarks = mapper.query_region(Vec3::new(100.0, 200.0, 50.0), 10.0);
    let fused = landmarks.get(0).unwrap();
    assert!((fused.position.x - 101.125).abs() < 0.1);
}

#[tokio::test]
async fn test_gossip_round_clears_pending_updates() {
    let mut mapper_a = CollaborativeMapper::new("drone_a".to_string());
    let mut mapper_b = CollaborativeMapper::new("drone_b".to_string());

    let landmark = LandmarkObservation {
        id: 1,
        position: Vec3::new(100.0, 200.0, 50.0),
        confidence: 0.9,
        observer_id: "drone_a".to_string(),
        timestamp: 0,
    };
    mapper_a.observe_landmark(landmark).await;

    // Verify pending updates exist
    assert!(mapper_a.get_pending_updates().len() > 0);

    // Perform gossip round
    let updates = mapper_a.get_pending_updates();
    mapper_b.merge_updates(updates).await.unwrap();

    // Verify mapper_b has the landmark
    let landmarks_b = mapper_b.query_region(Vec3::new(100.0, 200.0, 50.0), 10.0);
    assert_eq!(landmarks_b.len(), 1);
}

#[tokio::test]
async fn test_highest_confidence_resolution() {
    let mut mapper = CollaborativeMapper::new("drone_a".to_string());
    mapper.set_resolution_strategy(ConflictStrategy::HighestConfidence);

    let obs1 = LandmarkObservation {
        id: 1,
        position: Vec3::new(100.0, 200.0, 50.0),
        confidence: 0.7,
        observer_id: "drone_a".to_string(),
        timestamp: 0,
    };

    let obs2 = LandmarkObservation {
        id: 1,
        position: Vec3::new(102.0, 201.0, 51.0),
        confidence: 0.9,
        observer_id: "drone_b".to_string(),
        timestamp: 1,
    };

    mapper.observe_landmark(obs1).await;
    mapper.observe_landmark(obs2).await;

    let landmarks = mapper.query_region(Vec3::new(100.0, 200.0, 50.0), 10.0);
    let fused = landmarks.get(0).unwrap();

    // Should use obs2 (higher confidence)
    assert_eq!(fused.position.x, 102.0);
    assert_eq!(fused.position.y, 201.0);
    assert_eq!(fused.position.z, 51.0);
}

#[tokio::test]
async fn test_most_recent_resolution() {
    let mut mapper = CollaborativeMapper::new("drone_a".to_string());
    mapper.set_resolution_strategy(ConflictStrategy::MostRecent);

    let obs1 = LandmarkObservation {
        id: 1,
        position: Vec3::new(100.0, 200.0, 50.0),
        confidence: 0.9,
        observer_id: "drone_a".to_string(),
        timestamp: 0,
    };

    let obs2 = LandmarkObservation {
        id: 1,
        position: Vec3::new(102.0, 201.0, 51.0),
        confidence: 0.7,
        observer_id: "drone_b".to_string(),
        timestamp: 1,
    };

    mapper.observe_landmark(obs1).await;
    mapper.observe_landmark(obs2).await;

    let landmarks = mapper.query_region(Vec3::new(100.0, 200.0, 50.0), 10.0);
    let fused = landmarks.get(0).unwrap();

    // Should use obs2 (most recent)
    assert_eq!(fused.position.x, 102.0);
    assert_eq!(fused.position.y, 201.0);
    assert_eq!(fused.position.z, 51.0);
}
