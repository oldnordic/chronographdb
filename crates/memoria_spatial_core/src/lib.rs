//! Memoria Spatial Core - Private Internal Crate
//!
//! This crate provides the spatial locality substrate extracted from GeoMetriDB
//! for internal use by Memoria only. It is NOT intended for public release.
//!
//! # Purpose
//!
//! Provides:
//! - 3D chunk-based spatial partitioning (Minecraft-style)
//! - Chunk-aware physical layout for cache-efficient access
//! - Node-data colocation for hot-path locality
//!
//! # Usage (Internal Only)
//!
//! Add to your `Cargo.toml`:
//! ```toml
//! [dependencies]
//! memoria_spatial_core = { path = "path/to/crates/memoria_spatial_core", publish = false }
//! ```
//!
//! # Privacy Notice
//!
//! This crate is marked `publish = false` and is intended solely for internal
//! Memoria development. Do not redistribute or publish to crates.io.

#![warn(missing_docs)]

pub mod chunk;
pub mod chunk_node_data;
pub mod chunk_physical;
pub mod morton;
pub mod octree;
pub mod temporal_octree;

/// Minimal node position representation for spatial indexing.
///
/// This is a lightweight struct containing only the node's ID and 3D coordinates.
/// It is the minimal input needed for chunk assignment and spatial queries.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NodePoint {
    /// Unique node identifier
    pub id: u64,
    /// X coordinate in world space
    pub x: f32,
    /// Y coordinate in world space
    pub y: f32,
    /// Z coordinate in world space
    pub z: f32,
}

impl NodePoint {
    /// Create a new NodePoint with the given ID and coordinates.
    pub fn new(id: u64, x: f32, y: f32, z: f32) -> Self {
        Self { id, x, y, z }
    }
}

// Re-export main types for convenience
pub use chunk::{
    chunk_for_node, chunk_for_point, ChunkBounds, ChunkConfig, ChunkId, ChunkIndex,
    ChunkIndexMemoryStats, ChunkStatistics, ChunkRegionIterator, DEFAULT_CHUNK_SIZE,
    MAX_NEIGHBOR_CHUNKS,
};
pub use chunk_node_data::{
    ChunkNodeData, ChunkNodeDataBuilder, ChunkNodeDataStats, NodeHotData,
};
pub use chunk_physical::{
    compare_locality, ChunkPhysicalLayout, ChunkPhysicalStats, LocalityComparison,
};
pub use morton::{
    morton_decode_3d, morton_distance, morton_encode_3d, morton_encode_3d_f32,
    morton_encode_3d_f32_range, morton_within_threshold,
};
pub use octree::{Octree, OctreeNode, BoundingBox, OctreeStats, OctreeQueryStats};
pub use temporal_octree::{
    TemporalOctree, TemporalOctreeNode, BoundingVolume4D, TimeInterval,
    TemporalNodePoint, TemporalDirection, TemporalPredicate,
    TemporalQueryStats, TemporalOctreeStats, Timestamp,
};

/// Version of this internal crate.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
