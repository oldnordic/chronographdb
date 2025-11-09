//! Query Engine - Phase B Capability Layer
//!
//! High-level query interfaces built on verified foundation (Phase A).
//! All query operators inherit safety guarantees from MVCC/WAL/sCRDT infrastructure.

pub mod spatial;
pub mod temporal;

// Re-export key types for convenience
pub use spatial::{SpatialJoinEngine, SpatialJoinResult};
pub use temporal::{EntityVersion, TemporalQueryEngine};
