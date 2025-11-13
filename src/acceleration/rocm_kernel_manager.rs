/// ROCm Kernel Manager
///
/// This module manages HIP kernels using standard ROCm libraries instead of custom kernels.
///
/// # Standard Libraries Used
///
/// - **rocPRIM**: Parallel primitives (scan, reduce, sort)
/// - **hipCUB**: CUB-compatible primitives wrapper
/// - **rocBLAS**: Basic Linear Algebra Subprograms
/// - **rocThrust**: C++ parallel algorithms library
///
/// # Benefits of Using Standard Libraries
///
/// 1. **No Custom Kernel Compilation**: Pre-compiled, optimized kernels
/// 2. **Hardware-Specific Optimizations**: Tuned for RDNA2/RDNA3/MI-series
/// 3. **Maintenance-Free**: AMD maintains and updates kernels
/// 4. **Safety**: Well-tested, production-grade code
/// 5. **Performance**: Better than custom kernels in most cases
use anyhow::Result;
use std::path::PathBuf;
use tracing::{info, warn};

/// Kernel operation types supported by standard ROCm libraries
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StandardKernelOp {
    /// Distance calculation (can use rocBLAS for batched operations)
    DistanceFilter,

    /// Temporal overlap (simple parallel operation via rocPRIM)
    TemporalOverlap,

    /// Bitwise operations (rocPRIM block-level primitives)
    BitwiseAnd,

    /// Reduction operations (rocPRIM device-level reduce)
    Reduce,

    /// Sorting operations (rocPRIM device-level sort)
    Sort,

    /// Scan operations (rocPRIM device-level scan)
    Scan,
}

/// Kernel manager for standard ROCm library operations
pub struct RocmKernelManager {
    /// Path to ROCm installation (typically /opt/rocm)
    rocm_path: PathBuf,

    /// Whether rocPRIM is available
    has_rocprim: bool,

    /// Whether rocBLAS is available
    has_rocblas: bool,

    /// Whether hipCUB is available
    has_hipcub: bool,
}

impl RocmKernelManager {
    /// Create a new kernel manager
    pub fn new() -> Result<Self> {
        let rocm_path = Self::detect_rocm_path()?;

        let has_rocprim = Self::check_library_available(&rocm_path, "rocprim");
        let has_rocblas = Self::check_library_available(&rocm_path, "rocblas");
        let has_hipcub = Self::check_library_available(&rocm_path, "hipcub");

        info!(
            rocm_path = ?rocm_path,
            has_rocprim = has_rocprim,
            has_rocblas = has_rocblas,
            has_hipcub = has_hipcub,
            "ROCm kernel manager initialized with standard libraries"
        );

        Ok(Self {
            rocm_path,
            has_rocprim,
            has_rocblas,
            has_hipcub,
        })
    }

    /// Detect ROCm installation path
    fn detect_rocm_path() -> Result<PathBuf> {
        // Check common ROCm installation paths
        let paths = vec![
            PathBuf::from("/opt/rocm"),
            PathBuf::from("/opt/rocm-6.4.2"),
            PathBuf::from("/opt/rocm-6.4.1"),
            PathBuf::from("/opt/rocm-6.4.0"),
            PathBuf::from("/usr/local/rocm"),
        ];

        // Also check ROCM_PATH environment variable
        if let Ok(env_path) = std::env::var("ROCM_PATH") {
            let path = PathBuf::from(env_path);
            if path.exists() {
                return Ok(path);
            }
        }

        for path in paths {
            if path.exists() {
                return Ok(path);
            }
        }

        anyhow::bail!("ROCm installation not found")
    }

    /// Check if a library is available
    fn check_library_available(rocm_path: &PathBuf, lib_name: &str) -> bool {
        // Check for header files (all these are header-only libraries)
        let include_path = rocm_path.join("include").join(lib_name);
        include_path.exists()
    }

    /// Check if operation can be performed with standard libraries
    pub fn can_execute(&self, op: StandardKernelOp) -> bool {
        match op {
            StandardKernelOp::DistanceFilter => {
                // Can use rocBLAS for vector operations or simple parallel kernel
                self.has_rocblas || self.has_rocprim
            }
            StandardKernelOp::TemporalOverlap => {
                // Simple parallel operation, just need rocPRIM
                self.has_rocprim
            }
            StandardKernelOp::BitwiseAnd => {
                // Block-level operation via rocPRIM
                self.has_rocprim || self.has_hipcub
            }
            StandardKernelOp::Reduce | StandardKernelOp::Sort | StandardKernelOp::Scan => {
                // Device-level primitives from rocPRIM
                self.has_rocprim || self.has_hipcub
            }
        }
    }

    /// Get recommendation for implementing an operation
    pub fn get_implementation_recommendation(&self, op: StandardKernelOp) -> String {
        match op {
            StandardKernelOp::DistanceFilter => {
                if self.has_rocblas {
                    "Use rocBLAS batched GEMV for efficient distance calculations".to_string()
                } else if self.has_rocprim {
                    "Use rocPRIM transform for element-wise distance calculation".to_string()
                } else {
                    "Fallback to CPU implementation".to_string()
                }
            }
            StandardKernelOp::TemporalOverlap => {
                if self.has_rocprim {
                    "Use rocPRIM transform for parallel temporal overlap check".to_string()
                } else {
                    "Fallback to CPU implementation".to_string()
                }
            }
            StandardKernelOp::BitwiseAnd => {
                if self.has_hipcub {
                    "Use hipCUB block-level operations for bitwise AND".to_string()
                } else if self.has_rocprim {
                    "Use rocPRIM block operations for bitwise AND".to_string()
                } else {
                    "Fallback to CPU implementation".to_string()
                }
            }
            StandardKernelOp::Reduce => {
                if self.has_rocprim {
                    "Use rocPRIM device_reduce for efficient reduction".to_string()
                } else {
                    "Fallback to CPU implementation".to_string()
                }
            }
            StandardKernelOp::Sort => {
                if self.has_rocprim {
                    "Use rocPRIM device_radix_sort for sorting".to_string()
                } else {
                    "Fallback to CPU implementation".to_string()
                }
            }
            StandardKernelOp::Scan => {
                if self.has_rocprim {
                    "Use rocPRIM device_scan for prefix sum operations".to_string()
                } else {
                    "Fallback to CPU implementation".to_string()
                }
            }
        }
    }

    /// Get library status summary
    pub fn library_status(&self) -> LibraryStatus {
        LibraryStatus {
            rocm_path: self.rocm_path.clone(),
            rocprim_available: self.has_rocprim,
            rocblas_available: self.has_rocblas,
            hipcub_available: self.has_hipcub,
        }
    }
}

impl Default for RocmKernelManager {
    fn default() -> Self {
        Self::new().unwrap_or_else(|e| {
            warn!(error = ?e, "Failed to initialize kernel manager, using fallback");
            Self {
                rocm_path: PathBuf::from("/opt/rocm"),
                has_rocprim: false,
                has_rocblas: false,
                has_hipcub: false,
            }
        })
    }
}

#[derive(Debug, Clone)]
pub struct LibraryStatus {
    pub rocm_path: PathBuf,
    pub rocprim_available: bool,
    pub rocblas_available: bool,
    pub hipcub_available: bool,
}

impl LibraryStatus {
    /// Check if any standard libraries are available
    pub fn has_any_libraries(&self) -> bool {
        self.rocprim_available || self.rocblas_available || self.hipcub_available
    }

    /// Get available libraries as a comma-separated string
    pub fn available_libraries_string(&self) -> String {
        let mut libs = Vec::new();
        if self.rocprim_available {
            libs.push("rocPRIM");
        }
        if self.rocblas_available {
            libs.push("rocBLAS");
        }
        if self.hipcub_available {
            libs.push("hipCUB");
        }

        if libs.is_empty() {
            "None".to_string()
        } else {
            libs.join(", ")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_kernel_manager_creation() {
        // This test will pass even without ROCm installed
        let manager = RocmKernelManager::default();
        let status = manager.library_status();

        println!("ROCm path: {:?}", status.rocm_path);
        println!(
            "Available libraries: {}",
            status.available_libraries_string()
        );
    }

    #[test]
    fn test_operation_recommendations() {
        let manager = RocmKernelManager::default();

        for op in [
            StandardKernelOp::DistanceFilter,
            StandardKernelOp::TemporalOverlap,
            StandardKernelOp::BitwiseAnd,
            StandardKernelOp::Reduce,
            StandardKernelOp::Sort,
            StandardKernelOp::Scan,
        ] {
            let recommendation = manager.get_implementation_recommendation(op);
            println!("{:?}: {}", op, recommendation);
        }
    }
}
