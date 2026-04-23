pub mod coordinator;
pub mod battery;
pub mod bandwidth;
pub mod recharge;

// Re-exports
pub use coordinator::{ResourceCoordinator, ResourceAllocation};
pub use battery::{BatteryMonitor, BatteryLevel};
pub use bandwidth::{BandwidthMonitor, BandwidthUsage};
pub use recharge::{RechargeManager, RechargeStation};

// Type aliases
pub type DroneId = String;
pub type ResourceId = String;
