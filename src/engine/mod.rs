//! Query Engine - Phase B Capability Layer
//!
//! High-level query interfaces built on verified foundation (Phase A).
//! All query operators inherit safety guarantees from MVCC/WAL/sCRDT infrastructure.

pub mod temporal;
pub mod spatial;

// Re-export key types for convenience
pub use temporal::{EntityVersion, TemporalQueryEngine};
pub use spatial::{SpatialJoinEngine, SpatialJoinResult};
