use crate::{TaskId, DroneId};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// A bid submitted by a drone for a task assignment.
///
/// # Field Semantics
///
/// - `battery_cost`: Expected battery consumption (0.0 = none, 1.0 = full discharge)
/// - `time_estimate`: Estimated duration to complete the task (must be > 0)
/// - `confidence": Bidder's confidence in successful completion (0.0 = guessing, 1.0 = certain)
/// - `opportunity_cost`: Cost of not accepting other tasks (0.0 = no alternative, 1.0 = high-value alternatives)
/// - `current_battery`: Current battery level (0.0 = empty, 1.0 = full)
///
/// # Validation
///
/// All floating-point fields must be in the range [0.0, 1.0] except `time_estimate` which must be > 0.
/// Use the `new()` constructor for validation or `is_valid()` to check existing instances.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TaskBid {
    pub task_id: TaskId,
    pub drone_id: DroneId,
    pub battery_cost: f32,
    pub time_estimate: Duration,
    pub confidence: f32,
    pub opportunity_cost: f32,
    pub justification: BidJustification,
    pub current_position: Vec3,
    pub current_battery: f32,
}

impl TaskBid {
    /// Creates a new TaskBid with validation.
    ///
    /// # Errors
    ///
    /// Returns an error if any field is out of bounds:
    /// - `battery_cost`, `confidence`, `opportunity_cost`, `current_battery`: must be in [0.0, 1.0]
    /// - `time_estimate`: must be > 0
    ///
    /// # Example
    ///
    /// ```rust
    /// # use geographdb_task_distribution::bidding::{TaskBid, BidJustification};
    /// # use std::time::Duration;
    /// # use glam::Vec3;
    /// let bid = TaskBid::new(
    ///     "task_1".to_string(),
    ///     "drone_1".to_string(),
    ///     0.3,
    ///     Duration::from_secs(600),
    ///     0.85,
    ///     0.2,
    ///     BidJustification::Proximity { distance: 150.0 },
    ///     Vec3::new(100.0, 200.0, 50.0),
    ///     0.7,
    /// )?;
    /// # Ok::<(), anyhow::Error>(())
    /// ```
    pub fn new(
        task_id: TaskId,
        drone_id: DroneId,
        battery_cost: f32,
        time_estimate: Duration,
        confidence: f32,
        opportunity_cost: f32,
        justification: BidJustification,
        current_position: Vec3,
        current_battery: f32,
    ) -> anyhow::Result<Self> {
        let bid = TaskBid {
            task_id,
            drone_id,
            battery_cost,
            time_estimate,
            confidence,
            opportunity_cost,
            justification,
            current_position,
            current_battery,
        };

        if !bid.is_valid() {
            anyhow::bail!("Invalid TaskBid: fields out of bounds");
        }

        Ok(bid)
    }

    /// Checks if all bid fields are within valid bounds.
    ///
    /// # Validation Rules
    ///
    /// - `battery_cost`: [0.0, 1.0]
    /// - `current_battery`: [0.0, 1.0]
    /// - `confidence`: [0.0, 1.0]
    /// - `opportunity_cost`: [0.0, 1.0]
    /// - `time_estimate`: > 0
    pub fn is_valid(&self) -> bool {
        let normalized_fields_valid = self.battery_cost >= 0.0
            && self.battery_cost <= 1.0
            && self.current_battery >= 0.0
            && self.current_battery <= 1.0
            && self.confidence >= 0.0
            && self.confidence <= 1.0
            && self.opportunity_cost >= 0.0
            && self.opportunity_cost <= 1.0;

        let time_valid = self.time_estimate.as_secs_f32() > 0.0;

        normalized_fields_valid && time_valid
    }
}

/// The rationale behind a drone's bid for a task.
///
/// Each variant captures a different dimension of the drone's suitability:
///
/// # Variants
///
/// - `Proximity`: Spatial distance to task location (lower is better)
/// - `Capability`: Available sensor/fan-out capabilities
/// - `Availability`: Current workload (queue depth)
/// - `TerrainFamiliarity`: Whether the drone has prior knowledge of the region
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum BidJustification {
    Proximity { distance: f32 },
    Capability { available_sensors: Vec<String> },
    Availability { queue_depth: usize },
    TerrainFamiliarity { region_known: bool },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_task_bid_creation() {
        let bid = TaskBid {
            task_id: "task_1".to_string(),
            drone_id: "drone_1".to_string(),
            battery_cost: 0.3,
            time_estimate: Duration::from_secs(600),
            confidence: 0.85,
            opportunity_cost: 0.2,
            justification: BidJustification::Proximity { distance: 150.0 },
            current_position: Vec3::new(100.0, 200.0, 50.0),
            current_battery: 0.7,
        };

        assert_eq!(bid.task_id, "task_1");
        assert_eq!(bid.confidence, 0.85);
        assert!(matches!(bid.justification, BidJustification::Proximity { .. }));
    }

    #[test]
    fn test_bid_justification_variants() {
        let prox = BidJustification::Proximity { distance: 100.0 };
        let cap = BidJustification::Capability {
            available_sensors: vec!["camera".to_string(), "lidar".to_string()],
        };
        let avail = BidJustification::Availability { queue_depth: 0 };
        let terrain = BidJustification::TerrainFamiliarity { region_known: true };

        assert!(matches!(prox, BidJustification::Proximity { .. }));
        assert!(matches!(cap, BidJustification::Capability { .. }));
        assert!(matches!(avail, BidJustification::Availability { .. }));
        assert!(matches!(terrain, BidJustification::TerrainFamiliarity { .. }));
    }

    #[test]
    fn test_bid_serialization() {
        let bid = TaskBid {
            task_id: "task_1".to_string(),
            drone_id: "drone_1".to_string(),
            battery_cost: 0.3,
            time_estimate: Duration::from_secs(600),
            confidence: 0.85,
            opportunity_cost: 0.2,
            justification: BidJustification::Proximity { distance: 150.0 },
            current_position: Vec3::new(100.0, 200.0, 50.0),
            current_battery: 0.7,
        };

        let serialized = serde_json::to_string(&bid).unwrap();
        let deserialized: TaskBid = serde_json::from_str(&serialized).unwrap();

        assert_eq!(bid.task_id, deserialized.task_id);
        assert_eq!(bid.confidence, deserialized.confidence);
        assert_eq!(bid.battery_cost, deserialized.battery_cost);
    }

    #[test]
    fn test_bid_validation() {
        // Valid bid
        let valid_bid = TaskBid {
            task_id: "task_1".to_string(),
            drone_id: "drone_1".to_string(),
            battery_cost: 0.5,
            time_estimate: Duration::from_secs(600),
            confidence: 0.8,
            opportunity_cost: 0.3,
            justification: BidJustification::Proximity { distance: 100.0 },
            current_position: Vec3::new(0.0, 0.0, 0.0),
            current_battery: 0.9,
        };
        assert!(valid_bid.is_valid());

        // Invalid: battery_cost > 1.0
        let invalid_bid = TaskBid {
            battery_cost: 1.5,
            ..valid_bid.clone()
        };
        assert!(!invalid_bid.is_valid());

        // Invalid: confidence < 0.0
        let invalid_bid = TaskBid {
            confidence: -0.1,
            ..valid_bid.clone()
        };
        assert!(!invalid_bid.is_valid());

        // Invalid: time_estimate = 0
        let invalid_bid = TaskBid {
            time_estimate: Duration::from_secs(0),
            ..valid_bid.clone()
        };
        assert!(!invalid_bid.is_valid());

        // Invalid: current_battery > 1.0
        let invalid_bid = TaskBid {
            current_battery: 1.2,
            ..valid_bid.clone()
        };
        assert!(!invalid_bid.is_valid());

        // Invalid: opportunity_cost < 0.0
        let invalid_bid = TaskBid {
            opportunity_cost: -0.1,
            ..valid_bid
        };
        assert!(!invalid_bid.is_valid());
    }

    #[test]
    fn test_bid_constructor() {
        // Valid construction
        let result = TaskBid::new(
            "task_1".to_string(),
            "drone_1".to_string(),
            0.3,
            Duration::from_secs(600),
            0.85,
            0.2,
            BidJustification::Proximity { distance: 150.0 },
            Vec3::new(100.0, 200.0, 50.0),
            0.7,
        );
        assert!(result.is_ok());
        assert!(result.unwrap().is_valid());

        // Invalid: battery_cost out of range
        let result = TaskBid::new(
            "task_1".to_string(),
            "drone_1".to_string(),
            1.5,  // Invalid
            Duration::from_secs(600),
            0.85,
            0.2,
            BidJustification::Proximity { distance: 150.0 },
            Vec3::new(100.0, 200.0, 50.0),
            0.7,
        );
        assert!(result.is_err());

        // Invalid: time_estimate = 0
        let result = TaskBid::new(
            "task_1".to_string(),
            "drone_1".to_string(),
            0.3,
            Duration::from_secs(0),  // Invalid
            0.85,
            0.2,
            BidJustification::Proximity { distance: 150.0 },
            Vec3::new(100.0, 200.0, 50.0),
            0.7,
        );
        assert!(result.is_err());
    }
}
