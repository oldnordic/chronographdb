//! Safe Rust wrapper for rocPRIM functions
//!
//! Provides safe, high-level APIs for rocPRIM operations with proper error handling.

use crate::acceleration::device_buffer::DeviceBuffer;
use crate::acceleration::gpu_error::GpuError;
use crate::acceleration::rocprim_ffi;

/// Sorts pairs of f32 keys and u64 values using rocPRIM radix sort in ascending order.
///
/// # Arguments
///
/// * `keys` - Slice of f32 keys to sort
/// * `values` - Slice of u64 values to sort alongside keys
///
/// # Returns
///
/// * `Ok((sorted_keys, sorted_values))` - Sorted key-value pairs
/// * `Err(GpuError)` - If GPU operations fail
pub fn radix_sort_pairs_f32_u64(
    keys: &[f32],
    values: &[u64],
) -> Result<(Vec<f32>, Vec<u64>), GpuError> {
    if keys.len() != values.len() {
        return Err(GpuError::InvalidParameter(
            "Keys and values must have the same length".to_string(),
        ));
    }

    if keys.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }

    // Minimum dataset size for GPU efficiency (avoid overhead for tiny datasets)
    // Also prevents potential null pointer issues with very small allocations
    if keys.len() < 100 {
        return Err(GpuError::InvalidParameter(
            format!("Dataset too small ({} elements) - use CPU fallback for optimal performance", keys.len())
        ));
    }

    let n = keys.len();

    // Create device buffers for input and output
    let d_keys_in = DeviceBuffer::from_host_slice(keys)?;
    let mut d_keys_out = DeviceBuffer::<f32>::new(n)?;
    let d_values_in = DeviceBuffer::from_host_slice(values)?;
    let mut d_values_out = DeviceBuffer::<u64>::new(n)?;

    // Perform two-phase allocation to get required temp storage size
    let mut temp_storage_size: usize = 0;

    // SAFETY:
    // - temp_storage is null (valid for size query phase)
    // - temp_storage_size is a valid mutable pointer for output
    // - All device buffer pointers are valid and properly allocated
    // - All parameters have correct values and types
    // - rocprim_ffi functions are properly wrapped FFI calls
    unsafe {
        let result = rocprim_ffi::rocprim_radix_sort_f32_u64(
            std::ptr::null_mut(), // temp storage (null to query size)
            &mut temp_storage_size,
            d_keys_in.as_ptr() as *const f32,
            d_keys_out.as_mut_ptr() as *mut f32,
            d_values_in.as_ptr() as *const u64,
            d_values_out.as_mut_ptr() as *mut u64,
            n,
        );

        if result != rocprim_ffi::HipError::Success {
            return Err(GpuError::from_hip_error_code(result as i32));
        }
    }

    // Allocate temp storage if needed
    let d_temp_storage = if temp_storage_size > 0 {
        Some(DeviceBuffer::<u8>::new(temp_storage_size)?)
    } else {
        None
    };

    // Perform the actual sort
    unsafe {
        let temp_ptr = if let Some(ref d_temp) = d_temp_storage {
            d_temp.as_ptr()
        } else {
            std::ptr::null_mut()
        };

        let result = rocprim_ffi::rocprim_radix_sort_f32_u64(
            temp_ptr,
            &mut temp_storage_size,
            d_keys_in.as_ptr() as *const f32,
            d_keys_out.as_mut_ptr() as *mut f32,
            d_values_in.as_ptr() as *const u64,
            d_values_out.as_mut_ptr() as *mut u64,
            n,
        );

        if result != rocprim_ffi::HipError::Success {
            return Err(GpuError::from_hip_error_code(result as i32));
        }
    }

    // Copy results back to host
    let mut sorted_keys = vec![0.0f32; n];
    let mut sorted_values = vec![0u64; n];
    
    d_keys_out.copy_to_host(&mut sorted_keys)?;
    d_values_out.copy_to_host(&mut sorted_values)?;

    Ok((sorted_keys, sorted_values))
}

/// Sorts pairs of f32 keys and u64 values using rocPRIM radix sort in descending order.
pub fn radix_sort_pairs_f32_u64_desc(
    keys: &[f32],
    values: &[u64],
) -> Result<(Vec<f32>, Vec<u64>), GpuError> {
    if keys.len() != values.len() {
        return Err(GpuError::InvalidParameter(
            "Keys and values must have the same length".to_string(),
        ));
    }

    if keys.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }

    let n = keys.len();

    // Create device buffers for input and output
    let d_keys_in = DeviceBuffer::from_host_slice(keys)?;
    let mut d_keys_out = DeviceBuffer::<f32>::new(n)?;
    let d_values_in = DeviceBuffer::from_host_slice(values)?;
    let mut d_values_out = DeviceBuffer::<u64>::new(n)?;

    // Perform two-phase allocation to get required temp storage size
    let mut temp_storage_size: usize = 0;

    unsafe {
        let result = rocprim_ffi::rocprim_radix_sort_f32_u64_desc(
            std::ptr::null_mut(), // temp storage (null to query size)
            &mut temp_storage_size,
            d_keys_in.as_ptr() as *const f32,
            d_keys_out.as_mut_ptr() as *mut f32,
            d_values_in.as_ptr() as *const u64,
            d_values_out.as_mut_ptr() as *mut u64,
            n,
        );

        if result != rocprim_ffi::HipError::Success {
            return Err(GpuError::from_hip_error_code(result as i32));
        }
    }

    // Allocate temp storage if needed
    let d_temp_storage = if temp_storage_size > 0 {
        Some(DeviceBuffer::<u8>::new(temp_storage_size)?)
    } else {
        None
    };

    // Perform the actual sort
    unsafe {
        let temp_ptr = if let Some(ref d_temp) = d_temp_storage {
            d_temp.as_ptr()
        } else {
            std::ptr::null_mut()
        };

        let result = rocprim_ffi::rocprim_radix_sort_f32_u64_desc(
            temp_ptr,
            &mut temp_storage_size,
            d_keys_in.as_ptr() as *const f32,
            d_keys_out.as_mut_ptr() as *mut f32,
            d_values_in.as_ptr() as *const u64,
            d_values_out.as_mut_ptr() as *mut u64,
            n,
        );

        if result != rocprim_ffi::HipError::Success {
            return Err(GpuError::from_hip_error_code(result as i32));
        }
    }

    // Copy results back to host
    let mut sorted_keys = vec![0.0f32; n];
    let mut sorted_values = vec![0u64; n];
    
    d_keys_out.copy_to_host(&mut sorted_keys)?;
    d_values_out.copy_to_host(&mut sorted_values)?;

    Ok((sorted_keys, sorted_values))
}

/// Sorts pairs of u32 keys and u64 values using rocPRIM radix sort in ascending order.
pub fn radix_sort_pairs_u32_u64(
    keys: &[u32],
    values: &[u64],
) -> Result<(Vec<u32>, Vec<u64>), GpuError> {
    if keys.len() != values.len() {
        return Err(GpuError::InvalidParameter(
            "Keys and values must have the same length".to_string(),
        ));
    }

    if keys.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }

    let n = keys.len();

    // Create device buffers for input and output
    let d_keys_in = DeviceBuffer::from_host_slice(keys)?;
    let mut d_keys_out = DeviceBuffer::<u32>::new(n)?;
    let d_values_in = DeviceBuffer::from_host_slice(values)?;
    let mut d_values_out = DeviceBuffer::<u64>::new(n)?;

    // Perform two-phase allocation to get required temp storage size
    let mut temp_storage_size: usize = 0;
    
    unsafe {
        let result = rocprim_ffi::rocprim_radix_sort_u32_u64(
            std::ptr::null_mut(), // temp storage (null to query size)
            &mut temp_storage_size,
            d_keys_in.as_ptr() as *const u32,
            d_keys_out.as_mut_ptr() as *mut u32,
            d_values_in.as_ptr() as *const u64,
            d_values_out.as_mut_ptr() as *mut u64,
            n,
        );

        if result != rocprim_ffi::HipError::Success {
            return Err(GpuError::from_hip_error_code(result as i32));
        }
    }

    // Allocate temp storage if needed
    let d_temp_storage = if temp_storage_size > 0 {
        Some(DeviceBuffer::<u8>::new(temp_storage_size)?)
    } else {
        None
    };

    // Perform the actual sort
    unsafe {
        let temp_ptr = if let Some(ref d_temp) = d_temp_storage {
            d_temp.as_ptr()
        } else {
            std::ptr::null_mut()
        };

        let result = rocprim_ffi::rocprim_radix_sort_u32_u64(
            temp_ptr,
            &mut temp_storage_size,
            d_keys_in.as_ptr() as *const u32,
            d_keys_out.as_mut_ptr() as *mut u32,
            d_values_in.as_ptr() as *const u64,
            d_values_out.as_mut_ptr() as *mut u64,
            n,
        );

        if result != rocprim_ffi::HipError::Success {
            return Err(GpuError::from_hip_error_code(result as i32));
        }
    }

    // Copy results back to host
    let mut sorted_keys = vec![0u32; n];
    let mut sorted_values = vec![0u64; n];
    
    d_keys_out.copy_to_host(&mut sorted_keys)?;
    d_values_out.copy_to_host(&mut sorted_values)?;

    Ok((sorted_keys, sorted_values))
}

/// Sorts pairs of u32 keys and u64 values using rocPRIM radix sort in descending order.
pub fn radix_sort_pairs_u32_u64_desc(
    keys: &[u32],
    values: &[u64],
) -> Result<(Vec<u32>, Vec<u64>), GpuError> {
    if keys.len() != values.len() {
        return Err(GpuError::InvalidParameter(
            "Keys and values must have the same length".to_string(),
        ));
    }

    if keys.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }

    let n = keys.len();

    // Create device buffers for input and output
    let d_keys_in = DeviceBuffer::from_host_slice(keys)?;
    let mut d_keys_out = DeviceBuffer::<u32>::new(n)?;
    let d_values_in = DeviceBuffer::from_host_slice(values)?;
    let mut d_values_out = DeviceBuffer::<u64>::new(n)?;

    // Perform two-phase allocation to get required temp storage size
    let mut temp_storage_size: usize = 0;
    
    unsafe {
        let result = rocprim_ffi::rocprim_radix_sort_u32_u64_desc(
            std::ptr::null_mut(), // temp storage (null to query size)
            &mut temp_storage_size,
            d_keys_in.as_ptr() as *const u32,
            d_keys_out.as_mut_ptr() as *mut u32,
            d_values_in.as_ptr() as *const u64,
            d_values_out.as_mut_ptr() as *mut u64,
            n,
        );

        if result != rocprim_ffi::HipError::Success {
            return Err(GpuError::from_hip_error_code(result as i32));
        }
    }

    // Allocate temp storage if needed
    let d_temp_storage = if temp_storage_size > 0 {
        Some(DeviceBuffer::<u8>::new(temp_storage_size)?)
    } else {
        None
    };

    // Perform the actual sort
    unsafe {
        let temp_ptr = if let Some(ref d_temp) = d_temp_storage {
            d_temp.as_ptr()
        } else {
            std::ptr::null_mut()
        };

        let result = rocprim_ffi::rocprim_radix_sort_u32_u64_desc(
            temp_ptr,
            &mut temp_storage_size,
            d_keys_in.as_ptr() as *const u32,
            d_keys_out.as_mut_ptr() as *mut u32,
            d_values_in.as_ptr() as *const u64,
            d_values_out.as_mut_ptr() as *mut u64,
            n,
        );

        if result != rocprim_ffi::HipError::Success {
            return Err(GpuError::from_hip_error_code(result as i32));
        }
    }

    // Copy results back to host
    let mut sorted_keys = vec![0u32; n];
    let mut sorted_values = vec![0u64; n];
    
    d_keys_out.copy_to_host(&mut sorted_keys)?;
    d_values_out.copy_to_host(&mut sorted_values)?;

    Ok((sorted_keys, sorted_values))
}

/// A high-level sorting utility that automatically selects the appropriate sorting algorithm
/// based on the data types provided.
pub struct RocPrimSorter;

impl RocPrimSorter {
    /// Sort key-value pairs where keys are f32 and values are u64
    pub fn sort_f32_u64_ascending(keys: &[f32], values: &[u64]) -> Result<(Vec<f32>, Vec<u64>), GpuError> {
        radix_sort_pairs_f32_u64(keys, values)
    }

    /// Sort key-value pairs where keys are f32 and values are u64 in descending order
    pub fn sort_f32_u64_descending(keys: &[f32], values: &[u64]) -> Result<(Vec<f32>, Vec<u64>), GpuError> {
        radix_sort_pairs_f32_u64_desc(keys, values)
    }

    /// Sort key-value pairs where keys are u32 and values are u64
    pub fn sort_u32_u64_ascending(keys: &[u32], values: &[u64]) -> Result<(Vec<u32>, Vec<u64>), GpuError> {
        radix_sort_pairs_u32_u64(keys, values)
    }

    /// Sort key-value pairs where keys are u32 and values are u64 in descending order
    pub fn sort_u32_u64_descending(keys: &[u32], values: &[u64]) -> Result<(Vec<u32>, Vec<u64>), GpuError> {
        radix_sort_pairs_u32_u64_desc(keys, values)
    }

    /// Check if ROCm GPU is available for rocPRIM operations
    pub fn is_gpu_available() -> bool {
        // For now, we'll just return true if the AMD ROCm backend can be initialized
        // In the future, we could run a small test kernel to verify functionality
        use crate::acceleration::amd_rocm;
        unsafe {
            // Try initializing HIP to see if GPU is accessible
            let result = amd_rocm::hipInit(0);
            result == amd_rocm::HIP_SUCCESS
        }
    }
}