//! Tests for the 4D spatiotemporal octree module.

use crate::collaborative_mapping::LandmarkObservation;
use crate::spatiotemporal::{SpatiotemporalOctree, TemporalDiff};
use glam::Vec3;

#[test]
fn insert_4d_creates_temporal_version() {
    let mut octree = SpatiotemporalOctree::new();

    let landmark1 = LandmarkObservation {
        id: 1,
        position: Vec3::new(100.0, 200.0, 50.0),
        confidence: 0.9,
        observer_id: "drone_a".to_string(),
        timestamp: 1000,
    };

    octree.insert_4d(landmark1.position, landmark1.clone(), 1000);

    // Verify the landmark was inserted spatially
    let results = octree.query_radius(landmark1.position, 10.0);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].id, 1);

    // Insert another landmark at a different time
    let landmark2 = LandmarkObservation {
        id: 2,
        position: Vec3::new(150.0, 250.0, 60.0),
        confidence: 0.8,
        observer_id: "drone_b".to_string(),
        timestamp: 2000,
    };

    octree.insert_4d(landmark2.position, landmark2.clone(), 2000);

    // Verify both landmarks are in the current spatial view
    let all_results = octree.query_radius(Vec3::new(125.0, 225.0, 55.0), 100.0);
    assert_eq!(all_results.len(), 2);

    // Verify temporal versions were created
    assert_eq!(octree.temporal.len(), 2);
}

#[test]
fn query_at_time_returns_correct_landmarks() {
    let mut octree = SpatiotemporalOctree::new();

    // Insert landmark at time 1000
    let landmark1 = LandmarkObservation {
        id: 1,
        position: Vec3::new(100.0, 200.0, 50.0),
        confidence: 0.9,
        observer_id: "drone_a".to_string(),
        timestamp: 1000,
    };

    octree.insert_4d(landmark1.position, landmark1.clone(), 1000);

    // Query at time 1000 should find the landmark
    let results_at_1000 = octree.query_at_time(landmark1.position, 1000, 10.0);
    assert_eq!(results_at_1000.len(), 1);
    assert_eq!(results_at_1000[0].id, 1);

    // Query at time 500 (before insertion) should find nothing
    let results_at_500 = octree.query_at_time(landmark1.position, 500, 10.0);
    assert_eq!(results_at_500.len(), 0);

    // Insert another landmark at time 2000
    let landmark2 = LandmarkObservation {
        id: 2,
        position: Vec3::new(150.0, 250.0, 60.0),
        confidence: 0.8,
        observer_id: "drone_b".to_string(),
        timestamp: 2000,
    };

    octree.insert_4d(landmark2.position, landmark2.clone(), 2000);

    // Query at time 1500 (between insertions) should only find landmark1
    let results_at_1500 = octree.query_at_time(Vec3::new(100.0, 200.0, 50.0), 1500, 10.0);
    assert_eq!(results_at_1500.len(), 1);
    assert_eq!(results_at_1500[0].id, 1);

    // Query at time 2000 should find both landmarks
    let results_at_2000 = octree.query_at_time(Vec3::new(125.0, 225.0, 55.0), 2000, 100.0);
    assert_eq!(results_at_2000.len(), 2);
}

#[test]
fn temporal_diff_detects_changes() {
    let mut octree = SpatiotemporalOctree::new();

    // Insert landmark1 at time 1000
    let landmark1 = LandmarkObservation {
        id: 1,
        position: Vec3::new(100.0, 200.0, 50.0),
        confidence: 0.9,
        observer_id: "drone_a".to_string(),
        timestamp: 1000,
    };

    octree.insert_4d(landmark1.position, landmark1.clone(), 1000);

    // Insert landmark2 at time 2000
    let landmark2 = LandmarkObservation {
        id: 2,
        position: Vec3::new(150.0, 250.0, 60.0),
        confidence: 0.8,
        observer_id: "drone_b".to_string(),
        timestamp: 2000,
    };

    octree.insert_4d(landmark2.position, landmark2.clone(), 2000);

    // Insert landmark3 at time 3000 (will be added)
    let landmark3 = LandmarkObservation {
        id: 3,
        position: Vec3::new(200.0, 300.0, 70.0),
        confidence: 0.7,
        observer_id: "drone_c".to_string(),
        timestamp: 3000,
    };

    octree.insert_4d(landmark3.position, landmark3.clone(), 3000);

    // Query diff between time 1000 and 2000
    let diff_1000_2000 = octree.temporal_diff(
        Vec3::new(125.0, 225.0, 55.0),
        100.0,
        1000,
        2000
    );

    // At time 1000: only landmark1
    // At time 2000: landmark1 and landmark2
    // So landmark2 should be added
    assert_eq!(diff_1000_2000.added.len(), 1);
    assert_eq!(diff_1000_2000.added[0].id, 2);
    assert_eq!(diff_1000_2000.removed.len(), 0);

    // Query diff between time 2000 and 3000
    let diff_2000_3000 = octree.temporal_diff(
        Vec3::new(175.0, 275.0, 65.0),
        100.0,
        2000,
        3000
    );

    // At time 2000: landmark2 (in query range)
    // At time 3000: landmark2 and landmark3
    // So landmark3 should be added
    assert_eq!(diff_2000_3000.added.len(), 1);
    assert_eq!(diff_2000_3000.added[0].id, 3);
    assert_eq!(diff_2000_3000.removed.len(), 0);

    // Test modification detection
    let landmark1_modified = LandmarkObservation {
        id: 1,
        position: Vec3::new(110.0, 210.0, 60.0), // Moved significantly
        confidence: 0.95,
        observer_id: "drone_a".to_string(),
        timestamp: 4000,
    };

    octree.insert_4d(landmark1_modified.position, landmark1_modified.clone(), 4000);

    // Query diff between time 1000 and 4000 for landmark1's region
    let diff_1000_4000 = octree.temporal_diff(
        Vec3::new(105.0, 205.0, 55.0),
        20.0,
        1000,
        4000
    );

    // landmark1 should be detected as modified (moved > 0.1 units)
    assert!(diff_1000_4000.modified.len() > 0);
    assert_eq!(diff_1000_4000.modified[0].0.id, 1);
    assert_eq!(diff_1000_4000.modified[0].1.id, 1);
}
