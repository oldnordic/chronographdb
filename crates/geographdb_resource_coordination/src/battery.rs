use crate::DroneId;
use anyhow::Result;

pub struct BatteryMonitor {
    pub drone_id: DroneId,
}

pub enum BatteryLevel {
    Critical,
    Low,
    Medium,
    High,
}

impl BatteryMonitor {
    pub fn new(drone_id: DroneId) -> Self {
        BatteryMonitor {
            drone_id,
        }
    }
}
