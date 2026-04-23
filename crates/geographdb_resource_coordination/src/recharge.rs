use crate::DroneId;
use geographdb_task_distribution::{Task, TaskType, SpatialZone, Priority, Granularity, TaskRequirements, SensorType};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use anyhow::Result;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum RechargeUrgency {
    Critical,
    Low,
    Normal,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum StationAvailability {
    Available,
    Busy { queue_length: usize },
    Offline,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChargingSurface {
    pub id: String,
    pub position: Vec3,
    pub normal: Vec3,
    pub dimensions: (f32, f32),
    pub solar_efficiency: f32,
    pub is_occupied: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChargingStation {
    pub id: String,
    pub position: Vec3,
    pub charging_surfaces: Vec<ChargingSurface>,
    pub capacity: usize,
    pub current_usage: usize,
    pub availability: StationAvailability,
}

#[derive(Debug)]
pub struct RechargeCoordinator {
    stations: HashMap<String, ChargingStation>,
}

impl RechargeCoordinator {
    pub fn new() -> Self {
        RechargeCoordinator {
            stations: HashMap::new(),
        }
    }

    pub fn add_station(&mut self, station: ChargingStation) {
        self.stations.insert(station.id.clone(), station);
    }

    pub async fn allocate_recharge_task(
        &self,
        drone_id: &DroneId,
        drone_position: Vec3,
        urgency: RechargeUrgency,
    ) -> Result<Task> {
        // Find nearest available station
        let nearest_station = self.stations
            .values()
            .filter(|s| matches!(s.availability, StationAvailability::Available))
            .filter(|s| s.current_usage < s.capacity)
            .min_by_key(|s| {
                (drone_position - s.position).length() as i64
            });

        let station = nearest_station
            .ok_or_else(|| anyhow::anyhow!("No available charging stations"))?;

        // Select optimal charging surface
        let surface = station.charging_surfaces
            .iter()
            .filter(|s| !s.is_occupied)
            .min_by_key(|s| {
                // Prefer surfaces with higher solar efficiency
                let efficiency_score = (1.0 - s.solar_efficiency) * 1000.0;
                let distance_score = (drone_position - s.position).length() as i64;
                efficiency_score as i64 + distance_score
            })
            .ok_or_else(|| anyhow::anyhow!("No available charging surfaces"))?;

        let target_battery = match urgency {
            RechargeUrgency::Critical => 0.95,
            RechargeUrgency::Low => 0.90,
            RechargeUrgency::Normal => 0.85,
        };

        Ok(Task {
            id: format!("recharge_{}", drone_id),
            task_type: TaskType::Recharge {
                target_battery,
                station_id: station.id.clone(),
                surface_id: surface.id.clone(),
            },
            zone: SpatialZone::Point {
                center: surface.position,
            },
            priority: match urgency {
                RechargeUrgency::Critical => Priority::High,
                _ => Priority::Medium,
            },
            deadline: Some(std::time::Duration::from_secs(3600)),
            phase: "recharge".to_string(),
            granularity: Granularity::Coarse,
            requirements: TaskRequirements {
                min_battery: 0.0,
                min_confidence: 0.5,
                required_sensors: vec![SensorType::LandingAssist],
            },
        })
    }

    pub fn get_station(&self, station_id: &str) -> Option<&ChargingStation> {
        self.stations.get(station_id)
    }

    pub fn station_count(&self) -> usize {
        self.stations.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_recharge_coordinator() {
        let mut coordinator = RechargeCoordinator::new();

        let station = ChargingStation {
            id: "station_1".to_string(),
            position: Vec3::new(100.0, 0.0, 0.0),
            charging_surfaces: vec![
                ChargingSurface {
                    id: "surface_1".to_string(),
                    position: Vec3::new(100.0, 0.0, 0.0),
                    normal: Vec3::new(0.0, 1.0, 0.0),
                    dimensions: (2.0, 2.0),
                    solar_efficiency: 0.8,
                    is_occupied: false,
                },
            ],
            capacity: 4,
            current_usage: 0,
            availability: StationAvailability::Available,
        };

        coordinator.add_station(station);

        assert!(coordinator.get_station("station_1").is_some());
        assert_eq!(coordinator.station_count(), 1);
    }

    #[tokio::test]
    async fn test_allocate_recharge_task() {
        let mut coordinator = RechargeCoordinator::new();

        let station = ChargingStation {
            id: "station_1".to_string(),
            position: Vec3::new(100.0, 0.0, 0.0),
            charging_surfaces: vec![
                ChargingSurface {
                    id: "surface_1".to_string(),
                    position: Vec3::new(100.0, 0.0, 0.0),
                    normal: Vec3::new(0.0, 1.0, 0.0),
                    dimensions: (2.0, 2.0),
                    solar_efficiency: 0.8,
                    is_occupied: false,
                },
            ],
            capacity: 4,
            current_usage: 0,
            availability: StationAvailability::Available,
        };

        coordinator.add_station(station);

        let task = coordinator
            .allocate_recharge_task(
                &"drone_1".to_string(),
                Vec3::new(0.0, 0.0, 0.0),
                RechargeUrgency::Critical,
            )
            .await
            .unwrap();

        assert_eq!(task.id, "recharge_drone_1");
        assert!(matches!(task.priority, Priority::High));
    }

    #[tokio::test]
    async fn test_no_available_stations() {
        let coordinator = RechargeCoordinator::new();

        let result = coordinator
            .allocate_recharge_task(
                &"drone_1".to_string(),
                Vec3::new(0.0, 0.0, 0.0),
                RechargeUrgency::Critical,
            )
            .await;

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_all_surfaces_occupied() {
        let mut coordinator = RechargeCoordinator::new();

        let station = ChargingStation {
            id: "station_1".to_string(),
            position: Vec3::new(100.0, 0.0, 0.0),
            charging_surfaces: vec![
                ChargingSurface {
                    id: "surface_1".to_string(),
                    position: Vec3::new(100.0, 0.0, 0.0),
                    normal: Vec3::new(0.0, 1.0, 0.0),
                    dimensions: (2.0, 2.0),
                    solar_efficiency: 0.8,
                    is_occupied: true,  // Occupied
                },
            ],
            capacity: 4,
            current_usage: 1,
            availability: StationAvailability::Available,
        };

        coordinator.add_station(station);

        let result = coordinator
            .allocate_recharge_task(
                &"drone_1".to_string(),
                Vec3::new(0.0, 0.0, 0.0),
                RechargeUrgency::Critical,
            )
            .await;

        assert!(result.is_err());
    }
}
