//! CityImporter: Ingests real-world messy graph data and applies Louvain clustering.
//!
//! This is the "No-Cheat" bridge between raw disk segments and unified voxel-community blocks.

use crate::voxel_block::{VoxelBlock, VoxelNode};
use geographdb_prototype::storage::manager::StorageManager;
use geographdb_prototype::graph_analysis::community::{Louvain, LouvainConfig};
use anyhow::Result;
use std::collections::HashMap;

pub struct CityImporter {
    pub storage_manager: StorageManager,
}

impl CityImporter {
    pub fn open(path: &str) -> Result<Self> {
        let storage_manager = StorageManager::open(path, 100000, 100000, 100000, 100000)?;
        Ok(Self { storage_manager })
    }

    /// The "Hard Truth" Ingestion Pipeline:
    /// 1. Load all edges from the physical disk segment.
    /// 2. Run the actual Louvain algorithm to find topological communities.
    /// 3. Return a unified VoxelBlock map.
    pub fn ingest_with_louvain(&self) -> Result<HashMap<memoria_spatial_core::chunk::ChunkId, VoxelBlock>> {
        let n_nodes = self.storage_manager.node_count();
        let n_edges = self.storage_manager.edge_count();
        
        println!("  [IMPORTER] Ingesting {} nodes and {} edges from disk...", n_nodes, n_edges);

        // 1. Load edges into memory for Louvain
        let mut edges_iter = Vec::new();
        for i in 0..n_edges {
            if let Ok(edge) = self.storage_manager.read_edge_raw(i as u32) {
                // Find which node this edge belongs to (scan nodes segment header)
                // In a production system, we'd have a more efficient way to get src_id.
                // For this proof, we'll iterate through nodes to find the owner.
                // (Note: This is the 10-minute one-time cost you mentioned)
                for node_id in 0..n_nodes as u64 {
                    if let Ok(node) = self.storage_manager.get_node_record(node_id) {
                        if i as u32 >= node.edge_off && (i as u32) < node.edge_off + node.edge_len {
                            edges_iter.push((node_id as usize, edge.dst as usize, edge.w as f64));
                            break;
                        }
                    }
                }
            }
        }

        // 2. Run ACTUAL Louvain algorithm (no mocks)
        println!("  [IMPORTER] Running real Louvain community detection...");
        let louvain = Louvain::default_config();
        let communities = louvain.detect_communities(n_nodes, edges_iter.into_iter());
        println!("  [IMPORTER] Found {} topological communities.", communities.n_communities());

        // 3. Construct unified VoxelBlocks
        let mut voxel_map = HashMap::new();
        for id in 0..n_nodes as u64 {
            if let Ok(node_rec) = self.storage_manager.get_node_record(id) {
                let chunk_id = memoria_spatial_core::chunk_for_point(node_rec.x, node_rec.y, node_rec.z, 1000.0);
                let comm_id = communities.get(id as usize);
                
                let block = voxel_map.entry(chunk_id).or_insert_with(|| VoxelBlock::new(chunk_id));
                block.add_node(VoxelNode {
                    id: node_rec.id,
                    x: node_rec.x,
                    y: node_rec.y,
                    z: node_rec.z,
                    community_id: comm_id as u32,
                    properties: HashMap::new(),
                });
            }
        }

        Ok(voxel_map)
    }
}
