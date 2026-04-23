use crate::{TaskId, DroneId};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::time::Duration;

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
}
