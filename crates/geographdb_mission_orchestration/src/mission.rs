use crate::{MissionId, PhaseId};
use crate::phases::Phase;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SpatialZone {
    Point { x: f32, y: f32, z: f32 },
    Sphere { x: f32, y: f32, z: f32, radius: f32 },
    Region { min_x: f32, min_y: f32, min_z: f32, max_x: f32, max_y: f32, max_z: f32 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissionSpec {
    pub id: MissionId,
    pub goal: MissionGoal,
    pub area: SpatialZone,
    pub priorities: Vec<TaskPriority>,
    pub constraints: MissionConstraints,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MissionGoal {
    Survey {
        resolution: SurveyResolution,
        coverage_threshold: f32,
    },
    Recharge {
        target_location: (f32, f32, f32),
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SurveyResolution {
    Coarse,
    Medium,
    Fine,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TaskPriority {
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissionConstraints {
    pub max_duration: Option<std::time::Duration>,
    pub battery_threshold: f32,
    pub weather_window: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mission {
    pub spec: MissionSpec,
    pub state: MissionState,
    pub phases: HashMap<PhaseId, Phase>,
    pub current_phase: Option<PhaseId>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum MissionState {
    Planned,
    InProgress,
    Paused,
    Completed,
    Aborted,
}

impl Mission {
    pub fn new(spec: MissionSpec) -> Self {
        Mission {
            spec,
            state: MissionState::Planned,
            phases: HashMap::new(),
            current_phase: None,
        }
    }

    pub fn start(&mut self) -> Result<()> {
        if self.state != MissionState::Planned {
            anyhow::bail!("Mission not in planned state");
        }
        self.state = MissionState::InProgress;
        Ok(())
    }

    pub fn pause(&mut self) -> Result<()> {
        if self.state != MissionState::InProgress {
            anyhow::bail!("Mission not in progress");
        }
        self.state = MissionState::Paused;
        Ok(())
    }

    pub fn resume(&mut self) -> Result<()> {
        if self.state != MissionState::Paused {
            anyhow::bail!("Mission not paused");
        }
        self.state = MissionState::InProgress;
        Ok(())
    }

    pub fn abort(&mut self) -> Result<()> {
        if self.state == MissionState::Completed || self.state == MissionState::Aborted {
            anyhow::bail!("Mission already terminated");
        }
        self.state = MissionState::Aborted;
        Ok(())
    }

    pub fn is_complete(&self) -> bool {
        self.state == MissionState::Completed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn test_mission_creation() {
        let spec = MissionSpec {
            id: "mission_1".to_string(),
            goal: MissionGoal::Survey {
                resolution: SurveyResolution::Medium,
                coverage_threshold: 0.95,
            },
            area: SpatialZone::Point {
                x: 100.0,
                y: 200.0,
                z: 50.0,
            },
            priorities: vec![TaskPriority::High],
            constraints: MissionConstraints {
                max_duration: Some(Duration::from_secs(3600)),
                battery_threshold: 0.2,
                weather_window: None,
            },
        };

        let mission = Mission::new(spec);
        assert_eq!(mission.state, MissionState::Planned);
        assert!(mission.phases.is_empty());
        assert!(mission.current_phase.is_none());
    }

    #[test]
    fn test_mission_lifecycle() {
        let spec = MissionSpec {
            id: "mission_1".to_string(),
            goal: MissionGoal::Survey {
                resolution: SurveyResolution::Coarse,
                coverage_threshold: 0.90,
            },
            area: SpatialZone::Point {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            priorities: vec![TaskPriority::Medium],
            constraints: MissionConstraints {
                max_duration: None,
                battery_threshold: 0.3,
                weather_window: None,
            },
        };

        let mut mission = Mission::new(spec);

        // Start mission
        mission.start().unwrap();
        assert_eq!(mission.state, MissionState::InProgress);

        // Pause mission
        mission.pause().unwrap();
        assert_eq!(mission.state, MissionState::Paused);

        // Resume mission
        mission.resume().unwrap();
        assert_eq!(mission.state, MissionState::InProgress);

        // Complete mission
        mission.state = MissionState::Completed;
        assert!(mission.is_complete());
    }
}
