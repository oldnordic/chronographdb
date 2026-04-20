//! GeoMetriDB Swarm Infrastructure
//! 
//! Unified Voxel-Block storage and multi-instance orchestration.

pub mod voxel_block;
pub mod swarm;
pub mod algorithms;
pub mod consensus;
pub mod acceleration;

pub use swarm::SwarmNode;
pub use voxel_block::{VoxelBlock, VoxelNode, BlockMetadata, PersistentVoxelStore, ChunkManifest};
