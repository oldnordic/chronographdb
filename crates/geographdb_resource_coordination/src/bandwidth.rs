use crate::DroneId;
use anyhow::Result;

pub struct BandwidthMonitor {
    pub drone_id: DroneId,
}

pub struct BandwidthUsage {
    pub current_bps: f32,
    pub available_bps: f32,
}

impl BandwidthMonitor {
    pub fn new(drone_id: DroneId) -> Self {
        BandwidthMonitor {
            drone_id,
        }
    }
}
