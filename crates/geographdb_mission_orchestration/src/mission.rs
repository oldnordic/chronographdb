use crate::{MissionId, PhaseId};
use crate::phases::{Phase, PhaseType};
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
    pub events: Vec<MissionEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum MissionState {
    Planned,
    InProgress,
    Paused,
    Completed,
    Aborted,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissionProgress {
    pub total_phases: usize,
    pub completed_phases: usize,
    pub current_phase_index: Option<usize>,
    pub overall_percentage: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissionEvent {
    pub timestamp: u64,
    pub event_type: MissionEventType,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum MissionEventType {
    Created,
    Started,
    PhaseStarted,
    PhaseCompleted,
    Paused,
    Resumed,
    Completed,
    Aborted,
    Error(String),
}

impl Mission {
    pub fn new(spec: MissionSpec) -> Self {
        let mut mission = Mission {
            spec,
            state: MissionState::Planned,
            phases: HashMap::new(),
            current_phase: None,
            events: Vec::new(),
        };
        mission.log_event(MissionEventType::Created, "Mission created".to_string());
        mission
    }

    pub fn add_phase(&mut self, phase: Phase) -> Result<()> {
        if self.phases.contains_key(&phase.id) {
            anyhow::bail!("Phase {} already exists", phase.id);
        }
        self.phases.insert(phase.id.clone(), phase);
        Ok(())
    }

    pub fn advance_to_phase(&mut self, phase_id: &PhaseId) -> Result<()> {
        if !self.phases.contains_key(phase_id) {
            anyhow::bail!("Phase {} not found", phase_id);
        }

        if let Some(current) = &self.current_phase {
            if current == phase_id {
                anyhow::bail!("Already in phase {}", phase_id);
            }
        }

        self.current_phase = Some(phase_id.clone());
        Ok(())
    }

    pub fn get_current_phase(&self) -> Option<&Phase> {
        self.current_phase.as_ref().and_then(|id| self.phases.get(id))
    }

    pub fn get_progress(&self) -> MissionProgress {
        let total_phases = self.phases.len();
        let completed_phases = self.phases.values()
            .filter(|p| p.phase_type == PhaseType::Completed)
            .count();

        let current_phase_index = self.current_phase.as_ref()
            .and_then(|id| self.phases.keys().position(|k| k == id));

        let overall_percentage = if total_phases > 0 {
            (completed_phases as f32 / total_phases as f32) * 100.0
        } else {
            0.0
        };

        MissionProgress {
            total_phases,
            completed_phases,
            current_phase_index,
            overall_percentage,
        }
    }

    pub fn log_event(&mut self, event_type: MissionEventType, description: String) {
        // For now, we'll just store events in the Mission
        // Full event logging will be added in future tasks
        let event = MissionEvent {
            timestamp: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            event_type,
            description,
        };
        self.events.push(event);
    }

    pub fn get_duration(&self) -> Option<std::time::Duration> {
        // Calculate elapsed time based on state transitions
        // Will be implemented with event history in future tasks
        None
    }

    pub fn is_overdue(&self) -> bool {
        if let Some(_max_duration) = self.spec.constraints.max_duration {
            // Check if mission has exceeded its time budget
            // Will be implemented with timestamp tracking
            false
        } else {
            false
        }
    }

    pub fn start(&mut self) -> Result<()> {
        if self.state != MissionState::Planned {
            anyhow::bail!("Mission not in planned state");
        }
        self.state = MissionState::InProgress;
        self.log_event(MissionEventType::Started, "Mission started".to_string());
        Ok(())
    }

    pub fn pause(&mut self) -> Result<()> {
        if self.state != MissionState::InProgress {
            anyhow::bail!("Mission not in progress");
        }
        self.state = MissionState::Paused;
        self.log_event(MissionEventType::Paused, "Mission paused".to_string());
        Ok(())
    }

    pub fn resume(&mut self) -> Result<()> {
        if self.state != MissionState::Paused {
            anyhow::bail!("Mission not paused");
        }
        self.state = MissionState::InProgress;
        self.log_event(MissionEventType::Resumed, "Mission resumed".to_string());
        Ok(())
    }

    pub fn abort(&mut self) -> Result<()> {
        if self.state == MissionState::Completed || self.state == MissionState::Aborted {
            anyhow::bail!("Mission already terminated");
        }
        self.state = MissionState::Aborted;
        self.log_event(MissionEventType::Aborted, "Mission aborted".to_string());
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

        // Abort mission (instead of completing directly)
        mission.abort().unwrap();
        assert_eq!(mission.state, MissionState::Aborted);
    }

    #[test]
    fn test_phase_management() {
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

        let mut mission = Mission::new(spec);

        // Add phases
        let phase1 = Phase::new(
            "phase_1".to_string(),
            "mission_1".to_string(),
            PhaseType::Survey,
        );

        mission.add_phase(phase1).unwrap();
        assert_eq!(mission.phases.len(), 1);

        // Try to add duplicate
        let phase1_dup = Phase::new(
            "phase_1".to_string(),
            "mission_1".to_string(),
            PhaseType::Survey,
        );
        assert!(mission.add_phase(phase1_dup).is_err());
    }

    #[test]
    fn test_phase_advancement() {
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

        let phase1 = Phase::new(
            "phase_1".to_string(),
            "mission_1".to_string(),
            PhaseType::Survey,
        );

        let phase2 = Phase::new(
            "phase_2".to_string(),
            "mission_1".to_string(),
            PhaseType::Recharge,
        );

        mission.add_phase(phase1).unwrap();
        mission.add_phase(phase2).unwrap();

        // Advance to phase 1
        mission.advance_to_phase(&"phase_1".to_string()).unwrap();
        assert_eq!(mission.current_phase, Some("phase_1".to_string()));

        // Try to advance to same phase
        assert!(mission.advance_to_phase(&"phase_1".to_string()).is_err());

        // Advance to phase 2
        mission.advance_to_phase(&"phase_2".to_string()).unwrap();
        assert_eq!(mission.current_phase, Some("phase_2".to_string()));

        // Try to advance to non-existent phase
        assert!(mission.advance_to_phase(&"phase_3".to_string()).is_err());
    }

    #[test]
    fn test_progress_tracking() {
        let spec = MissionSpec {
            id: "mission_1".to_string(),
            goal: MissionGoal::Survey {
                resolution: SurveyResolution::Fine,
                coverage_threshold: 0.98,
            },
            area: SpatialZone::Point {
                x: 50.0,
                y: 50.0,
                z: 30.0,
            },
            priorities: vec![TaskPriority::Critical],
            constraints: MissionConstraints {
                max_duration: Some(Duration::from_secs(7200)),
                battery_threshold: 0.15,
                weather_window: Some("good".to_string()),
            },
        };

        let mut mission = Mission::new(spec);

        let phase1 = Phase::new(
            "phase_1".to_string(),
            "mission_1".to_string(),
            PhaseType::Survey,
        );

        let phase2 = Phase::new(
            "phase_2".to_string(),
            "mission_1".to_string(),
            PhaseType::Completed,
        );

        mission.add_phase(phase1).unwrap();
        mission.add_phase(phase2).unwrap();

        let progress = mission.get_progress();
        assert_eq!(progress.total_phases, 2);
        assert_eq!(progress.completed_phases, 1);
        assert_eq!(progress.overall_percentage, 50.0);
    }

    #[test]
    fn test_lifecycle_with_phases() {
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
            priorities: vec![TaskPriority::High],
            constraints: MissionConstraints {
                max_duration: Some(Duration::from_secs(1800)),
                battery_threshold: 0.1,
                weather_window: None,
            },
        };

        let mut mission = Mission::new(spec);

        let phase1 = Phase::new(
            "phase_1".to_string(),
            "mission_1".to_string(),
            PhaseType::Survey,
        );

        mission.add_phase(phase1).unwrap();
        mission.start().unwrap();
        mission.advance_to_phase(&"phase_1".to_string()).unwrap();

        assert_eq!(mission.state, MissionState::InProgress);
        assert_eq!(mission.current_phase, Some("phase_1".to_string()));
    }
}
