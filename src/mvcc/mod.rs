//! MVCC (Multi-Version Concurrency Control) Module
//!
//! Central coordination for all MVCC modes in GeoGraphDB.

pub mod coordinator;

pub use coordinator::{
    create_coordinator_with_real_modes, AccessPattern, CoordinatorStats, GcStats, ModeCoordinator,
    ModeSnapshot, MvccCoordinator, MvccMode, NodeModeMetadata, PlacementPolicy, UnifiedSnapshot,
};
