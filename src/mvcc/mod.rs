//! MVCC (Multi-Version Concurrency Control) Module
//!
//! Central coordination for all MVCC modes in GeoGraphDB.

pub mod coordinator;

pub use coordinator::{
    MvccCoordinator,
    MvccMode,
    AccessPattern,
    NodeModeMetadata,
    PlacementPolicy,
    ModeCoordinator,
    ModeSnapshot,
    UnifiedSnapshot,
    GcStats,
    CoordinatorStats,
    create_coordinator_with_real_modes,
};
