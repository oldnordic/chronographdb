use crate::acceleration::compute_backend::{BitsetOp, ComputeBackend, ComputeError, DistanceMetric, SoADescriptor};
use crate::acceleration::amd_rocm::AmdRocmBackend;
use anyhow::Result;
use parking_lot::Mutex;
use std::sync::{Arc, Mutex as StdMutex};
use tracing::{info, warn};

/// ROCm compute backend
///
/// Provides GPU-accelerated operations using AMD's HIP runtime.
/// Falls back to CPU when ROCm is not available.
pub struct RocmComputeBackend {
    /// Wrapped ROCm backend in a thread-safe container
    backend: Arc<Mutex<AmdRocmBackend>>,
    
    /// Flag indicating if GPU compute is available
    compute_available: bool,

    /// CPU backend used for fallback
    cpu_backend: crate::acceleration::compute_backend::CpuComputeBackend,

    workload_stats: StdMutex<WorkloadStats>,
}

struct WorkloadStats {
    ema_keep_rate: f32,
    initialized: bool,
}

const GPU_MIN_BATCH: usize = 50_000;
const MAX_KEEP_RATE: f32 = 0.4;
const EMA_DECAY: f32 = 0.8;

impl RocmComputeBackend {
    /// Create a new ROCm compute backend
    pub fn new() -> Self {
        Self {
            backend: AmdRocmBackend::new(),
            compute_available: false,
            cpu_backend: crate::acceleration::compute_backend::CpuComputeBackend::new(),
            workload_stats: Mutex::new(WorkloadStats {
                ema_keep_rate: 0.2,
                initialized: false,
            }),
        }
    }

    /// Initialize ROCm backend
    pub fn initialize(&mut self) -> Result<()> {
        match self.backend.initialize() {
            Ok(_) => {
                self.compute_available = self.backend.is_gpu_ready(); // Updated to use new method
                if self.compute_available {
                    println!("ROCm geometric backend initialized - AMD GPU available");
                    let hints = self.backend.get_optimization_hints();
                    println!("AMD GPU compute units: {}", hints.compute_units);
                    println!("Wavefront size: {}", hints.wavefront_size);
                }
                Ok(())
            }
            Err(e) => {
                eprintln!("Failed to initialize ROCm backend: {e}. AMD GPU not available.");
                self.compute_available = false;
                Ok(()) // Not an error, just no GPU
            }
        }
    }

    /// Check if GPU compute is available
    pub fn compute_available(&self) -> bool {
        self.compute_available
    }

    /// Get optimal batch size for GPU operations
    pub fn get_optimal_batch_size(&self) -> usize {
        if self.compute_available {
            // RDNA3 optimal batch: compute units * waves per CU * wavefront size
            let hints = self.backend.get_optimization_hints();
            (hints.compute_units as usize) * 8 * (hints.wavefront_size as usize)
        } else {
            64 // CPU fallback batch size
        }
    }

    pub fn device_name(&self) -> Option<&str> {
        // This would be implemented when device properties are properly exposed
        Some("AMD ROCm Device")
    }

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

impl Default for RocmComputeBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl ComputeBackend for RocmComputeBackend {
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
        if pos_x.len() != pos_y.len() || pos_x.len() != pos_z.len() || pos_x.len() != out_mask.len() {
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
        match unsafe {
            self.backend.execute_distance_filter_kernel(
                pos_x,
                pos_y,
                pos_z,
                [query_x, query_y, query_z],
                radius_sq,
            )
        } {
            Ok(gpu_result) => {
                // Copy GPU results to output buffer
                let keep_rate = gpu_result.iter().copied().map(|m| m as u32).sum::<u32>() as f32 / gpu_result.len() as f32;
                self.record_keep_rate(keep_rate);
                info!(
                    target: "geodb::compute_backend",
                    backend = "rocm",
                    n = gpu_result.len(),
                    keep_rate = keep_rate,
                    "ROCm distance filter produced"
                );
                out_mask.copy_from_slice(&gpu_result);
                Ok(())
            }
            Err(err) => {
                warn!(
                    target: "geodb::compute_backend",
                    backend = "rocm",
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
            return self.cpu_backend
                .temporal_overlap_filter(ts_begin, ts_end, wnd_begin, wnd_end, out_mask);
        }

        // Attempt to use GPU implementation
        match unsafe {
            self.backend.execute_temporal_filter_kernel(
                ts_begin,
                ts_end,
                wnd_begin,
                wnd_end,
            )
        } {
            Ok(gpu_result) => {
                // Copy GPU results to output buffer
                let keep_rate = gpu_result.iter().copied().map(|m| m as u32).sum::<u32>() as f32 / gpu_result.len() as f32;
                self.record_keep_rate(keep_rate);
                info!(
                    target: "geodb::compute_backend",
                    backend = "rocm",
                    n = gpu_result.len(),
                    keep_rate = keep_rate,
                    "ROCm temporal filter produced"
                );
                out_mask.copy_from_slice(&gpu_result);
                Ok(())
            }
            Err(err) => {
                warn!(
                    target: "geodb::compute_backend",
                    backend = "rocm",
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
        let min_len = left.len().min(right.len()).min(out.len());
        
        if min_len == 0 {
            return Ok(());
        }

        if !self.compute_available || !self.should_use_gpu(min_len) {
            // Use CPU backend for small workloads or when GPU isn't available
            return self.cpu_backend.bitset_op(left, right, op, out);
        }

        // Attempt to use GPU implementation
        let op_code = match op {
            BitsetOp::And => 0u32, // AND operation code
        };

        match unsafe {
            self.backend.execute_bitset_op_kernel(
                left,
                right,
                op_code,
            )
        } {
            Ok(gpu_result) => {
                // Copy GPU results to output buffer
                let keep_rate = gpu_result.iter().copied().map(|m| m as u32).sum::<u32>() as f32 / gpu_result.len() as f32;
                self.record_keep_rate(keep_rate);
                info!(
                    target: "geodb::compute_backend",
                    backend = "rocm",
                    n = gpu_result.len(),
                    keep_rate = keep_rate,
                    "ROCm bitset operation produced"
                );
                // Truncate if needed to fit output
                let copy_len = gpu_result.len().min(out.len());
                out[0..copy_len].copy_from_slice(&gpu_result[0..copy_len]);
                Ok(())
            }
            Err(err) => {
                warn!(
                    target: "geodb::compute_backend",
                    backend = "rocm",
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
                backend = "rocm",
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

        // Perform both spatial and temporal filtering using GPU
        let mut spatial_mask = vec![0u8; pos_x.len()];
        self.distance_filter(
            DistanceMetric::L2Squared,
            pos_x,
            pos_y,
            pos_z,
            query_x,
            query_y,
            query_z,
            radius_sq,
            &mut spatial_mask,
        )?;

        let mut temporal_mask = vec![0u8; pos_x.len()];
        self.temporal_overlap_filter(ts_begin, ts_end, window_begin, window_end, &mut temporal_mask)?;

        // Combine masks using bitset operation
        self.bitset_op(&spatial_mask, &temporal_mask, BitsetOp::And, out_mask)?;

        let keep_rate =
            out_mask.iter().copied().map(|m| m as u32).sum::<u32>() as f32 / out_mask.len() as f32;
        self.record_keep_rate(keep_rate);
        info!(
            target: "geodb::compute_backend",
            backend = "rocm",
            n = out_mask.len(),
            keep_rate = keep_rate,
            "ROCm spatiotemporal mask produced"
        );

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rocm_backend_creation() {
        let backend = RocmComputeBackend::new();
        assert!(!backend.compute_available());
    }

    #[test]
    fn test_rocm_backend_initialization() {
        let mut backend = RocmComputeBackend::new();
        // Should succeed (falls back to CPU if no GPU)
        let result = backend.initialize();
        if result.is_ok() {
            println!("ROCm backend initialization attempted");
        } else {
            println!("ROCm backend initialization failed as expected without AMD GPU");
        }
    }
}