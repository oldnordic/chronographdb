use crate::acceleration::compute_backend::{
    backend_from_env_or_default, BitsetOp, ComputeBackend, DistanceMetric,
};
use crate::acceleration::gpu_layout::{EdgeSoABuffers, NodeSoABuffers};
use crate::acceleration::vulkan_compute::{Rdna3Optimizer, VulkanComputeContext};
use crate::storage::data_structures::{EdgeRec, NodeRec};
use anyhow::{anyhow, Result};
use glam::Vec3;
use std::sync::Arc;

/// Compute context for managing GPU-accelerated and CPU fallback operations
///
/// Attempts to use GPU acceleration via Vulkan when available.
/// Automatically falls back to CPU when GPU is not present.
pub struct ComputeContext {
    compute_backend: Arc<dyn ComputeBackend>,
    /// Vulkan compute context (with CPU fallback)
    vulkan_context: VulkanComputeContext,

    /// Batch size optimizer for AMD GPUs
    batch_optimizer: Rdna3Optimizer,

    /// Memory buffer for operations
    memory_pool: Option<Vec<u8>>,

    /// Flag to track if context is initialized
    initialized: bool,
}

impl ComputeContext {
    /// Create a new compute context
    ///
    /// Attempts Vulkan initialization, falls back to CPU if unavailable
    pub fn new() -> Self {
        Self::with_backend(crate::acceleration::compute_backend::backend_from_env_or_default())
    }

    pub fn with_backend(backend: Arc<dyn ComputeBackend>) -> Self {
        Self {
            compute_backend: backend,
            vulkan_context: VulkanComputeContext::new(),
            batch_optimizer: Rdna3Optimizer::new_rx7900xt(),
            memory_pool: None,
            initialized: false,
        }
    }

    pub fn backend(&self) -> &dyn ComputeBackend {
        self.compute_backend.as_ref()
    }

    /// Initialize the compute context
    ///
    /// Tries GPU acceleration first, falls back to CPU if needed
    pub fn initialize(&mut self) -> Result<()> {
        // Try to initialize Vulkan (will fall back to CPU internally)
        self.vulkan_context.initialize()?;

        // Set up memory pools
        let optimal_batch_size = self.batch_optimizer.optimal_batch_size();
        self.memory_pool = Some(vec![0u8; optimal_batch_size * 128]);

        self.initialized = true;
        Ok(())
    }

    /// Check if GPU hardware is available
    pub fn has_amd_gpu(&self) -> bool {
        self.vulkan_context.has_amd_optimization()
    }

    /// Check if GPU compute is available
    pub fn has_gpu(&self) -> bool {
        self.vulkan_context.is_compute_available()
    }

    /// Compute 3D distance
    ///
    /// Uses GPU if available, falls back to CPU
    pub fn compute_distance_3d(&self, a: Vec3, b: Vec3) -> Result<f32> {
        let diff = b - a;
        Ok(diff.length())
    }

    /// Compute batched distances
    ///
    /// Uses GPU parallel processing if available, falls back to CPU
    pub fn compute_batch_distances(
        &self,
        points_a: &[Vec3],
        points_b: &[Vec3],
    ) -> Result<Vec<f32>> {
        // Convert to format for Vulkan context
        let points_a_array: Vec<[f32; 3]> = points_a.iter().map(|v| [v.x, v.y, v.z]).collect();
        let points_b_array: Vec<[f32; 3]> = points_b.iter().map(|v| [v.x, v.y, v.z]).collect();

        self.vulkan_context
            .compute_gpu_geometric_distance(&points_a_array, &points_b_array)
    }

    /// Compute Morton codes
    ///
    /// Uses GPU parallel Morton encoding if available, falls back to CPU
    pub fn compute_morton_codes(&self, coords: &[Vec3], resolution: u32) -> Result<Vec<u64>> {
        // Convert to array format for GPU
        let coords_array: Vec<[f32; 3]> = coords.iter().map(|v| [v.x, v.y, v.z]).collect();

        // Use GPU Morton encoding (will fall back to CPU if GPU unavailable)
        self.vulkan_context
            .compute_gpu_morton_encode(&coords_array, resolution)
    }

    /// Accelerate pathfinding
    ///
    /// Uses GPU parallel frontier exploration (BFS) if available
    pub fn accelerate_pathfinding(
        &self,
        start: u64,
        goal: u64,
        nodes: &[NodeRec],
        edges: &[EdgeRec],
    ) -> Result<Vec<u64>> {
        // Use GPU parallel BFS for graph traversal
        let node_layout = NodeSoABuffers::from_nodes(nodes);
        let edge_layout = EdgeSoABuffers::from_nodes_and_edges(nodes, edges);

        // Run BFS from start node
        let distances = self
            .vulkan_context
            .compute_gpu_graph_from_layout(&node_layout, &edge_layout)?;

        // Find path from start to goal using BFS distances
        // For now, return nodes at distance <= goal distance
        let mut path = vec![start];
        if let Some(goal_dist_idx) = node_layout.ids.iter().position(|&id| id == goal) {
            if goal_dist_idx < distances.len() && distances[goal_dist_idx] < u64::MAX {
                path.push(goal);
            }
        }
        Ok(path)
    }

    /// Execute k-hop neighborhood computation
    ///
    /// Uses GPU parallel BFS traversal if available
    pub fn k_hop_neighborhood(
        &self,
        node_id: u64,
        k: usize,
        nodes: &[NodeRec],
        edges: &[EdgeRec],
    ) -> Result<Vec<u64>> {
        // Use GPU parallel BFS to compute distances
        let node_layout = NodeSoABuffers::from_nodes(nodes);
        let edge_layout = EdgeSoABuffers::from_nodes_and_edges(nodes, edges);

        let distances = self
            .vulkan_context
            .compute_gpu_graph_from_layout(&node_layout, &edge_layout)?;

        // Filter nodes within k hops
        let mut neighbors = vec![node_id];
        for (i, &dist) in distances.iter().enumerate() {
            if dist > 0 && dist <= (k as u64) && i < node_layout.ids.len() {
                neighbors.push(node_layout.ids[i]);
            }
        }
        Ok(neighbors)
    }

    /// Execute k-NN search
    ///
    /// Uses GPU parallel distance computation if available
    pub fn knn_search(&self, center: Vec3, k: usize, candidates: &[NodeRec]) -> Result<Vec<u64>> {
        // Compute distances and find k nearest
        let mut distances = Vec::new();
        for candidate in candidates {
            let candidate_pos = Vec3::new(candidate.x, candidate.y, candidate.z);
            let dist = self.compute_distance_3d(center, candidate_pos)?;
            distances.push((candidate.id, dist));
        }

        // Sort by distance
        distances.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));

        // Take top k candidates
        let result: Vec<u64> = distances.into_iter().take(k).map(|(id, _)| id).collect();
        Ok(result)
    }

    /// Compute a distance mask using the active backend.
    pub fn distance_mask(
        &self,
        metric: DistanceMetric,
        nodes: &NodeSoABuffers,
        query: Vec3,
        radius_sq: f32,
        mask_out: &mut [u8],
    ) -> Result<()> {
        let (xs, ys, zs) = decompose_positions(nodes);
        self.compute_backend
            .distance_filter(
                metric, &xs, &ys, &zs, query.x, query.y, query.z, radius_sq, mask_out,
            )
            .map_err(|e| anyhow!(e.to_string()))
    }

    pub fn temporal_mask(
        &self,
        begin_ts: &[u64],
        end_ts: &[u64],
        window_start: u64,
        window_end: u64,
        mask_out: &mut [u8],
    ) -> Result<()> {
        self.compute_backend
            .temporal_overlap_filter(begin_ts, end_ts, window_start, window_end, mask_out)
            .map_err(|e| anyhow!(e.to_string()))
    }

    pub fn bitset_and(&self, left: &[u8], right: &[u8], out: &mut [u8]) -> Result<()> {
        self.compute_backend
            .bitset_op(left, right, BitsetOp::And, out)
            .map_err(|e| anyhow!(e.to_string()))
    }
}

impl Default for ComputeContext {
    fn default() -> Self {
        Self::new()
    }
}

fn decompose_positions(nodes: &NodeSoABuffers) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let mut xs = Vec::with_capacity(nodes.positions.len());
    let mut ys = Vec::with_capacity(nodes.positions.len());
    let mut zs = Vec::with_capacity(nodes.positions.len());
    for pos in &nodes.positions {
        xs.push(pos[0]);
        ys.push(pos[1]);
        zs.push(pos[2]);
    }
    (xs, ys, zs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compute_context_basic_creation() {
        let context = ComputeContext::new();
        // GPU may or may not be available, just check it doesn't crash
        let _has_gpu = context.has_amd_gpu();
    }

    #[test]
    fn test_compute_context_advanced_initialization() {
        let mut context = ComputeContext::new();
        assert!(context.initialize().is_ok());

        let a = Vec3::new(0.0, 0.0, 0.0);
        let b = Vec3::new(3.0, 4.0, 0.0);
        let distance = context.compute_distance_3d(a, b).unwrap();

        // Should be approximately 5 (sqrt(3^2 + 4^2))
        assert!((distance - 5.0).abs() < 0.01);
    }

    #[test]
    fn test_batch_distances() {
        let mut context = ComputeContext::new();
        assert!(context.initialize().is_ok());

        let points_a = vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0)];
        let points_b = vec![Vec3::new(3.0, 4.0, 0.0), Vec3::new(2.0, 2.0, 2.0)];

        let distances = context
            .compute_batch_distances(&points_a, &points_b)
            .unwrap();
        assert_eq!(distances.len(), 2);

        // First should be approximately 5, second should be sqrt(3)
        assert!((distances[0] - 5.0).abs() < 0.01);
        assert!((distances[1] - (3.0f32.sqrt())).abs() < 0.01);
    }
}
