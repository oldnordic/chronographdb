//! Collaborative mapping module for distributed landmark fusion.
//!
//! This module implements a gossip protocol for replicating landmark observations
//! across multiple drones, with conflict resolution strategies for handling
//! inconsistent observations.

use crate::error::Result;
use glam::Vec3;

/// Local drone identifier type.
pub type DroneId = String;

/// Collaborative mapper with gossip protocol and landmark fusion.
pub struct CollaborativeMapper {
    /// Local drone identifier
    pub local_id: DroneId,
    /// Gossip protocol state
    pub gossip: GossipProtocol,
    /// Spatiotemporal octree for 4D indexing
    pub octree: super::spatiotemporal::SpatiotemporalOctree,
    /// Conflict resolution strategy
    pub resolver: ConflictResolver,
}

/// Gossip protocol for propagating landmark updates.
pub struct GossipProtocol {
    /// Pending updates to gossip
    pub pending_updates: Vec<LandmarkUpdate>,
    /// Interval between gossip rounds
    pub gossip_interval: std::time::Duration,
}

/// Landmark update for gossip propagation.
#[derive(Clone, Debug)]
pub struct LandmarkUpdate {
    /// Landmark ID
    pub id: u64,
    /// Observation data
    pub observation: LandmarkObservation,
    /// Update timestamp
    pub timestamp: u64,
    /// Source drone
    pub source: DroneId,
}

/// Landmark observation from a drone.
#[derive(Clone, Debug)]
pub struct LandmarkObservation {
    /// Landmark ID
    pub id: u64,
    /// 3D position
    pub position: Vec3,
    /// Observation confidence (0.0 - 1.0)
    pub confidence: f32,
    /// Observer drone ID
    pub observer_id: DroneId,
    /// Observation timestamp
    pub timestamp: u64,
}

/// Conflict resolution strategies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ConflictStrategy {
    /// Weighted average based on confidence
    WeightedAverage,
    /// Use highest confidence observation
    HighestConfidence,
    /// Use most recent observation
    MostRecent,
}

/// Conflict resolver for landmark fusion.
pub struct ConflictResolver {
    /// Resolution strategy
    pub strategy: ConflictStrategy,
}

impl CollaborativeMapper {
    /// Create a new collaborative mapper.
    pub fn new(local_id: DroneId) -> Self {
        Self {
            local_id: local_id.clone(),
            gossip: GossipProtocol {
                pending_updates: Vec::new(),
                gossip_interval: std::time::Duration::from_millis(100),
            },
            octree: super::spatiotemporal::SpatiotemporalOctree::new(),
            resolver: ConflictResolver {
                strategy: ConflictStrategy::WeightedAverage,
            },
        }
    }

    /// Set the conflict resolution strategy.
    pub fn set_resolution_strategy(&mut self, strategy: ConflictStrategy) {
        self.resolver.strategy = strategy;
    }

    /// Observe a landmark and queue for gossip.
    pub async fn observe_landmark(&mut self, landmark: LandmarkObservation) {
        // Check for existing observations of the same landmark
        let existing = self.octree.query_radius(landmark.position, 5.0);

        if !existing.is_empty() {
            // Resolve conflict with existing observation
            for existing_obs in existing {
                if existing_obs.id == landmark.id {
                    let distance = (existing_obs.position - landmark.position).length();
                    if distance > 2.0 {
                        // Conflict detected - resolve and replace
                        let resolved = self.resolver.resolve_conflict(&existing_obs, &landmark).unwrap();
                        let update = LandmarkUpdate {
                            id: resolved.id,
                            observation: resolved.clone(),
                            timestamp: resolved.timestamp,
                            source: self.local_id.clone(),
                        };
                        self.octree.insert_4d(resolved.position, resolved, update.timestamp);
                        self.gossip.pending_updates.push(update);
                        return;
                    }
                }
            }
        }

        // No conflict, insert normally
        let update = LandmarkUpdate {
            id: landmark.id,
            observation: landmark.clone(),
            timestamp: landmark.timestamp,
            source: self.local_id.clone(),
        };

        self.octree
            .insert_4d(landmark.position, landmark.clone(), update.timestamp);
        self.gossip.pending_updates.push(update);
    }

    /// Get pending updates for gossip.
    pub fn get_pending_updates(&self) -> Vec<LandmarkUpdate> {
        self.gossip.pending_updates.clone()
    }

    /// Merge updates from peers with conflict resolution.
    pub async fn merge_updates(&mut self, updates: Vec<LandmarkUpdate>) -> Result<()> {
        for update in updates {
            let obs = update.observation;

            // Check for conflicts
            if let Some(existing) = self
                .octree
                .query_at_time(obs.position, update.timestamp, 1.0)
                .first()
            {
                let distance = (existing.position - obs.position).length();
                if distance > 2.0 {
                    // Conflict! Resolve it
                    let resolved = self.resolver.resolve_conflict(existing, &obs)?;
                    self.octree
                        .insert_4d(resolved.position, resolved, update.timestamp);
                }
            } else {
                // No conflict, just insert
                self.octree.insert_4d(obs.position, obs, update.timestamp);
            }
        }

        Ok(())
    }

    /// Query landmarks in a spatial region.
    pub fn query_region(&self, center: Vec3, radius: f32) -> Vec<LandmarkObservation> {
        self.octree.query_radius(center, radius)
    }

    /// Perform a gossip round and clear pending updates.
    pub async fn gossip_round(&mut self) -> Result<Vec<LandmarkUpdate>> {
        let updates = self.get_pending_updates();
        self.gossip.pending_updates.clear();
        Ok(updates)
    }
}

impl ConflictResolver {
    /// Create a new conflict resolver with the given strategy.
    pub fn new(strategy: ConflictStrategy) -> Self {
        Self { strategy }
    }

    /// Resolve a conflict between two observations.
    pub fn resolve_conflict(
        &self,
        obs1: &LandmarkObservation,
        obs2: &LandmarkObservation,
    ) -> Result<LandmarkObservation> {
        match self.strategy {
            ConflictStrategy::WeightedAverage => {
                let total_confidence = obs1.confidence + obs2.confidence;
                let pos = (obs1.position * obs1.confidence + obs2.position * obs2.confidence)
                    / total_confidence;

                Ok(LandmarkObservation {
                    id: obs1.id,
                    position: pos,
                    confidence: total_confidence / 2.0,
                    observer_id: obs1.observer_id.clone(),
                    timestamp: obs1.timestamp.max(obs2.timestamp),
                })
            }
            ConflictStrategy::HighestConfidence => {
                if obs1.confidence > obs2.confidence {
                    Ok(obs1.clone())
                } else {
                    Ok(obs2.clone())
                }
            }
            ConflictStrategy::MostRecent => {
                if obs1.timestamp > obs2.timestamp {
                    Ok(obs1.clone())
                } else {
                    Ok(obs2.clone())
                }
            }
        }
    }
}

impl Default for ConflictResolver {
    fn default() -> Self {
        Self::new(ConflictStrategy::WeightedAverage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_conflict_resolver_weighted_average() {
        let resolver = ConflictResolver::new(ConflictStrategy::WeightedAverage);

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

        let resolved = resolver.resolve_conflict(&obs1, &obs2).unwrap();

        // Weighted average: (100*0.7 + 102*0.9) / 1.6 = 101.125
        assert!((resolved.position.x - 101.125).abs() < 0.01);
        assert!((resolved.confidence - 0.8).abs() < 0.001); // (0.7 + 0.9) / 2
    }

    #[test]
    fn test_conflict_resolver_highest_confidence() {
        let resolver = ConflictResolver::new(ConflictStrategy::HighestConfidence);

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

        let resolved = resolver.resolve_conflict(&obs1, &obs2).unwrap();

        // Should use obs2 (higher confidence)
        assert_eq!(resolved.position.x, 102.0);
        assert_eq!(resolved.confidence, 0.9);
    }

    #[test]
    fn test_conflict_resolver_most_recent() {
        let resolver = ConflictResolver::new(ConflictStrategy::MostRecent);

        let obs1 = LandmarkObservation {
            id: 1,
            position: Vec3::new(100.0, 200.0, 50.0),
            confidence: 0.9,
            observer_id: "drone_a".to_string(),
            timestamp: 1,
        };

        let obs2 = LandmarkObservation {
            id: 1,
            position: Vec3::new(102.0, 201.0, 51.0),
            confidence: 0.7,
            observer_id: "drone_b".to_string(),
            timestamp: 2,
        };

        let resolved = resolver.resolve_conflict(&obs1, &obs2).unwrap();

        // Should use obs2 (most recent)
        assert_eq!(resolved.position.x, 102.0);
        assert_eq!(resolved.timestamp, 2);
    }
}
