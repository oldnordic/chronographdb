pub mod coordinator;
pub mod battery;
pub mod bandwidth;
pub mod recharge;

// Re-exports
pub use coordinator::{ResourceCoordinator, DroneResources};
pub use battery::{BatteryMonitor, BatteryState};
pub use bandwidth::{BandwidthManager, BandwidthUsage};
pub use recharge::{RechargeCoordinator, ChargingStation, ChargingSurface, RechargeUrgency, StationAvailability};

// Type aliases
pub type DroneId = String;
pub type ResourceId = String;
