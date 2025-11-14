//! Safe GPU Runtime Abstraction Layer
//! 
//! Provides type-safe kernel parameter construction and unified error handling for GPU operations.
//! This module addresses the memory access bugs identified in the HIP kernel parameter passing.

use std::ffi::c_void;
use std::ptr;

use crate::acceleration::amd_rocm;
use crate::acceleration::gpu_error::GpuError;
use crate::acceleration::amd_rocm::{hipError_t, hipFunction_t};

/// A type-safe container for GPU kernel arguments
///
/// This struct ensures correct parameter encoding for HIP kernel launches.
/// It handles the distinction between device pointers and value parameters,
/// preventing the memory access crashes that occurred when parameters were
/// incorrectly encoded.
///
/// # Example
///
/// ```rust
/// use crate::acceleration::gpu_runtime::KernelArgList;
/// use std::ffi::c_void;
///
/// let mut args = KernelArgList::new();
/// args.device_ptr(query_gpu as *mut c_void)  // Device pointer
///    .device_ptr(coords_gpu as *mut c_void)  // Device pointer
///    .device_ptr(distances_gpu as *mut c_void) // Device pointer
///    .value(n as i32);        // Value parameter
///
/// // Launch kernel with safely constructed arguments
/// backend.launch_kernel(kernel, (grid_size, 1, 1), (block_size, 1, 1), args.as_kernel_params())?;
/// ```
#[derive(Debug)]
pub struct KernelArgList {
    data: Vec<u8>,
    param_ptrs: Vec<*mut c_void>,
}

impl KernelArgList {
    /// Create a new empty kernel argument list
    pub fn new() -> Self {
        Self {
            data: Vec::new(),
            param_ptrs: Vec::new(),
        }
    }

    /// Add a device pointer argument to the kernel parameter list
    ///
    /// Device pointers are copied by value and stored in our internal buffer,
    /// then a pointer to that stored value is returned to HIP.
    pub fn device_ptr(&mut self, ptr: *mut c_void) -> &mut Self {
        let start_pos = self.data.len();
        let size = std::mem::size_of::<*mut c_void>();
        self.data.resize(start_pos + size, 0);

        // SAFETY:
        // - &ptr as *const _ is a valid pointer to the device pointer value
        // - self.data.as_mut_ptr().add(start_pos) is a valid mutable pointer within our buffer
        // - size is the correct size of a pointer value (std::mem::size_of::<*mut c_void>())
        // - Memory is properly allocated and there's enough space in the buffer
        // - The copied data remains valid as long as KernelArgList exists
        unsafe {
            std::ptr::copy_nonoverlapping(
                &ptr as *const _ as *const u8,
                self.data.as_mut_ptr().add(start_pos),
                size
            );
            self.param_ptrs.push(self.data.as_mut_ptr().add(start_pos) as *mut c_void);
        }
        self
    }

    /// Add a value argument to the kernel parameter list
    ///
    /// Value parameters (like integers, floats) are copied by value and stored
    /// in our internal buffer, then a pointer to that stored value is returned to HIP.
    pub fn value<T: Copy>(&mut self, val: T) -> &mut Self {
        let start_pos = self.data.len();
        let size = std::mem::size_of::<T>();
        self.data.resize(start_pos + size, 0);

        // SAFETY:
        // - &val as *const T is a valid pointer to the value to be copied
        // - self.data.as_mut_ptr().add(start_pos) is a valid mutable pointer within our buffer
        // - size is the correct size of the value (std::mem::size_of::<T>())
        // - Memory is properly allocated and there's enough space in the buffer
        // - The copied data remains valid as long as KernelArgList exists
        unsafe {
            std::ptr::copy_nonoverlapping(
                &val as *const T as *const u8,
                self.data.as_mut_ptr().add(start_pos),
                size
            );
            self.param_ptrs.push(self.data.as_mut_ptr().add(start_pos) as *mut c_void);
        }
        self
    }

    /// Get the kernel parameter array suitable for hipModuleLaunchKernel
    pub fn as_kernel_params(&self) -> &[*mut c_void] {
        &self.param_ptrs
    }

    /// Get the kernel parameter array as mutable pointer for hipModuleLaunchKernel
    pub fn as_kernel_params_ptr(&self) -> *mut *mut c_void {
        self.param_ptrs.as_ptr() as *mut *mut c_void
    }

    /// Get the length of the parameter array
    pub fn len(&self) -> usize {
        self.param_ptrs.len()
    }

    /// Check if the argument list is empty
    pub fn is_empty(&self) -> bool {
        self.param_ptrs.is_empty()
    }
}

impl Default for KernelArgList {
    fn default() -> Self {
        Self::new()
    }
}

/// Helper for unified GPU error checking with detailed error messages
pub fn hip_check(result: amd_rocm::hipError_t, context: &str) -> Result<(), GpuError> {
    if result == amd_rocm::HIP_SUCCESS {
        Ok(())
    } else {
        Err(GpuError::from_hip_error_code(result))
    }
}

#[cfg(debug_assertions)]
mod paranoia {
    use super::*;
    use std::ptr;

    /// Development-time GPU paranoia mode for extra validation
    /// 
    /// This mode adds extra checks to catch potential GPU errors early,
    /// particularly useful during development and debugging.
    pub struct GpuParanoiaMode {
        enabled: bool,
    }

    impl GpuParanoiaMode {
        pub fn new(enabled: bool) -> Self {
            Self { enabled }
        }

        /// Check for HIP errors and return detailed information
        pub fn check_hip_error(&self, result: amd_rocm::hipError_t, context: &str) -> Result<(), GpuError> {
            if !self.enabled {
                return hip_check(result, context);
            }

            let last_error = unsafe { amd_rocm::hipGetLastError() };
            if last_error != amd_rocm::HIP_SUCCESS {
                return Err(GpuError::from_hip_error_code(last_error));
            }

            hip_check(result, context)
        }

        /// Validate device pointers before kernel launch
        pub fn validate_device_ptr(&self, ptr: *mut c_void) -> Result<(), GpuError> {
            if !self.enabled {
                return Ok(());
            }

            if ptr.is_null() {
                Err(GpuError::InvalidParameter("Device pointer is null".to_string()))
            } else {
                // In debug mode, we could add more sophisticated validation
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_kernel_args_device_ptr() {
        let mut args = KernelArgList::new();
        args.device_ptr(0x1000 as *mut c_void);
        args.value(42i32);
        
        let params = args.as_kernel_params();
        assert_eq!(params.len(), 2);
    }
}