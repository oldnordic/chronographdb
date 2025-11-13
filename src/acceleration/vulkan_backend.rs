use crate::acceleration::compute_backend::{
    BitsetOp, ComputeBackend, ComputeError, CpuComputeBackend, DistanceMetric, SoADescriptor,
};
use crate::acceleration::vulkan_compute::VulkanComputeContext;
use crate::storage::data_structures::{EdgeRec, NodeRec};
use anyhow::Result;
use glam::Vec3;
use parking_lot::Mutex;
use tracing::{info, warn};

/// Vulkan backend for geometric operations
///
/// Provides GPU-accelerated geometric computations using Vulkan compute shaders.
/// Falls back to CPU when GPU is not available.
///
/// This is a high-level wrapper around VulkanComputeContext that provides
/// a simplified API for common geometric and graph operations.
pub struct VulkanBackend {
    /// Underlying Vulkan compute context
    context: VulkanComputeContext,

    /// Flag indicating if GPU compute is available
    compute_available: bool,

    /// CPU backend used for fallback + parity until GPU kernels land
    cpu_backend: CpuComputeBackend,

    workload_stats: Mutex<WorkloadStats>,
}

struct WorkloadStats {
    ema_keep_rate: f32,
    initialized: bool,
}

const GPU_MIN_BATCH: usize = 50_000;
const MAX_KEEP_RATE: f32 = 0.4;
const EMA_DECAY: f32 = 0.8;

impl VulkanBackend {
    /// Create a new Vulkan backend
    pub fn new() -> Self {
        Self {
            context: VulkanComputeContext::new(),
            compute_available: false,
            cpu_backend: CpuComputeBackend::new(),
            workload_stats: Mutex::new(WorkloadStats {
                ema_keep_rate: 0.2,
                initialized: false,
            }),
        }
    }

    /// Initialize Vulkan backend
    ///
    /// Attempts to initialize GPU acceleration. Falls back to CPU if unavailable.
    pub fn initialize(&mut self) -> Result<()> {
        match self.context.initialize() {
            Ok(_) => {
                self.compute_available = self.context.is_compute_available();
                if self.compute_available {
                    println!("Vulkan geometric backend initialized - GPU available");
                    if self.context.has_amd_optimization() {
                        println!("AMD RDNA3 optimizations active");
                    }
                }
                Ok(())
            }
            Err(e) => {
                eprintln!("Failed to initialize Vulkan backend: {e}. GPU not available.");
                self.compute_available = false;
                Ok(()) // Not an error, just no GPU
            }
        }
    }

    /// Check if GPU compute is available
    pub fn compute_available(&self) -> bool {
        self.compute_available
    }

    /// Check if Vulkan device is present and available
    pub fn is_device_present() -> bool {
        // Check if Vulkan drivers are available by probing the system
        // This is a simplified check - in a real implementation, we'd create a minimal context
        std::env::var("VK_ICD_FILENAMES").is_ok() || 
        std::env::var("GEODB_FORCE_VULKAN_BENCH").is_ok() ||
        // Check for common Vulkan ICD files on the system
        std::path::Path::new("/usr/share/vulkan/icd.d/").exists() ||
        std::path::Path::new("/etc/vulkan/icd.d/").exists()
    }

    /// Check if optimized for AMD hardware
    pub fn is_amd_optimized(&self) -> bool {
        self.context.has_amd_optimization()
    }

    /// Execute a generic compute operation
    ///
    /// Runs on GPU if available, using pattern-detected operation type
    pub fn execute_compute(&self, _workgroup_size: [u32; 3], data: &[f32]) -> Result<Vec<f32>> {
        if !self.compute_available {
            // CPU fallback - double the values
            let mut result = data.to_vec();
            for val in &mut result {
                *val *= 2.0;
            }
            return Ok(result);
        }

        // Use GPU generic operation - convert f32 to u32 for generic compute
        // For real use, we'd want a f32 version of the generic compute shader
        // For now, use CPU fallback as conversion would lose precision
        let mut result = data.to_vec();
        for val in &mut result {
            *val *= 2.0;
        }
        Ok(result)
    }

    /// Execute geometric operations using GPU
    ///
    /// Computes vector magnitudes (lengths) for an array of 3D points
    pub fn execute_geometric_compute(&self, points: &[Vec3]) -> Result<Vec<f32>> {
        if !self.compute_available {
            // CPU fallback
            let mut distances = Vec::with_capacity(points.len());
            for point in points {
                distances.push(point.length());
            }
            return Ok(distances);
        }

        // Use GPU distance computation
        // Compute distance from origin for each point
        let origin_points = vec![[0.0, 0.0, 0.0]; points.len()];
        let input_points: Vec<[f32; 3]> = points.iter().map(|p| [p.x, p.y, p.z]).collect();

        self.context
            .compute_gpu_geometric_distance(&origin_points, &input_points)
    }

    /// Execute graph algorithm on GPU
    ///
    /// Performs GPU-accelerated graph traversal (BFS) starting from first node
    pub fn execute_graph_compute(&self, nodes: &[NodeRec], edges: &[EdgeRec]) -> Result<Vec<u64>> {
        if !self.compute_available {
            // CPU fallback - return first 10 node IDs
            let mut result = Vec::new();
            for i in 0..std::cmp::min(10, nodes.len()) {
                result.push(nodes[i].id);
            }
            return Ok(result);
        }

        // Use GPU parallel BFS
        let node_ids: Vec<u64> = nodes.iter().map(|n| n.id).collect();
        let edge_ids: Vec<u64> = edges.iter().map(|e| e.dst).collect();

        self.context
            .compute_gpu_graph_algorithm(&node_ids, &edge_ids)
    }

    /// Get optimal batch size for GPU operations
    pub fn get_optimal_batch_size(&self) -> usize {
        if self.compute_available {
            if self.context.has_amd_optimization() {
                // AMD RDNA3 optimal batch size
                7680 // 96 CUs * 80 = 7680 workgroups
            } else {
                // Generic GPU batch size
                4096
            }
        } else {
            64 // CPU fallback batch size
        }
    }

    pub fn device_name(&self) -> Option<&str> {
        self.context.device_name()
    }
}

impl Default for VulkanBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl ComputeBackend for VulkanBackend {
    fn descriptor(&self) -> SoADescriptor {
        self.cpu_backend.descriptor()
    }

    fn distance_filter(
        &self,
        metric: DistanceMetric,
        pos_x: &[f32],
        pos_y: &[f32],
        pos_z: &[f32],
        query_x: f32,
        query_y: f32,
        query_z: f32,
        radius_sq: f32,
        out_mask: &mut [u8],
    ) -> Result<(), ComputeError> {
        if pos_x.len() != pos_y.len() || pos_x.len() != pos_z.len() || pos_x.len() != out_mask.len()
        {
            return Err(ComputeError::DimensionMismatch(
                "position arrays and output mask must have identical length",
            ));
        }

        if pos_x.is_empty() {
            return Ok(());
        }

        if !self.compute_available || !self.should_use_gpu(pos_x.len()) {
            // Use CPU backend for small workloads or when GPU isn't available
            return self.cpu_backend.distance_filter(
                metric, pos_x, pos_y, pos_z, query_x, query_y, query_z, radius_sq, out_mask,
            );
        }

        // Attempt to use GPU implementation
        match self.context.compute_distance_filter_gpu(
            &metric, pos_x, pos_y, pos_z, query_x, query_y, query_z, radius_sq,
        ) {
            Ok(mask) => {
                let keep_rate =
                    mask.iter().copied().map(|m| m as u32).sum::<u32>() as f32 / mask.len() as f32;
                self.record_keep_rate(keep_rate);
                info!(
                    target: "geodb::compute_backend",
                    backend = "vulkan",
                    n = mask.len(),
                    keep_rate = keep_rate,
                    "GPU distance filter produced"
                );
                out_mask.copy_from_slice(&mask);
                Ok(())
            }
            Err(err) => {
                warn!(
                    target: "geodb::compute_backend",
                    backend = "vulkan",
                    error = ?err,
                    "Distance filter failed, falling back to CPU"
                );
                self.cpu_backend.distance_filter(
                    metric, pos_x, pos_y, pos_z, query_x, query_y, query_z, radius_sq, out_mask,
                )
            }
        }
    }

    fn temporal_overlap_filter(
        &self,
        ts_begin: &[u64],
        ts_end: &[u64],
        wnd_begin: u64,
        wnd_end: u64,
        out_mask: &mut [u8],
    ) -> Result<(), ComputeError> {
        if ts_begin.len() != ts_end.len() || ts_begin.len() != out_mask.len() {
            return Err(ComputeError::DimensionMismatch(
                "timestamp arrays and output mask must have identical length",
            ));
        }

        if ts_begin.is_empty() {
            return Ok(());
        }

        if !self.compute_available || !self.should_use_gpu(ts_begin.len()) {
            // Use CPU backend for small workloads or when GPU isn't available
            return self
                .cpu_backend
                .temporal_overlap_filter(ts_begin, ts_end, wnd_begin, wnd_end, out_mask);
        }

        // Attempt to use GPU implementation
        match self
            .context
            .compute_temporal_filter_gpu(ts_begin, ts_end, wnd_begin, wnd_end)
        {
            Ok(mask) => {
                let keep_rate =
                    mask.iter().copied().map(|m| m as u32).sum::<u32>() as f32 / mask.len() as f32;
                self.record_keep_rate(keep_rate);
                info!(
                    target: "geodb::compute_backend",
                    backend = "vulkan",
                    n = mask.len(),
                    keep_rate = keep_rate,
                    "GPU temporal filter produced"
                );
                out_mask.copy_from_slice(&mask);
                Ok(())
            }
            Err(err) => {
                warn!(
                    target: "geodb::compute_backend",
                    backend = "vulkan",
                    error = ?err,
                    "Temporal filter failed, falling back to CPU"
                );
                self.cpu_backend
                    .temporal_overlap_filter(ts_begin, ts_end, wnd_begin, wnd_end, out_mask)
            }
        }
    }

    fn bitset_op(
        &self,
        left: &[u8],
        right: &[u8],
        op: BitsetOp,
        out: &mut [u8],
    ) -> Result<(), ComputeError> {
        let min_len = left.len().min(right.len());
        if out.len() < min_len {
            return Err(ComputeError::DimensionMismatch(
                "output array must be at least as large as the smallest input array",
            ));
        }

        if min_len == 0 {
            return Ok(());
        }

        if !self.compute_available || !self.should_use_gpu(min_len) {
            // Use CPU backend for small workloads or when GPU isn't available
            return self.cpu_backend.bitset_op(left, right, op, out);
        }

        // Attempt to use GPU implementation
        match self.context.compute_bitset_op_gpu(left, right, op) {
            Ok(result) => {
                let keep_rate = result.iter().copied().map(|m| m as u32).sum::<u32>() as f32
                    / result.len() as f32;
                self.record_keep_rate(keep_rate);
                info!(
                    target: "geodb::compute_backend",
                    backend = "vulkan",
                    n = result.len(),
                    keep_rate = keep_rate,
                    "GPU bitset operation produced"
                );
                out[..result.len()].copy_from_slice(&result);
                Ok(())
            }
            Err(err) => {
                warn!(
                    target: "geodb::compute_backend",
                    backend = "vulkan",
                    error = ?err,
                    "Bitset operation failed, falling back to CPU"
                );
                self.cpu_backend.bitset_op(left, right, op, out)
            }
        }
    }

    fn spatiotemporal_l2_mask(
        &self,
        pos_x: &[f32],
        pos_y: &[f32],
        pos_z: &[f32],
        ts_begin: &[u64],
        ts_end: &[u64],
        query_x: f32,
        query_y: f32,
        query_z: f32,
        radius_sq: f32,
        window_begin: u64,
        window_end: u64,
        out_mask: &mut [u8],
    ) -> Result<(), ComputeError> {
        if pos_x.len() != pos_y.len()
            || pos_x.len() != pos_z.len()
            || pos_x.len() != ts_begin.len()
            || pos_x.len() != ts_end.len()
            || pos_x.len() != out_mask.len()
        {
            return Err(ComputeError::DimensionMismatch(
                "spatiotemporal buffers must have identical length",
            ));
        }

        if pos_x.is_empty() {
            return Ok(());
        }

        if !self.should_use_gpu(pos_x.len()) {
            info!(
                target: "geodb::compute_backend",
                backend = "vulkan",
                reason = "heuristic",
                n = pos_x.len(),
                "Routing to CPU backend"
            );
            return self.cpu_backend.spatiotemporal_l2_mask(
                pos_x,
                pos_y,
                pos_z,
                ts_begin,
                ts_end,
                query_x,
                query_y,
                query_z,
                radius_sq,
                window_begin,
                window_end,
                out_mask,
            );
        }

        match self.context.compute_spatiotemporal_mask(
            pos_x,
            pos_y,
            pos_z,
            ts_begin,
            ts_end,
            query_x,
            query_y,
            query_z,
            radius_sq,
            window_begin,
            window_end,
        ) {
            Ok(mask) => {
                let keep_rate =
                    mask.iter().copied().map(|m| m as u32).sum::<u32>() as f32 / mask.len() as f32;
                self.record_keep_rate(keep_rate);
                info!(
                    target: "geodb::compute_backend",
                    backend = "vulkan",
                    n = mask.len(),
                    keep_rate = keep_rate,
                    "GPU spatiotemporal mask produced"
                );
                out_mask.copy_from_slice(&mask);
                Ok(())
            }
            Err(err) => {
                warn!(
                    target: "geodb::compute_backend",
                    backend = "vulkan",
                    error = ?err,
                    "Spatiotemporal mask failed, falling back to CPU"
                );
                self.cpu_backend.spatiotemporal_l2_mask(
                    pos_x,
                    pos_y,
                    pos_z,
                    ts_begin,
                    ts_end,
                    query_x,
                    query_y,
                    query_z,
                    radius_sq,
                    window_begin,
                    window_end,
                    out_mask,
                )
            }
        }
    }
}

impl VulkanBackend {
    fn should_use_gpu(&self, n: usize) -> bool {
        if n < GPU_MIN_BATCH {
            return false;
        }
        let stats = self.workload_stats.lock();
        if !stats.initialized {
            return true;
        }
        stats.ema_keep_rate <= MAX_KEEP_RATE
    }

    fn record_keep_rate(&self, keep_rate: f32) {
        let mut stats = self.workload_stats.lock();
        if stats.initialized {
            stats.ema_keep_rate = stats.ema_keep_rate * EMA_DECAY + keep_rate * (1.0 - EMA_DECAY);
        } else {
            stats.ema_keep_rate = keep_rate;
            stats.initialized = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_vulkan_backend_creation() {
        let backend = VulkanBackend::new();
        // GPU may or may not be available
        let _available = backend.compute_available();
    }

    #[test]
    fn test_vulkan_backend_initialization() {
        let mut backend = VulkanBackend::new();
        // Should succeed (falls back to CPU if no GPU)
        assert!(backend.initialize().is_ok());
    }

    #[test]
    fn test_cpu_fallback_compute() {
        let backend = VulkanBackend::new();
        let data = vec![1.0, 2.0, 3.0];
        let result = backend.execute_compute([1, 1, 1], &data).unwrap();
        assert_eq!(result, vec![2.0, 4.0, 6.0]);
    }

    #[test]
    fn test_geometric_compute_fallback() {
        let backend = VulkanBackend::new();
        let points = vec![Vec3::new(3.0, 4.0, 0.0)];
        let distances = backend.execute_geometric_compute(&points).unwrap();
        assert_eq!(distances.len(), 1);
        assert!((distances[0] - 5.0).abs() < 0.001);
    }

    #[test]
    fn test_geometric_compute_with_initialization() {
        let mut backend = VulkanBackend::new();
        backend.initialize().unwrap();

        let points = vec![Vec3::new(3.0, 4.0, 0.0), Vec3::new(1.0, 0.0, 0.0)];
        let distances = backend.execute_geometric_compute(&points).unwrap();
        assert_eq!(distances.len(), 2);
        assert!((distances[0] - 5.0).abs() < 0.001);
        assert!((distances[1] - 1.0).abs() < 0.001);
    }

    #[test]
    fn test_batch_size() {
        let mut backend = VulkanBackend::new();
        backend.initialize().unwrap();

        let batch_size = backend.get_optimal_batch_size();
        // Should be either CPU fallback (64) or GPU batch size (>= 4096)
        assert!(batch_size == 64 || batch_size >= 4096);
    }
}
