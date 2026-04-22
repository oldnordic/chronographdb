//! Spatiotemporal octree for 4D indexing (3D space + time).
//!
//! This module provides a temporal octree that extends the spatial octree
//! with time as the fourth dimension, enabling efficient temporal queries.

use crate::collaborative_mapping::LandmarkObservation;
use glam::Vec3;
use std::collections::BTreeMap;

pub type Timestamp = u64;

/// Spatiotemporal octree for 4D indexing.
pub struct SpatiotemporalOctree {
    /// Current spatial state (most recent snapshot)
    pub spatial: Vec<SpatialLandmark>,
    /// Temporal versions indexed by timestamp
    pub temporal: BTreeMap<Timestamp, OctreeVersion>,
    /// Current time
    pub current_time: Timestamp,
}

/// Landmark with spatial position.
#[derive(Clone, Debug)]
struct SpatialLandmark {
    /// Observation data
    observation: LandmarkObservation,
    /// Spatial position (cached for queries)
    position: Vec3,
}

/// A version of the octree at a specific point in time.
pub struct OctreeVersion {
    /// Snapshot of all landmarks at this time
    pub snapshot: Vec<SpatialLandmark>,
    /// Delta from previous version
    pub delta: VersionDelta,
    /// Vector clock for ordering
    pub vector_clock: u64,
}

/// Delta between two temporal versions.
pub enum VersionDelta {
    /// Insert a new landmark
    Insert { pos: Vec3, landmark: LandmarkObservation },
    /// Update an existing landmark's position
    Update { landmark_id: u64, old_pos: Vec3, new_pos: Vec3 },
    /// Remove a landmark
    Remove { landmark_id: u64, pos: Vec3 },
}

/// Temporal diff between two time points.
pub struct TemporalDiff {
    /// Landmarks added between t1 and t2
    pub added: Vec<LandmarkObservation>,
    /// Landmarks removed between t1 and t2
    pub removed: Vec<LandmarkObservation>,
    /// Landmarks modified (old, new) between t1 and t2
    pub modified: Vec<(LandmarkObservation, LandmarkObservation)>,
}

impl SpatiotemporalOctree {
    /// Create a new spatiotemporal octree.
    pub fn new() -> Self {
        Self {
            spatial: Vec::new(),
            temporal: BTreeMap::new(),
            current_time: 0,
        }
    }

    /// Insert a landmark at a specific timestamp (4D insertion).
    pub fn insert_4d(&mut self, pos: Vec3, landmark: LandmarkObservation, time: Timestamp) {
        // Remove existing observation with the same ID
        let old_pos = self.spatial.iter()
            .find(|sl| sl.observation.id == landmark.id)
            .map(|sl| sl.position);

        // Insert or update in spatial index
        if let Some(idx) = self.spatial.iter().position(|sl| sl.observation.id == landmark.id) {
            // Update existing landmark
            let delta = if let Some(old) = old_pos {
                VersionDelta::Update {
                    landmark_id: landmark.id,
                    old_pos: old,
                    new_pos: pos,
                }
            } else {
                VersionDelta::Insert {
                    pos,
                    landmark: landmark.clone(),
                }
            };

            self.spatial[idx] = SpatialLandmark {
                observation: landmark.clone(),
                position: pos,
            };

            let version = OctreeVersion {
                snapshot: self.spatial.clone(),
                delta,
                vector_clock: self.current_time,
            };

            self.temporal.insert(time, version);
        } else {
            // Insert new landmark
            self.spatial.push(SpatialLandmark {
                observation: landmark.clone(),
                position: pos,
            });

            let version = OctreeVersion {
                snapshot: self.spatial.clone(),
                delta: VersionDelta::Insert {
                    pos,
                    landmark: landmark.clone(),
                },
                vector_clock: self.current_time,
            };

            self.temporal.insert(time, version);
        }

        self.current_time = time;
    }

    /// Query landmarks at a specific time within a radius.
    pub fn query_at_time(&self, pos: Vec3, time: Timestamp, radius: f32) -> Vec<LandmarkObservation> {
        // Find the most recent version at or before the given time
        let version = match self.temporal.range(..=time).next_back() {
            Some((_, v)) => &v.snapshot,
            None => return Vec::new(), // No versions before this time
        };

        version
            .iter()
            .filter(|sl| {
                let distance = (sl.position - pos).length();
                distance <= radius
            })
            .map(|sl| sl.observation.clone())
            .collect()
    }

    /// Query landmarks in a spatial radius (current state).
    pub fn query_radius(&self, pos: Vec3, radius: f32) -> Vec<LandmarkObservation> {
        self.spatial
            .iter()
            .filter(|sl| {
                let distance = (sl.position - pos).length();
                distance <= radius
            })
            .map(|sl| sl.observation.clone())
            .collect()
    }

    /// Compute temporal diff between two time points.
    pub fn temporal_diff(&self, center: Vec3, radius: f32, t1: Timestamp, t2: Timestamp) -> TemporalDiff {
        let v1 = self.query_at_time(center, t1, radius);
        let v2 = self.query_at_time(center, t2, radius);

        let added: Vec<_> = v2.iter()
            .filter(|l2| !v1.iter().any(|l1| l1.id == l2.id))
            .cloned()
            .collect();

        let removed: Vec<_> = v1.iter()
            .filter(|l1| !v2.iter().any(|l2| l2.id == l1.id))
            .cloned()
            .collect();

        let modified: Vec<_> = v2.iter()
            .filter_map(|l2| {
                v1.iter()
                    .find(|l1| l1.id == l2.id && (l1.position - l2.position).length() > 0.1)
                    .map(|l1| (l1.clone(), l2.clone()))
            })
            .collect();

        TemporalDiff { added, removed, modified }
    }

    /// Get the history of a specific landmark across all time points.
    pub fn landmark_history(&self, landmark_id: u64) -> Vec<LandmarkObservation> {
        self.temporal.values()
            .filter_map(|version| {
                version.snapshot.iter()
                    .find(|sl| sl.observation.id == landmark_id)
                    .map(|sl| sl.observation.clone())
            })
            .collect()
    }

    /// Get the number of landmarks in the current spatial state.
    pub fn len(&self) -> usize {
        self.spatial.len()
    }

    /// Check if the octree is empty.
    pub fn is_empty(&self) -> bool {
        self.spatial.is_empty()
    }
}

impl Default for SpatiotemporalOctree {
    fn default() -> Self {
        Self::new()
    }
}
