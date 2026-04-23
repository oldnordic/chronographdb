use crate::{DroneId, BatteryMonitor, BandwidthManager};
use geographdb_task_distribution::{Task, TaskBid, BidJustification};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;
use anyhow::Result;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DroneResources {
    pub drone_id: DroneId,
    pub battery_level: f32,
    pub position: Vec3,
    pub available_bandwidth: f32,
    pub current_task: Option<String>,
}

#[derive(Debug)]
pub struct ResourceCoordinator {
    resources: HashMap<DroneId, DroneResources>,
    battery_monitor: BatteryMonitor,
    bandwidth_manager: BandwidthManager,
}

impl ResourceCoordinator {
    pub fn new() -> Self {
        ResourceCoordinator {
            resources: HashMap::new(),
            battery_monitor: BatteryMonitor::new(),
            bandwidth_manager: BandwidthManager::new(),
        }
    }

    pub async fn update_resources(&mut self, drone_id: DroneId, resources: DroneResources) {
        self.resources.insert(drone_id.clone(), resources.clone());

        // Update battery monitor
        self.battery_monitor.update_level(drone_id.clone(), resources.battery_level);

        // Update bandwidth manager
        self.bandwidth_manager.update_bandwidth(drone_id, resources.available_bandwidth);
    }

    pub fn can_accept_task(&self, drone_id: &DroneId, task: &Task) -> bool {
        if let Some(resources) = self.resources.get(drone_id) {
            // Check battery requirement
            if resources.battery_level < task.requirements.min_battery {
                return false;
            }

            // Check if drone is busy
            if resources.current_task.is_some() {
                return false;
            }

            return true;
        }

        false
    }

    pub async fn compute_bid(&self, drone_id: &DroneId, task: &Task) -> Result<TaskBid> {
        let resources = self.resources.get(drone_id)
            .ok_or_else(|| anyhow::anyhow!("Drone resources not found"))?;

        // Compute battery cost
        let distance = match &task.zone {
            geographdb_task_distribution::SpatialZone::Sphere { center, .. } => {
                (resources.position - *center).length()
            },
            geographdb_task_distribution::SpatialZone::Point { center } => {
                (resources.position - *center).length()
            },
            geographdb_task_distribution::SpatialZone::Region { bounds } => {
                let center = (
                    (bounds.0.x + bounds.1.x) / 2.0,
                    (bounds.0.y + bounds.1.y) / 2.0,
                    (bounds.0.z + bounds.1.z) / 2.0,
                );
                (resources.position - Vec3::new(center.0, center.1, center.2)).length()
            },
        };

        // Battery cost scales with distance
        let battery_cost = distance * 0.001;

        // Time estimate based on distance and task type
        let base_time = Duration::from_secs((distance * 10.0) as u64);
        let time_estimate = match task.task_type {
            geographdb_task_distribution::TaskType::Survey { resolution } => {
                let multiplier = if resolution < 10.0 { 2.0 } else { 1.0 };
                base_time.saturating_mul(multiplier as u32)
            },
            geographdb_task_distribution::TaskType::Recharge { .. } => Duration::from_secs(1800),
        };

        // Confidence based on battery level
        let battery_confidence = if resources.battery_level > 0.7 {
            0.95
        } else if resources.battery_level > 0.5 {
            0.8
        } else {
            0.6
        };

        // Opportunity cost: higher if drone has high battery and is well-positioned
        let opportunity_cost = if resources.battery_level > 0.8 {
            0.5
        } else if resources.battery_level > 0.5 {
            0.3
        } else {
            0.1
        };

        Ok(TaskBid {
            task_id: task.id.clone(),
            drone_id: drone_id.clone(),
            battery_cost,
            time_estimate,
            confidence: battery_confidence,
            opportunity_cost,
            justification: BidJustification::Proximity { distance },
            current_position: resources.position,
            current_battery: resources.battery_level,
        })
    }

    pub fn get_resources(&self, drone_id: &DroneId) -> Option<&DroneResources> {
        self.resources.get(drone_id)
    }

    pub fn all_drone_ids(&self) -> Vec<DroneId> {
        self.resources.keys().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_coordinator_creation() {
        let coordinator = ResourceCoordinator::new();
        assert!(coordinator.all_drone_ids().is_empty());
    }

    #[tokio::test]
    async fn test_update_resources() {
        let mut coordinator = ResourceCoordinator::new();

        let resources = DroneResources {
            drone_id: "drone_1".to_string(),
            battery_level: 0.8,
            position: Vec3::new(0.0, 0.0, 0.0),
            available_bandwidth: 10.0,
            current_task: None,
        };

        coordinator.update_resources("drone_1".to_string(), resources).await;

        assert!(coordinator.get_resources(&"drone_1".to_string()).is_some());
        assert_eq!(coordinator.all_drone_ids().len(), 1);
    }

    #[tokio::test]
    async fn test_can_accept_task() {
        let mut coordinator = ResourceCoordinator::new();

        let resources = DroneResources {
            drone_id: "drone_1".to_string(),
            battery_level: 0.8,
            position: Vec3::new(0.0, 0.0, 0.0),
            available_bandwidth: 10.0,
            current_task: None,
        };

        coordinator.update_resources("drone_1".to_string(), resources).await;

        let task = Task {
            id: "task_1".to_string(),
            task_type: geographdb_task_distribution::TaskType::Survey { resolution: 10.0 },
            zone: geographdb_task_distribution::SpatialZone::Sphere {
                center: Vec3::new(100.0, 0.0, 0.0),
                radius: 50.0,
            },
            priority: geographdb_task_distribution::Priority::Medium,
            deadline: None,
            phase: "phase_1".to_string(),
            granularity: geographdb_task_distribution::Granularity::Coarse,
            requirements: geographdb_task_distribution::TaskRequirements {
                min_battery: 0.4,
                min_confidence: 0.7,
                required_sensors: vec![],
            },
        };

        assert!(coordinator.can_accept_task(&"drone_1".to_string(), &task));
    }

    #[tokio::test]
    async fn test_compute_bid() {
        let mut coordinator = ResourceCoordinator::new();

        let resources = DroneResources {
            drone_id: "drone_1".to_string(),
            battery_level: 0.8,
            position: Vec3::new(0.0, 0.0, 0.0),
            available_bandwidth: 10.0,
            current_task: None,
        };

        coordinator.update_resources("drone_1".to_string(), resources).await;

        let task = Task {
            id: "task_1".to_string(),
            task_type: geographdb_task_distribution::TaskType::Survey { resolution: 10.0 },
            zone: geographdb_task_distribution::SpatialZone::Sphere {
                center: Vec3::new(100.0, 0.0, 0.0),
                radius: 50.0,
            },
            priority: geographdb_task_distribution::Priority::Medium,
            deadline: None,
            phase: "phase_1".to_string(),
            granularity: geographdb_task_distribution::Granularity::Coarse,
            requirements: geographdb_task_distribution::TaskRequirements {
                min_battery: 0.4,
                min_confidence: 0.7,
                required_sensors: vec![],
            },
        };

        let bid = coordinator.compute_bid(&"drone_1".to_string(), &task).await.unwrap();

        assert_eq!(bid.task_id, "task_1");
        assert_eq!(bid.drone_id, "drone_1");
        assert!(bid.battery_cost > 0.0);
        assert!(bid.time_estimate.as_secs() > 0);
    }
}
