use std::fmt;
use std::sync::Arc;
use tracing::{info, warn};

#[derive(Debug, Clone, Copy)]
pub struct SoADescriptor {
    pub len: usize,
    pub align: usize,
    pub stride_bytes: usize,
}

#[derive(Debug, Clone, Copy)]
pub enum DistanceMetric {
    L2Squared,
}

#[derive(Debug, Clone, Copy)]
pub enum BitsetOp {
    And,
}

#[derive(Debug)]
pub enum ComputeError {
    DimensionMismatch(&'static str),
    InvalidParameters(&'static str),
}

impl fmt::Display for ComputeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ComputeError::DimensionMismatch(msg) => write!(f, "dimension mismatch: {msg}"),
            ComputeError::InvalidParameters(msg) => write!(f, "invalid parameters: {msg}"),
        }
    }
}

impl std::error::Error for ComputeError {}

fn ensure_spatiotemporal_len(
    len_x: usize,
    len_y: usize,
    len_z: usize,
    len_begin: usize,
    len_end: usize,
    len_mask: usize,
) -> Result<(), ComputeError> {
    let target = len_x;
    if len_y == target
        && len_z == target
        && len_begin == target
        && len_end == target
        && len_mask == target
    {
        Ok(())
    } else {
        Err(ComputeError::DimensionMismatch(
            "spatiotemporal buffers must share the same length",
        ))
    }
}

pub trait ComputeBackend: Send + Sync {
    fn descriptor(&self) -> SoADescriptor;

    #[allow(clippy::too_many_arguments)]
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
    ) -> Result<(), ComputeError>;

    fn temporal_overlap_filter(
        &self,
        ts_begin: &[u64],
        ts_end: &[u64],
        wnd_begin: u64,
        wnd_end: u64,
        out_mask: &mut [u8],
    ) -> Result<(), ComputeError>;

    fn bitset_op(
        &self,
        left: &[u8],
        right: &[u8],
        op: BitsetOp,
        out: &mut [u8],
    ) -> Result<(), ComputeError>;

    #[allow(clippy::too_many_arguments)]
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
        wnd_begin: u64,
        wnd_end: u64,
        out_mask: &mut [u8],
    ) -> Result<(), ComputeError> {
        ensure_spatiotemporal_len(
            pos_x.len(),
            pos_y.len(),
            pos_z.len(),
            ts_begin.len(),
            ts_end.len(),
            out_mask.len(),
        )?;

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
        self.temporal_overlap_filter(ts_begin, ts_end, wnd_begin, wnd_end, &mut temporal_mask)?;

        self.bitset_op(&spatial_mask, &temporal_mask, BitsetOp::And, out_mask)
    }
}

pub struct CpuComputeBackend;

impl Default for CpuComputeBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl CpuComputeBackend {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(feature = "rocm-acceleration")]
use crate::acceleration::rocm_backend::RocmBackend as AmdRocmBackend;
#[cfg(feature = "simd-backend")]
#[cfg(feature = "simd-nightly")]
use crate::acceleration::simd_backend::SimdComputeBackend;
#[cfg(feature = "gpu-acceleration")]
use crate::acceleration::vulkan_backend::VulkanBackend;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackendKind {
    #[default]
    Auto,
    Cpu,
    #[cfg(feature = "simd-backend")]
    Simd,
    #[cfg(feature = "gpu-acceleration")]
    Vulkan,
    #[cfg(feature = "rocm-acceleration")]
    Rocm,
}

pub fn best_available_backend(kind: Option<BackendKind>) -> Arc<dyn ComputeBackend> {
    let target = backend_kind_from_env().or(kind).unwrap_or_default();

    match target {
        BackendKind::Auto => fallback_backend(),
        other => instantiate_backend(other).unwrap_or_else(fallback_backend),
    }
}

fn fallback_backend() -> Arc<dyn ComputeBackend> {
    #[cfg(feature = "gpu-acceleration")]
    if let Some(vulkan) = instantiate_backend(BackendKind::Vulkan) {
        return vulkan;
    }

    #[cfg(feature = "simd-backend")]
    if let Some(simd) = instantiate_backend(BackendKind::Simd) {
        return simd;
    }

    instantiate_backend(BackendKind::Cpu).expect("CPU backend must be available")
}

fn instantiate_backend(kind: BackendKind) -> Option<Arc<dyn ComputeBackend>> {
    match kind {
        BackendKind::Auto => None,
        #[cfg(all(feature = "simd-backend", feature = "simd-nightly"))]
        BackendKind::Simd => {
            info!(target: "geodb::compute_backend", backend = "simd", "SIMD backend selected");
            Some(Arc::new(SimdComputeBackend::new()))
        }
        #[cfg(all(feature = "simd-backend", not(feature = "simd-nightly")))]
        BackendKind::Simd => {
            warn!(target: "geodb::compute_backend", backend = "simd", "SIMD backend requires nightly; falling back to CPU");
            Some(Arc::new(CpuComputeBackend::new()))
        }
        #[cfg(feature = "gpu-acceleration")]
        BackendKind::Vulkan => {
            let mut backend = VulkanBackend::new();
            match backend.initialize() {
                Ok(_) => {
                    if backend.compute_available() {
                        info!(
                            target: "geodb::compute_backend",
                            backend = "vulkan",
                            device = backend.device_name().unwrap_or("unknown"),
                            "Vulkan backend selected"
                        );
                        Some(Arc::new(backend))
                    } else {
                        warn!(
                            target: "geodb::compute_backend",
                            backend = "vulkan",
                            "Vulkan backend initialized without GPU support"
                        );
                        None
                    }
                }
                Err(err) => {
                    warn!(
                        target: "geodb::compute_backend",
                        backend = "vulkan",
                        error = ?err,
                        "Failed to initialize Vulkan backend"
                    );
                    None
                }
            }
        }
        #[cfg(feature = "rocm-acceleration")]
        BackendKind::Rocm => match AmdRocmBackend::new() {
            Ok(backend) => {
                info!(
                    target: "geodb::compute_backend",
                    backend = "rocm",
                    "ROCm backend selected"
                );
                Some(Arc::new(backend))
            }
            Err(err) => {
                warn!(
                    target: "geodb::compute_backend",
                    backend = "rocm",
                    error = ?err,
                    "Failed to initialize ROCm backend"
                );
                None
            }
        },
        BackendKind::Cpu => {
            info!(target: "geodb::compute_backend", backend = "cpu", "CPU backend selected");
            Some(Arc::new(CpuComputeBackend::new()))
        }
    }
}

fn backend_kind_from_env() -> Option<BackendKind> {
    backend_from_var("GEODB_BACKEND").or_else(|| backend_from_var("GEODB_COMPUTE_BACKEND"))
}

fn backend_from_var(var: &str) -> Option<BackendKind> {
    let value = std::env::var(var).ok()?;
    match value.to_ascii_lowercase().as_str() {
        "auto" => Some(BackendKind::Auto),
        "cpu" => Some(BackendKind::Cpu),
        #[cfg(feature = "simd-backend")]
        "simd" => Some(BackendKind::Simd),
        #[cfg(feature = "gpu-acceleration")]
        "vulkan" => Some(BackendKind::Vulkan),
        #[cfg(feature = "rocm-acceleration")]
        "rocm" => Some(BackendKind::Rocm),
        other => {
            eprintln!("[ComputeBackend] Unknown {var} value '{other}', falling back to auto");
            None
        }
    }
}

pub fn backend_from_env_or_default() -> Arc<dyn ComputeBackend> {
    best_available_backend(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clear_env() {
        std::env::remove_var("GEODB_BACKEND");
        std::env::remove_var("GEODB_COMPUTE_BACKEND");
    }

    fn cpu_align() -> usize {
        super::instantiate_backend(BackendKind::Cpu)
            .expect("cpu backend available")
            .descriptor()
            .align
    }

    #[test]
    fn env_forces_cpu_backend() {
        clear_env();
        std::env::set_var("GEODB_BACKEND", "cpu");
        let backend = backend_from_env_or_default();
        assert_eq!(backend.descriptor().align, cpu_align());
        clear_env();
    }

    #[test]
    fn auto_matches_default() {
        clear_env();
        let baseline = backend_from_env_or_default().descriptor().align;
        std::env::set_var("GEODB_BACKEND", "auto");
        let auto_align = backend_from_env_or_default().descriptor().align;
        assert_eq!(baseline, auto_align);
        clear_env();
    }

    #[test]
    fn legacy_env_still_respected() {
        clear_env();
        std::env::set_var("GEODB_COMPUTE_BACKEND", "cpu");
        let backend = backend_from_env_or_default();
        assert_eq!(backend.descriptor().align, cpu_align());
        clear_env();
    }

    #[cfg(feature = "simd-backend")]
    #[test]
    fn env_prefers_simd_backend() {
        clear_env();
        std::env::set_var("GEODB_BACKEND", "simd");
        let backend = backend_from_env_or_default();
        let simd_align = super::instantiate_backend(BackendKind::Simd)
            .expect("simd backend available")
            .descriptor()
            .align;
        assert_eq!(backend.descriptor().align, simd_align);
        clear_env();
    }
}

impl CpuComputeBackend {
    fn ensure_len(len: usize, slices: &[usize]) -> Result<(), ComputeError> {
        if slices.iter().all(|&l| l == len) {
            Ok(())
        } else {
            Err(ComputeError::DimensionMismatch("SoA slice length mismatch"))
        }
    }
}

impl ComputeBackend for CpuComputeBackend {
    fn descriptor(&self) -> SoADescriptor {
        SoADescriptor {
            len: 0,
            align: 16,
            stride_bytes: 4,
        }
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
        CpuComputeBackend::ensure_len(pos_x.len(), &[pos_y.len(), pos_z.len(), out_mask.len()])?;

        match metric {
            DistanceMetric::L2Squared => {
                for i in 0..pos_x.len() {
                    let dx = pos_x[i] - query_x;
                    let dy = pos_y[i] - query_y;
                    let dz = pos_z[i] - query_z;
                    let dist_sq = dx * dx + dy * dy + dz * dz;
                    out_mask[i] = (dist_sq <= radius_sq) as u8;
                }
            }
        }
        Ok(())
    }

    fn temporal_overlap_filter(
        &self,
        ts_begin: &[u64],
        ts_end: &[u64],
        wnd_begin: u64,
        wnd_end: u64,
        out_mask: &mut [u8],
    ) -> Result<(), ComputeError> {
        if wnd_begin > wnd_end {
            return Err(ComputeError::InvalidParameters("window begin > end"));
        }
        CpuComputeBackend::ensure_len(ts_begin.len(), &[ts_end.len(), out_mask.len()])?;

        for i in 0..ts_begin.len() {
            let overlaps = ts_begin[i] <= wnd_end && ts_end[i] >= wnd_begin;
            out_mask[i] = overlaps as u8;
        }
        Ok(())
    }

    fn bitset_op(
        &self,
        left: &[u8],
        right: &[u8],
        op: BitsetOp,
        out: &mut [u8],
    ) -> Result<(), ComputeError> {
        CpuComputeBackend::ensure_len(left.len(), &[right.len(), out.len()])?;
        match op {
            BitsetOp::And => {
                for i in 0..left.len() {
                    out[i] = left[i] & right[i];
                }
            }
        }
        Ok(())
    }
}
