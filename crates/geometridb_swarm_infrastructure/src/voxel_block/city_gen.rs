//! CityGenerator: High-fidelity street graph generation.
//!
//! Generates a Manhattan-style grid of nodes and edges for locality testing.

use crate::voxel_block::VoxelNode;
use std::collections::HashMap;

pub struct CityMap {
    pub nodes: Vec<VoxelNode>,
    pub adjacency: HashMap<u64, Vec<u64>>,
}

pub fn generate_manhattan_city(blocks_x: i32, blocks_y: i32, nodes_per_block: i32) -> CityMap {
    let mut nodes = Vec::new();
    let mut adjacency = HashMap::new();
    let mut id_counter = 0;

    for bx in 0..blocks_x {
        for by in 0..blocks_y {
            // Create a neighborhood of nodes
            let mut block_node_ids = Vec::new();
            for n in 0..nodes_per_block {
                let id = id_counter;
                id_counter += 1;
                
                // Position nodes within the city block (1000m x 1000m blocks)
                let x = (bx as f32 * 1000.0) + (n as f32 * 50.0);
                let y = (by as f32 * 1000.0) + (n as f32 * 50.0);
                let z = 0.0; // Ground level

                nodes.push(VoxelNode {
                    id, x, y, z,
                    community_id: 0, // Assigned later by Louvain
                    properties: HashMap::new(),
                });
                block_node_ids.push(id);
            }

            // Connect nodes within the block (The Neighborhood)
            for i in 0..block_node_ids.len() {
                let src = block_node_ids[i];
                let entry = adjacency.entry(src).or_insert(Vec::new());
                if i > 0 { entry.push(block_node_ids[i-1]); }
                if i < block_node_ids.len() - 1 { entry.push(block_node_ids[i+1]); }
            }
        }
    }

    CityMap { nodes, adjacency }
}
