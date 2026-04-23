use crate::DroneId;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct BandwidthUsage {
    pub current_bps: f32,
    pub available_bps: f32,
}

impl BandwidthUsage {
    pub fn new(total_bps: f32) -> Self {
        BandwidthUsage {
            current_bps: 0.0,
            available_bps: total_bps,
        }
    }

    pub fn utilization(&self) -> f32 {
        if self.available_bps + self.current_bps > 0.0 {
            self.current_bps / (self.available_bps + self.current_bps)
        } else {
            0.0
        }
    }
}

#[derive(Debug)]
pub struct BandwidthManager {
    bandwidth: HashMap<DroneId, f32>,
}

impl BandwidthManager {
    pub fn new() -> Self {
        BandwidthManager {
            bandwidth: HashMap::new(),
        }
    }

    pub fn update_bandwidth(&mut self, drone_id: DroneId, bandwidth: f32) {
        // Clamp bandwidth to non-negative values
        self.bandwidth.insert(drone_id, bandwidth.max(0.0));
    }

    pub fn get_bandwidth(&self, drone_id: &DroneId) -> Option<f32> {
        self.bandwidth.get(drone_id).copied()
    }

    pub fn can_transmit(&self, drone_id: &DroneId, required_bandwidth: f32) -> bool {
        if let Some(available) = self.get_bandwidth(drone_id) {
            available >= required_bandwidth
        } else {
            false
        }
    }

    pub fn get_utilization(&self, drone_id: &DroneId, total_bps: f32) -> f32 {
        if let Some(used) = self.get_bandwidth(drone_id) {
            if total_bps > 0.0 {
                used / total_bps
            } else {
                0.0
            }
        } else {
            0.0
        }
    }

    pub fn is_congested(&self, drone_id: &DroneId, threshold: f32) -> bool {
        if let Some(used) = self.get_bandwidth(drone_id) {
            used >= threshold
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bandwidth_manager_creation() {
        let manager = BandwidthManager::new();
        assert!(manager.bandwidth.is_empty());
    }

    #[test]
    fn test_update_bandwidth() {
        let mut manager = BandwidthManager::new();
        manager.update_bandwidth("drone_1".to_string(), 10.0);
        assert_eq!(manager.get_bandwidth(&"drone_1".to_string()), Some(10.0));
    }

    #[test]
    fn test_bandwidth_clamping() {
        let mut manager = BandwidthManager::new();
        manager.update_bandwidth("drone_1".to_string(), -5.0);
        assert_eq!(manager.get_bandwidth(&"drone_1".to_string()), Some(0.0));
    }

    #[test]
    fn test_can_transmit() {
        let mut manager = BandwidthManager::new();
        manager.update_bandwidth("drone_1".to_string(), 10.0);

        assert!(manager.can_transmit(&"drone_1".to_string(), 5.0));
        assert!(!manager.can_transmit(&"drone_1".to_string(), 15.0));
        assert!(!manager.can_transmit(&"drone_2".to_string(), 5.0));
    }

    #[test]
    fn test_get_utilization() {
        let mut manager = BandwidthManager::new();
        manager.update_bandwidth("drone_1".to_string(), 5.0);

        let utilization = manager.get_utilization(&"drone_1".to_string(), 10.0);
        assert!((utilization - 0.5).abs() < 0.001);
    }

    #[test]
    fn test_is_congested() {
        let mut manager = BandwidthManager::new();
        manager.update_bandwidth("drone_1".to_string(), 8.0);

        assert!(manager.is_congested(&"drone_1".to_string(), 7.0));
        assert!(!manager.is_congested(&"drone_1".to_string(), 10.0));
    }

    #[test]
    fn test_bandwidth_usage() {
        let usage = BandwidthUsage::new(100.0);
        assert_eq!(usage.current_bps, 0.0);
        assert_eq!(usage.available_bps, 100.0);
        assert_eq!(usage.utilization(), 0.0);
    }
}
