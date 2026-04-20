//! Substrate-Native Algorithms for geometridb_swarm_infrastructure.
//!
//! MINECRAFT THEORY IMPLEMENTATION:
//! Maintains a Search-Local Voxel Cache to avoid redundant disk I/O.
//! 1. Demand-load chunks only when the frontier crosses a boundary.
//! 2. Perform graph expansion inside warm memory blocks.

use crate::voxel_block::{VoxelBlock, VoxelNode};
use crate::acceleration::batch_distance_filter;
use crate::swarm::SwarmNode;
use memoria_spatial_core::chunk::ChunkId;
use glam::Vec3;
use std::collections::{BinaryHeap, HashMap};
use std::cmp::Ordering;
use parking_lot::RwLock;

#[derive(Copy, Clone, PartialEq)]
struct NodeCost {
    node_id: u64,
    cost: f32,
    pos: Vec3,
}

impl Eq for NodeCost {}

impl Ord for NodeCost {
    fn cmp(&self, other: &Self) -> Ordering {
        other.cost.partial_cmp(&self.cost).unwrap_or(Ordering::Equal)
    }
}

impl PartialOrd for NodeCost {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// A search-local cache to minimize disk I/O (Minecraft style)
struct SearchContext<'a> {
    node: &'a SwarmNode,
    voxel_cache: HashMap<ChunkId, VoxelBlock>,
}

impl<'a> SearchContext<'a> {
    fn new(node: &'a SwarmNode) -> Self {
        Self {
            node,
            voxel_cache: HashMap::new(),
        }
    }

    /// Load or retrieve a voxel block (The Minecraft "Chunk" load)
    fn get_voxel(&mut self, chunk_id: &ChunkId) -> Option<&VoxelBlock> {
        if !self.voxel_cache.contains_key(chunk_id) {
            // Cold path: Only hit disk if not in local search memory
            if let Some(block) = self.node.get_block(chunk_id) {
                self.voxel_cache.insert(*chunk_id, block);
            }
        }
        self.voxel_cache.get(chunk_id)
    }
}

/// G3-A* Persistent Disk-Walk (MINECRAFT OPTIMIZED)
pub fn g3_a_star_persistent(
    node: &SwarmNode,
    start_pos: Vec3,
    goal_pos: Vec3,
    alpha: f32,
) -> Option<Vec<u64>> {
    let mut ctx = SearchContext::new(node);
    let mut open_set = BinaryHeap::new();
    let mut came_from = HashMap::new();
    let mut g_score = HashMap::new();

    // 1. Load starting chunk once
    let start_chunk = memoria_spatial_core::chunk_for_point(start_pos.x, start_pos.y, start_pos.z, 1000.0);
    let start_node = {
        let block = ctx.get_voxel(&start_chunk)?;
        find_closest_in_block(start_pos, block)?
    };

    g_score.insert(start_node.id, 0.0);
    open_set.push(NodeCost {
        node_id: start_node.id,
        cost: start_pos.distance(goal_pos),
        pos: Vec3::new(start_node.x, start_node.y, start_node.z),
    });

    while let Some(NodeCost { node_id, pos: current_pos, .. }) = open_set.pop() {
        // Goal check
        if current_pos.distance(goal_pos) < 150.0 {
            return Some(reconstruct_path(came_from, node_id));
        }

        // 2. MINECRAFT NAVIGATION: Only load 27 neighbors if moving into new territory
        let neighbors = get_spatial_neighbors_chunked(&mut ctx, node_id, current_pos);

        for neighbor in neighbors {
            let n_pos = Vec3::new(neighbor.x, neighbor.y, neighbor.z);
            let tentative_g = g_score[&node_id] + current_pos.distance(n_pos);
            
            if tentative_g < *g_score.get(&neighbor.id).unwrap_or(&f32::INFINITY) {
                came_from.insert(neighbor.id, node_id);
                g_score.insert(neighbor.id, tentative_g);
                let f_score = tentative_g + (1.0 - alpha) + alpha * n_pos.distance(goal_pos);
                open_set.push(NodeCost { node_id: neighbor.id, cost: f_score, pos: n_pos });
            }
        }
        
        if g_score.len() > 2000 { break; }
    }

    None
}

fn find_closest_in_block(pos: Vec3, block: &VoxelBlock) -> Option<VoxelNode> {
    block.nodes.iter()
        .min_by(|a, b| {
            let dist_a = pos.distance(Vec3::new(a.x, a.y, a.z));
            let dist_b = pos.distance(Vec3::new(b.x, b.y, b.z));
            dist_a.partial_cmp(&dist_b).unwrap()
        })
        .cloned()
}

/// The Minecraft Optimization: Cache-aware neighbor retrieval
fn get_spatial_neighbors_chunked(ctx: &mut SearchContext, center_id: u64, center_pos: Vec3) -> Vec<VoxelNode> {
    let query_pos = (center_pos.x, center_pos.y, center_pos.z);
    let radius_sq = 400.0 * 400.0;
    let mut neighbors = Vec::new();
    
    let center_chunk = memoria_spatial_core::chunk_for_point(center_pos.x, center_pos.y, center_pos.z, 1000.0);
    
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                let chunk_id = ChunkId::new(center_chunk.x + dx, center_chunk.y + dy, center_chunk.z + dz);
                
                // AUDIT: This call only hits the SwarmNode disk path if NOT in SearchContext cache
                if let Some(block) = ctx.get_voxel(&chunk_id) {
                    let mut xs = Vec::new();
                    let mut ys = Vec::new();
                    let mut zs = Vec::new();
                    for n in &block.nodes {
                        xs.push(n.x); ys.push(n.y); zs.push(n.z);
                    }
                    if xs.is_empty() { continue; }
                    
                    let mask = batch_distance_filter(query_pos, &xs, &ys, &zs, radius_sq);
                    for (i, &is_near) in mask.iter().enumerate() {
                        if is_near && block.nodes[i].id != center_id {
                            neighbors.push(block.nodes[i].clone());
                        }
                    }
                }
            }
        }
    }
    neighbors
}

fn reconstruct_path(came_from: HashMap<u64, u64>, mut current: u64) -> Vec<u64> {
    let mut path = vec![current];
    while let Some(&prev) = came_from.get(&current) {
        current = prev;
        path.push(current);
    }
    path.reverse();
    path
}
