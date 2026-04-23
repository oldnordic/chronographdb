use crate::{TaskId, PhaseId};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Task {
    pub id: TaskId,
    pub task_type: TaskType,
    pub zone: SpatialZone,
    pub priority: Priority,
    pub deadline: Option<Duration>,
    pub phase: PhaseId,
    pub granularity: Granularity,
    pub requirements: TaskRequirements,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TaskType {
    Survey { resolution: f32 },  // meters per sample
    Recharge {
        target_battery: f32,    // 0.0 - 1.0
        station_id: String,
        surface_id: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum SpatialZone {
    Point { center: Vec3 },
    Sphere { center: Vec3, radius: f32 },
    Region { bounds: (Vec3, Vec3) },  // min, max corners
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Granularity {
    Coarse,   // 500m+ zones
    Medium,   // 64m³ chunks (octree-aligned)
    Fine,     // 10m³ or smaller
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TaskRequirements {
    pub min_battery: f32,      // 0.0 - 1.0
    pub min_confidence: f32,   // 0.0 - 1.0
    pub required_sensors: Vec<SensorType>,
}

impl Default for TaskRequirements {
    fn default() -> Self {
        TaskRequirements {
            min_battery: 0.0,
            min_confidence: 0.0,
            required_sensors: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum SensorType {
    Camera,
    Lidar,
    Thermal,
    LandingAssist,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_task_creation() {
        let task = Task {
            id: "task_1".to_string(),
            task_type: TaskType::Survey { resolution: 5.0 },
            zone: SpatialZone::Sphere {
                center: Vec3::new(0.0, 0.0, 0.0),
                radius: 500.0,
            },
            priority: Priority::Medium,
            deadline: Some(Duration::from_secs(3600)),
            phase: "phase_1".to_string(),
            granularity: Granularity::Coarse,
            requirements: TaskRequirements {
                min_battery: 0.4,
                min_confidence: 0.7,
                required_sensors: vec![SensorType::Camera, SensorType::Lidar],
            },
        };

        assert_eq!(task.id, "task_1");
        assert!(matches!(task.task_type, TaskType::Survey { .. }));
        assert_eq!(task.priority, Priority::Medium);
    }

    #[test]
    fn test_task_serialization() {
        let task = Task {
            id: "task_1".to_string(),
            task_type: TaskType::Recharge {
                target_battery: 0.95,
                station_id: "station_1".to_string(),
                surface_id: "surface_1".to_string(),
            },
            zone: SpatialZone::Point {
                center: Vec3::new(100.0, 200.0, 50.0),
            },
            priority: Priority::High,
            deadline: None,
            phase: "recharge".to_string(),
            granularity: Granularity::Coarse,
            requirements: TaskRequirements {
                min_battery: 0.0,
                min_confidence: 0.5,
                required_sensors: vec![SensorType::LandingAssist],
            },
        };

        let serialized = serde_json::to_string(&task).unwrap();
        let deserialized: Task = serde_json::from_str(&serialized).unwrap();

        assert_eq!(task.id, deserialized.id);
        assert_eq!(task.priority, deserialized.priority);
    }
}
