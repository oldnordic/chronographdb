pub mod dashboard;
pub mod control;

pub use dashboard::{DashboardState, SwarmStatus, MissionState};
pub use control::{MissionControlInterface, ControlMode};

pub type DroneId = String;
pub type TaskId = String;
pub type MissionId = String;
