use crate::{DroneId, TaskId, MissionId, ControlMode};
use geographdb_mission_orchestration::{CompletionCriterion};
use geographdb_resource_coordination::StationAvailability;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct DashboardState {
    pub swarm_status: SwarmStatus,
    pub mission_state: MissionState,
    pub active_tasks: HashMap<TaskId, TaskStatus>,
    pub drone_states: HashMap<DroneId, DroneTelemetry>,
    pub charging_stations: HashMap<String, StationStatus>,
    pub control_mode: ControlMode,
}

impl DashboardState {
    pub fn new() -> Self {
        DashboardState {
            swarm_status: SwarmStatus::new(),
            mission_state: MissionState::new(),
            active_tasks: HashMap::new(),
            drone_states: HashMap::new(),
            charging_stations: HashMap::new(),
            control_mode: ControlMode::Supervised,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwarmStatus {
    pub total_drones: usize,
    pub active_drones: usize,
    pub recharging_drones: usize,
    pub failed_drones: usize,
    pub average_battery: f32,
}

impl SwarmStatus {
    pub fn new() -> Self {
        SwarmStatus {
            total_drones: 0,
            active_drones: 0,
            recharging_drones: 0,
            failed_drones: 0,
            average_battery: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MissionState {
    pub mission_id: Option<MissionId>,
    pub current_phase: Option<String>,
    pub phase_progress: f32,
    pub coverage_estimate: f32,
    pub landmarks_discovered: usize,
    pub time_elapsed: std::time::Duration,
    pub time_remaining: Option<std::time::Duration>,
    pub completion_criteria: Vec<CompletionCriterion>,
}

impl MissionState {
    pub fn new() -> Self {
        MissionState {
            mission_id: None,
            current_phase: None,
            phase_progress: 0.0,
            coverage_estimate: 0.0,
            landmarks_discovered: 0,
            time_elapsed: std::time::Duration::from_secs(0),
            time_remaining: None,
            completion_criteria: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskStatus {
    pub task_id: TaskId,
    pub status: String,
    pub assigned_drone: Option<DroneId>,
    pub progress: f32,
}

#[derive(Debug, Clone)]
pub struct DroneTelemetry {
    pub drone_id: DroneId,
    pub position: Vec3,
    pub battery_level: f32,
    pub current_task: Option<TaskId>,
    pub last_seen: Instant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StationStatus {
    pub station_id: String,
    pub available_pads: usize,
    pub total_pads: usize,
    pub availability: StationAvailability,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dashboard_state_creation() {
        let state = DashboardState::new();

        assert_eq!(state.active_tasks.len(), 0);
        assert_eq!(state.drone_states.len(), 0);
        assert!(matches!(state.control_mode, ControlMode::Supervised));
    }

    #[test]
    fn test_swarm_status_creation() {
        let status = SwarmStatus::new();

        assert_eq!(status.total_drones, 0);
        assert_eq!(status.active_drones, 0);
        assert_eq!(status.average_battery, 0.0);
    }

    #[test]
    fn test_mission_state_creation() {
        let state = MissionState::new();

        assert!(state.mission_id.is_none());
        assert!(state.current_phase.is_none());
        assert_eq!(state.phase_progress, 0.0);
    }
}
