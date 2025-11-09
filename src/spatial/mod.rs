//! Spatial indexing for GeoGraphDB.
//!
//! This module provides spatial indexing data structures optimized for
//! 3D-native graph databases. The primary implementation is an Octree
//! for efficient spatial partitioning and query pruning.

pub mod octree;

// Re-export the main types for convenience
pub use crate::storage::data_structures::NodePoint;
pub use octree::BoundingBox;
pub use octree::Octree;
