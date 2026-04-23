use crate::MissionId;
use crate::mission::{Mission, MissionGoal, SurveyResolution, SpatialZone};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissionDecomposer {
    pub mission_id: MissionId,
    pub granularity: TaskGranularity,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TaskGranularity {
    Coarse { spacing: f32 },  // 500m+ spacing, large areas
    Medium { chunk_size: f32 },  // 64m³ chunks
    Fine { resolution: f32 },  // 10m³ resolution
}

// Internal task representation for decomposition
// This will be converted to task_distribution::Task when integrated
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecomposedTask {
    pub id: String,
    pub task_type: DecomposedTaskType,
    pub zone: SpatialZone,
    pub priority: TaskPriority,
    pub estimated_duration: Option<std::time::Duration>,
    pub phase: String,
    pub granularity: TaskGranularity,
    pub requirements: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DecomposedTaskType {
    Survey { resolution: f32 },
    Recharge,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TaskPriority {
    Low,
    Medium,
    High,
}

impl MissionDecomposer {
    pub fn new(mission_id: MissionId, granularity: TaskGranularity) -> Self {
        MissionDecomposer {
            mission_id,
            granularity,
        }
    }

    pub fn decompose(&self, mission: &Mission) -> Result<Vec<DecomposedTask>> {
        let mut tasks = Vec::new();

        match &mission.spec.goal {
            MissionGoal::Survey { resolution, coverage_threshold: _ } => {
                let zone = &mission.spec.area;
                let _granularity = self.map_resolution_to_granularity(resolution)?;

                match self.granularity {
                    TaskGranularity::Coarse { spacing } => {
                        tasks.extend(self.decompose_coarse(zone, spacing, &mission.spec.id)?);
                    },
                    TaskGranularity::Medium { chunk_size } => {
                        tasks.extend(self.decompose_medium(zone, chunk_size, &mission.spec.id)?);
                    },
                    TaskGranularity::Fine { resolution } => {
                        tasks.extend(self.decompose_fine(zone, resolution, &mission.spec.id)?);
                    },
                }
            },
            MissionGoal::Recharge { target_location } => {
                let task = DecomposedTask {
                    id: format!("{}_recharge", mission.spec.id),
                    task_type: DecomposedTaskType::Recharge,
                    zone: SpatialZone::Point {
                        x: target_location.0,
                        y: target_location.1,
                        z: target_location.2,
                    },
                    priority: TaskPriority::High,
                    estimated_duration: Some(std::time::Duration::from_secs(1800)),  // 30 min
                    phase: format!("{}_phase_recharge", mission.spec.id),
                    granularity: self.granularity.clone(),
                    requirements: HashMap::new(),
                };
                tasks.push(task);
            },
        }

        Ok(tasks)
    }

    fn map_resolution_to_granularity(&self, resolution: &SurveyResolution) -> Result<TaskGranularity> {
        match resolution {
            SurveyResolution::Coarse => Ok(TaskGranularity::Coarse { spacing: 500.0 }),
            SurveyResolution::Medium => Ok(TaskGranularity::Medium { chunk_size: 64.0 }),
            SurveyResolution::Fine => Ok(TaskGranularity::Fine { resolution: 10.0 }),
        }
    }

    fn decompose_coarse(&self, zone: &SpatialZone, spacing: f32, mission_id: &str) -> Result<Vec<DecomposedTask>> {
        let mut tasks = Vec::new();

        match zone {
            SpatialZone::Point { x: _, y: _, z: _ } => {
                let task = DecomposedTask {
                    id: format!("{}_survey_point", mission_id),
                    task_type: DecomposedTaskType::Survey { resolution: spacing },
                    zone: zone.clone(),
                    priority: TaskPriority::Medium,
                    estimated_duration: Some(std::time::Duration::from_secs(600)),  // 10 min
                    phase: format!("{}_phase_1", mission_id),
                    granularity: TaskGranularity::Coarse { spacing },
                    requirements: HashMap::new(),
                };
                tasks.push(task);
            },
            SpatialZone::Sphere { x, y, z, radius } => {
                // Generate grid points on sphere surface
                let num_points = ((*radius / spacing).ceil() as usize).max(1);
                for i in 0..num_points {
                    let angle = 2.0 * std::f32::consts::PI * (i as f32) / (num_points as f32);
                    let px = x + radius * angle.cos();
                    let py = y + radius * angle.sin();
                    let task_zone = SpatialZone::Point { x: px, y: py, z: *z };

                    let task = DecomposedTask {
                        id: format!("{}_survey_{}", mission_id, i),
                        task_type: DecomposedTaskType::Survey { resolution: spacing },
                        zone: task_zone,
                        priority: TaskPriority::Medium,
                        estimated_duration: Some(std::time::Duration::from_secs(600)),
                        phase: format!("{}_phase_1", mission_id),
                        granularity: TaskGranularity::Coarse { spacing },
                        requirements: HashMap::new(),
                    };
                    tasks.push(task);
                }
            },
            SpatialZone::Region { min_x, min_y, min_z, max_x, max_y, max_z } => {
                // Generate grid points in region
                let mut count = 0;
                let mut current_x = *min_x;
                while current_x < *max_x {
                    let mut current_y = *min_y;
                    while current_y < *max_y {
                        let mut current_z = *min_z;
                        while current_z < *max_z {
                            let task_zone = SpatialZone::Point { x: current_x, y: current_y, z: current_z };
                            let task = DecomposedTask {
                                id: format!("{}_survey_{}_{}_{}_{}", mission_id, count, current_x, current_y, current_z),
                                task_type: DecomposedTaskType::Survey { resolution: spacing },
                                zone: task_zone,
                                priority: TaskPriority::Medium,
                                estimated_duration: Some(std::time::Duration::from_secs(600)),
                                phase: format!("{}_phase_1", mission_id),
                                granularity: TaskGranularity::Coarse { spacing },
                                requirements: HashMap::new(),
                            };
                            tasks.push(task);
                            count += 1;
                            current_z += spacing;
                        }
                        current_y += spacing;
                    }
                    current_x += spacing;
                }
            },
        }

        Ok(tasks)
    }

    fn decompose_medium(&self, zone: &SpatialZone, chunk_size: f32, mission_id: &str) -> Result<Vec<DecomposedTask>> {
        let mut tasks = Vec::new();

        // For medium granularity, divide space into chunks
        match zone {
            SpatialZone::Point { .. } => {
                // Single task for point
                let task = DecomposedTask {
                    id: format!("{}_survey", mission_id),
                    task_type: DecomposedTaskType::Survey { resolution: chunk_size },
                    zone: zone.clone(),
                    priority: TaskPriority::Medium,
                    estimated_duration: Some(std::time::Duration::from_secs(900)),  // 15 min
                    phase: format!("{}_phase_1", mission_id),
                    granularity: TaskGranularity::Medium { chunk_size },
                    requirements: HashMap::new(),
                };
                tasks.push(task);
            },
            SpatialZone::Sphere { x, y, z, radius } => {
                // Divide sphere into chunks
                let num_chunks = ((*radius / chunk_size).ceil() as usize).max(1);
                for i in 0..num_chunks {
                    let chunk_radius = *radius / num_chunks as f32;
                    let offset_x = (i as f32 / num_chunks as f32) * 2.0 * std::f32::consts::PI;
                    let offset_y = (i as f32 / num_chunks as f32) * 2.0 * std::f32::consts::PI;

                    let task_zone = SpatialZone::Sphere {
                        x: x + offset_x.cos() * chunk_radius,
                        y: y + offset_y.sin() * chunk_radius,
                        z: *z,
                        radius: chunk_radius,
                    };

                    let task = DecomposedTask {
                        id: format!("{}_survey_chunk_{}", mission_id, i),
                        task_type: DecomposedTaskType::Survey { resolution: chunk_size },
                        zone: task_zone,
                        priority: TaskPriority::Medium,
                        estimated_duration: Some(std::time::Duration::from_secs(900)),
                        phase: format!("{}_phase_1", mission_id),
                        granularity: TaskGranularity::Medium { chunk_size },
                        requirements: HashMap::new(),
                    };
                    tasks.push(task);
                }
            },
            SpatialZone::Region { min_x, min_y, min_z, max_x, max_y, max_z } => {
                // Divide region into chunks
                let mut x = *min_x;
                let mut count = 0;
                while x < *max_x {
                    let mut y = *min_y;
                    while y < *max_y {
                        let mut z = *min_z;
                        while z < *max_z {
                            let task_zone = SpatialZone::Region {
                                min_x: x,
                                min_y: y,
                                min_z: z,
                                max_x: (x + chunk_size).min(*max_x),
                                max_y: (y + chunk_size).min(*max_y),
                                max_z: (z + chunk_size).min(*max_z),
                            };

                            let task = DecomposedTask {
                                id: format!("{}_survey_chunk_{}", mission_id, count),
                                task_type: DecomposedTaskType::Survey { resolution: chunk_size },
                                zone: task_zone,
                                priority: TaskPriority::Medium,
                                estimated_duration: Some(std::time::Duration::from_secs(900)),
                                phase: format!("{}_phase_1", mission_id),
                                granularity: TaskGranularity::Medium { chunk_size },
                                requirements: HashMap::new(),
                            };
                            tasks.push(task);
                            count += 1;
                            z += chunk_size;
                        }
                        y += chunk_size;
                    }
                    x += chunk_size;
                }
            },
        }

        Ok(tasks)
    }

    fn decompose_fine(&self, zone: &SpatialZone, resolution: f32, mission_id: &str) -> Result<Vec<DecomposedTask>> {
        let mut tasks = Vec::new();

        // For fine granularity, high-resolution sampling
        match zone {
            SpatialZone::Point { .. } => {
                let task = DecomposedTask {
                    id: format!("{}_survey_detailed", mission_id),
                    task_type: DecomposedTaskType::Survey { resolution },
                    zone: zone.clone(),
                    priority: TaskPriority::High,
                    estimated_duration: Some(std::time::Duration::from_secs(1200)),  // 20 min
                    phase: format!("{}_phase_1", mission_id),
                    granularity: TaskGranularity::Fine { resolution },
                    requirements: HashMap::new(),
                };
                tasks.push(task);
            },
            _ => {
                // For larger zones, delegate to medium decomposition with fine resolution
                return self.decompose_medium(zone, resolution, mission_id);
            },
        }

        Ok(tasks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::{Mission, MissionSpec, MissionGoal, SurveyResolution, MissionConstraints, TaskPriority as MissionTaskPriority};

    #[test]
    fn test_decomposer_creation() {
        let decomposer = MissionDecomposer::new(
            "mission_1".to_string(),
            TaskGranularity::Coarse { spacing: 500.0 },
        );

        assert_eq!(decomposer.mission_id, "mission_1");
    }

    #[test]
    fn test_decompose_point_survey() {
        let spec = MissionSpec {
            id: "mission_1".to_string(),
            goal: MissionGoal::Survey {
                resolution: SurveyResolution::Coarse,
                coverage_threshold: 0.95,
            },
            area: SpatialZone::Point {
                x: 100.0,
                y: 200.0,
                z: 50.0,
            },
            priorities: vec![],
            constraints: MissionConstraints {
                max_duration: None,
                battery_threshold: 0.2,
                weather_window: None,
            },
        };

        let mission = Mission::new(spec);
        let decomposer = MissionDecomposer::new(
            mission.spec.id.clone(),
            TaskGranularity::Coarse { spacing: 500.0 },
        );

        let tasks = decomposer.decompose(&mission).unwrap();
        assert_eq!(tasks.len(), 1);
        assert!(tasks[0].id.contains("survey_point"));
    }

    #[test]
    fn test_decompose_recharge() {
        let spec = MissionSpec {
            id: "mission_1".to_string(),
            goal: MissionGoal::Recharge {
                target_location: (100.0, 200.0, 50.0),
            },
            area: SpatialZone::Point {
                x: 100.0,
                y: 200.0,
                z: 50.0,
            },
            priorities: vec![],
            constraints: MissionConstraints {
                max_duration: None,
                battery_threshold: 0.1,
                weather_window: None,
            },
        };

        let mission = Mission::new(spec);
        let decomposer = MissionDecomposer::new(
            mission.spec.id.clone(),
            TaskGranularity::Medium { chunk_size: 64.0 },
        );

        let tasks = decomposer.decompose(&mission).unwrap();
        assert_eq!(tasks.len(), 1);
        assert!(tasks[0].id.contains("recharge"));
    }

    #[test]
    fn test_decompose_sphere() {
        let spec = MissionSpec {
            id: "mission_1".to_string(),
            goal: MissionGoal::Survey {
                resolution: SurveyResolution::Medium,
                coverage_threshold: 0.90,
            },
            area: SpatialZone::Sphere {
                x: 100.0,
                y: 200.0,
                z: 50.0,
                radius: 150.0,
            },
            priorities: vec![],
            constraints: MissionConstraints {
                max_duration: None,
                battery_threshold: 0.2,
                weather_window: None,
            },
        };

        let mission = Mission::new(spec);
        let decomposer = MissionDecomposer::new(
            mission.spec.id.clone(),
            TaskGranularity::Coarse { spacing: 500.0 },
        );

        let tasks = decomposer.decompose(&mission).unwrap();
        assert!(tasks.len() > 0);
    }

    #[test]
    fn test_granularity_mapping() {
        let decomposer = MissionDecomposer::new(
            "mission_1".to_string(),
            TaskGranularity::Medium { chunk_size: 64.0 },
        );

        let coarse = decomposer.map_resolution_to_granularity(&SurveyResolution::Coarse);
        assert!(matches!(coarse.unwrap(), TaskGranularity::Coarse { spacing: 500.0 }));

        let medium = decomposer.map_resolution_to_granularity(&SurveyResolution::Medium);
        assert!(matches!(medium.unwrap(), TaskGranularity::Medium { chunk_size: 64.0 }));

        let fine = decomposer.map_resolution_to_granularity(&SurveyResolution::Fine);
        assert!(matches!(fine.unwrap(), TaskGranularity::Fine { resolution: 10.0 }));
    }
}
