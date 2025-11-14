//! GPU Error types for rocPRIM integration
//!
//! Provides error handling for GPU operations with descriptive error messages.

/// Error types for GPU operations
#[derive(Debug)]
pub enum GpuError {
    /// GPU memory allocation failed
    AllocationFailed(i32),

    /// GPU memory copy failed
    MemcpyFailed(i32),

    /// rocPRIM operation failed
    RocPrimFailed(i32),

    /// Invalid parameter passed to GPU function
    InvalidParameter(String),

    /// GPU device not initialized
    NotInitialized,

    /// GPU device unavailable
    DeviceUnavailable(String),

    /// Temp storage size query failed
    TempStorageQueryFailed(i32),

    /// Kernel launch failed
    KernelLaunchFailed(i32),
}

impl std::fmt::Display for GpuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GpuError::AllocationFailed(code) => write!(f, "GPU memory allocation failed: {}", code),
            GpuError::MemcpyFailed(code) => write!(f, "GPU memory copy failed: {}", code),
            GpuError::RocPrimFailed(code) => write!(f, "rocPRIM operation failed: {}", code),
            GpuError::InvalidParameter(msg) => write!(f, "Invalid parameter: {}", msg),
            GpuError::NotInitialized => write!(f, "GPU device not initialized"),
            GpuError::DeviceUnavailable(msg) => write!(f, "GPU device unavailable: {}", msg),
            GpuError::TempStorageQueryFailed(code) => write!(f, "Temporary storage size query failed: {}", code),
            GpuError::KernelLaunchFailed(code) => write!(f, "Kernel launch failed: {}", code),
        }
    }
}

impl std::error::Error for GpuError {}

impl GpuError {
    /// Create a GpuError from a HIP error code
    pub fn from_hip_error_code(err_code: i32) -> Self {
        match err_code {
            crate::acceleration::amd_rocm::HIP_ERROR_OUT_OF_MEMORY => GpuError::AllocationFailed(err_code),
            crate::acceleration::amd_rocm::HIP_ERROR_NOT_INITIALIZED => GpuError::NotInitialized,
            crate::acceleration::amd_rocm::HIP_ERROR_INVALID_VALUE => GpuError::InvalidParameter(format!("HIP_ERROR_INVALID_VALUE ({})", err_code)),
            crate::acceleration::amd_rocm::HIP_ERROR_LAUNCH_FAILED => GpuError::KernelLaunchFailed(err_code),
            crate::acceleration::amd_rocm::HIP_ERROR_LAUNCH_OUT_OF_RESOURCES => GpuError::KernelLaunchFailed(err_code),
            _ => GpuError::RocPrimFailed(err_code),
        }
    }
}