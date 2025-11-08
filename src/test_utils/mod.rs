//! Test utilities for recovery integrity testing
//!
//! This module provides infrastructure for deterministic crash injection
//! and data integrity verification during recovery testing.

pub mod faults;
pub mod oracle;

pub use faults::{CrashPoint, FaultInjector};
pub use oracle::{SnapshotOracle, VersionOracle, Checksum, NodeSnapshot};
