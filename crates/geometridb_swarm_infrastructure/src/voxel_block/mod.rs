//! VoxelBlock: Minecraft-style unified spatial-graph storage.
//!
//! Fuses physical 3D identity with graph properties into persistent 4KB blocks.

pub mod block_store;
pub mod city_gen;
pub mod city_importer;
pub mod persistent_store;

use memoria_spatial_core::chunk::ChunkId;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub use block_store::{BlockStore, PackedNode};
pub use persistent_store::{PersistentVoxelStore, ChunkManifest};

/// A physical volume of 3D space containing graph entities.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoxelBlock {
    pub chunk_id: ChunkId,
    pub nodes: Vec<VoxelNode>,
    pub metadata: BlockMetadata,
}

/// A node within a physical VoxelBlock.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoxelNode {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub community_id: u32, // Grouped by Louvain
    pub properties: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BlockMetadata {
    pub revision: u64,
    pub timestamp: u64,
    pub trust_score: f32,
}

impl VoxelBlock {
    pub fn new(chunk_id: ChunkId) -> Self {
        Self {
            chunk_id,
            nodes: Vec::new(),
            metadata: BlockMetadata::default(),
        }
    }

    pub fn add_node(&mut self, node: VoxelNode) {
        self.nodes.push(node);
        self.metadata.revision += 1;
    }
}
