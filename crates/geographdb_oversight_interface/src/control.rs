use crate::{DroneId, MissionId};
use geographdb_mission_orchestration::Mission;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ControlMode {
    Supervised,
    Autonomous,
    ManualOverride,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissionControlInterface {
    pub mode: ControlMode,
    pub active_missions: HashMap<MissionId, Mission>,
    pub pending_commands: HashMap<DroneId, DroneCommand>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DroneCommand {
    Navigate { target: Vec3 },
    Recharge { station_id: String },
    Survey { area: (Vec3, Vec3), resolution: f32 },
    ReturnToBase,
    EmergencyLand,
}

impl MissionControlInterface {
    pub fn new() -> Self {
        MissionControlInterface {
            mode: ControlMode::Supervised,
            active_missions: HashMap::new(),
            pending_commands: HashMap::new(),
        }
    }

    pub fn set_mode(&mut self, mode: ControlMode) {
        self.mode = mode;
    }

    pub fn add_mission(&mut self, mission: Mission) {
        self.active_missions.insert(mission.spec.id.clone(), mission);
    }

    pub fn issue_command(&mut self, drone_id: DroneId, command: DroneCommand) {
        self.pending_commands.insert(drone_id, command);
    }

    pub fn get_command(&self, drone_id: &DroneId) -> Option<&DroneCommand> {
        self.pending_commands.get(drone_id)
    }

    pub fn clear_command(&mut self, drone_id: &DroneId) -> Option<DroneCommand> {
        self.pending_commands.remove(drone_id)
    }

    pub fn mission_count(&self) -> usize {
        self.active_missions.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_control_interface_creation() {
        let interface = MissionControlInterface::new();

        assert_eq!(interface.mode, ControlMode::Supervised);
        assert_eq!(interface.active_missions.len(), 0);
        assert_eq!(interface.pending_commands.len(), 0);
    }

    #[test]
    fn test_set_control_mode() {
        let mut interface = MissionControlInterface::new();

        interface.set_mode(ControlMode::Autonomous);
        assert_eq!(interface.mode, ControlMode::Autonomous);

        interface.set_mode(ControlMode::ManualOverride);
        assert_eq!(interface.mode, ControlMode::ManualOverride);
    }

    #[test]
    fn test_issue_command() {
        let mut interface = MissionControlInterface::new();

        interface.issue_command(
            "drone_1".to_string(),
            DroneCommand::ReturnToBase
        );

        assert!(interface.get_command(&"drone_1".to_string()).is_some());
    }

    #[test]
    fn test_clear_command() {
        let mut interface = MissionControlInterface::new();

        interface.issue_command(
            "drone_1".to_string(),
            DroneCommand::EmergencyLand
        );

        let command = interface.clear_command(&"drone_1".to_string());
        assert!(command.is_some());

        assert!(interface.get_command(&"drone_1".to_string()).is_none());
    }

    #[test]
    fn test_add_mission() {
        let mut interface = MissionControlInterface::new();

        let spec = geographdb_mission_orchestration::MissionSpec {
            id: "mission_1".to_string(),
            goal: geographdb_mission_orchestration::MissionGoal::Recharge {
                target_location: (0.0, 0.0, 0.0),
            },
            area: geographdb_mission_orchestration::SpatialZone::Point {
                x: 0.0, y: 0.0, z: 0.0,
            },
            priorities: vec![],
            constraints: geographdb_mission_orchestration::MissionConstraints {
                max_duration: None,
                battery_threshold: 0.4,
                weather_window: None,
            },
        };

        let mission = Mission::new(spec);
        interface.add_mission(mission);

        assert_eq!(interface.mission_count(), 1);
    }
}
