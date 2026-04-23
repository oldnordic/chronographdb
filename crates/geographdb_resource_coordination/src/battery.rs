use crate::DroneId;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum BatteryState {
    Critical,
    Low,
    Medium,
    High,
}

#[derive(Debug)]
pub struct BatteryMonitor {
    levels: HashMap<DroneId, f32>,
}

impl BatteryMonitor {
    pub fn new() -> Self {
        BatteryMonitor {
            levels: HashMap::new(),
        }
    }

    pub fn update_level(&mut self, drone_id: DroneId, level: f32) {
        // Clamp level to valid range [0.0, 1.0]
        let clamped = level.clamp(0.0, 1.0);
        self.levels.insert(drone_id, clamped);
    }

    pub fn get_level(&self, drone_id: &DroneId) -> Option<f32> {
        self.levels.get(drone_id).copied()
    }

    pub fn get_state(&self, drone_id: &DroneId) -> Option<BatteryState> {
        self.get_level(drone_id).map(|level| {
            if level <= 0.15 {
                BatteryState::Critical
            } else if level <= 0.35 {
                BatteryState::Low
            } else if level <= 0.70 {
                BatteryState::Medium
            } else {
                BatteryState::High
            }
        })
    }

    pub fn is_critical(&self, drone_id: &DroneId) -> bool {
        self.get_state(drone_id) == Some(BatteryState::Critical)
    }

    pub fn needs_recharge(&self, drone_id: &DroneId, threshold: f32) -> bool {
        if let Some(level) = self.get_level(drone_id) {
            level < threshold
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_battery_monitor_creation() {
        let monitor = BatteryMonitor::new();
        assert!(monitor.levels.is_empty());
    }

    #[test]
    fn test_update_level() {
        let mut monitor = BatteryMonitor::new();
        monitor.update_level("drone_1".to_string(), 0.8);
        assert_eq!(monitor.get_level(&"drone_1".to_string()), Some(0.8));
    }

    #[test]
    fn test_level_clamping() {
        let mut monitor = BatteryMonitor::new();
        monitor.update_level("drone_1".to_string(), 1.5);
        assert_eq!(monitor.get_level(&"drone_1".to_string()), Some(1.0));

        monitor.update_level("drone_2".to_string(), -0.2);
        assert_eq!(monitor.get_level(&"drone_2".to_string()), Some(0.0));
    }

    #[test]
    fn test_battery_state() {
        let mut monitor = BatteryMonitor::new();

        monitor.update_level("drone_1".to_string(), 0.1);
        assert_eq!(monitor.get_state(&"drone_1".to_string()), Some(BatteryState::Critical));

        monitor.update_level("drone_2".to_string(), 0.25);
        assert_eq!(monitor.get_state(&"drone_2".to_string()), Some(BatteryState::Low));

        monitor.update_level("drone_3".to_string(), 0.5);
        assert_eq!(monitor.get_state(&"drone_3".to_string()), Some(BatteryState::Medium));

        monitor.update_level("drone_4".to_string(), 0.9);
        assert_eq!(monitor.get_state(&"drone_4".to_string()), Some(BatteryState::High));
    }

    #[test]
    fn test_is_critical() {
        let mut monitor = BatteryMonitor::new();

        monitor.update_level("drone_1".to_string(), 0.1);
        assert!(monitor.is_critical(&"drone_1".to_string()));

        monitor.update_level("drone_2".to_string(), 0.5);
        assert!(!monitor.is_critical(&"drone_2".to_string()));
    }

    #[test]
    fn test_needs_recharge() {
        let mut monitor = BatteryMonitor::new();

        monitor.update_level("drone_1".to_string(), 0.2);
        assert!(monitor.needs_recharge(&"drone_1".to_string(), 0.3));
        assert!(!monitor.needs_recharge(&"drone_1".to_string(), 0.15));
    }
}
