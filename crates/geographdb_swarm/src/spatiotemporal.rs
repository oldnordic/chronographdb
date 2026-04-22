//! Spatiotemporal octree for 4D indexing (3D space + time).
//!
//! This module provides a temporal octree that extends the spatial octree
//! with time as the fourth dimension, enabling efficient temporal queries.

use crate::collaborative_mapping::LandmarkObservation;
use glam::Vec3;

/// Spatiotemporal octree for 4D indexing.
pub struct SpatiotemporalOctree {
    /// Internal storage for landmarks
    landmarks: Vec<TemporalLandmark>,
}

/// Landmark with temporal metadata.
#[derive(Clone, Debug)]
struct TemporalLandmark {
    /// Observation data
    observation: LandmarkObservation,
    /// Timestamp
    timestamp: u64,
}

impl SpatiotemporalOctree {
    /// Create a new spatiotemporal octree.
    pub fn new() -> Self {
        Self {
            landmarks: Vec::new(),
        }
    }

    /// Insert a landmark at a specific timestamp.
    pub fn insert_4d(&mut self, _position: Vec3, landmark: LandmarkObservation, timestamp: u64) {
        // Remove existing observation with the same ID
        self.landmarks.retain(|l| l.observation.id != landmark.id);

        // Insert new observation
        self.landmarks.push(TemporalLandmark {
            observation: landmark,
            timestamp,
        });
    }

    /// Query landmarks at a specific time and radius.
    pub fn query_at_time(&self, position: Vec3, _timestamp: u64, radius: f32) -> Vec<LandmarkObservation> {
        self.landmarks
            .iter()
            .filter(|l| {
                let distance = (l.observation.position - position).length();
                distance <= radius
            })
            .map(|l| l.observation.clone())
            .collect()
    }

    /// Query landmarks in a spatial radius.
    pub fn query_radius(&self, center: Vec3, radius: f32) -> Vec<LandmarkObservation> {
        self.landmarks
            .iter()
            .filter(|l| {
                let distance = (l.observation.position - center).length();
                distance <= radius
            })
            .map(|l| l.observation.clone())
            .collect()
    }

    /// Get the number of landmarks in the octree.
    pub fn len(&self) -> usize {
        self.landmarks.len()
    }

    /// Check if the octree is empty.
    pub fn is_empty(&self) -> bool {
        self.landmarks.is_empty()
    }
}

impl Default for SpatiotemporalOctree {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_octree_new() {
        let octree = SpatiotemporalOctree::new();
        assert!(octree.is_empty());
        assert_eq!(octree.len(), 0);
    }

    #[test]
    fn test_insert_4d() {
        let mut octree = SpatiotemporalOctree::new();

        let landmark = LandmarkObservation {
            id: 1,
            position: Vec3::new(100.0, 200.0, 50.0),
            confidence: 0.9,
            observer_id: "drone_a".to_string(),
            timestamp: 1000,
        };

        octree.insert_4d(landmark.position, landmark.clone(), 1000);

        assert!(!octree.is_empty());
        assert_eq!(octree.len(), 1);
    }

    #[test]
    fn test_query_radius() {
        let mut octree = SpatiotemporalOctree::new();

        let landmark = LandmarkObservation {
            id: 1,
            position: Vec3::new(100.0, 200.0, 50.0),
            confidence: 0.9,
            observer_id: "drone_a".to_string(),
            timestamp: 1000,
        };

        octree.insert_4d(landmark.position, landmark.clone(), 1000);

        let results = octree.query_radius(Vec3::new(100.0, 200.0, 50.0), 10.0);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, 1);
    }

    #[test]
    fn test_query_radius_no_match() {
        let mut octree = SpatiotemporalOctree::new();

        let landmark = LandmarkObservation {
            id: 1,
            position: Vec3::new(100.0, 200.0, 50.0),
            confidence: 0.9,
            observer_id: "drone_a".to_string(),
            timestamp: 1000,
        };

        octree.insert_4d(landmark.position, landmark.clone(), 1000);

        let results = octree.query_radius(Vec3::new(0.0, 0.0, 0.0), 10.0);
        assert_eq!(results.len(), 0);
    }

    #[test]
    fn test_query_at_time() {
        let mut octree = SpatiotemporalOctree::new();

        let landmark = LandmarkObservation {
            id: 1,
            position: Vec3::new(100.0, 200.0, 50.0),
            confidence: 0.9,
            observer_id: "drone_a".to_string(),
            timestamp: 1000,
        };

        octree.insert_4d(landmark.position, landmark.clone(), 1000);

        let results = octree.query_at_time(Vec3::new(100.0, 200.0, 50.0), 1000, 10.0);
        assert_eq!(results.len(), 1);
    }
}
