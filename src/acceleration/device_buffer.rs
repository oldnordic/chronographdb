//! GPU Device Buffer RAII wrapper
//!
//! Provides safe GPU memory allocation and deallocation with RAII semantics.

use crate::acceleration::amd_rocm;
use crate::acceleration::gpu_error::GpuError;
use std::marker::PhantomData;
use std::ptr;

/// HIP memory copy kinds (matching values from hip_runtime_api.h)
const HIP_MEMCPY_HOST_TO_DEVICE: i32 = 1;  // hipMemcpyHostToDevice
const HIP_MEMCPY_DEVICE_TO_HOST: i32 = 2;  // hipMemcpyDeviceToHost
const HIP_MEMCPY_DEVICE_TO_DEVICE: i32 = 3; // hipMemcpyDeviceToDevice

/// A GPU device buffer that automatically manages memory allocation and deallocation
pub struct DeviceBuffer<T> {
    ptr: amd_rocm::hipDeviceptr_t,
    len: usize,
    capacity: usize,
    _phantom: PhantomData<T>,
}

impl<T> DeviceBuffer<T> {
    /// Creates a new device buffer with the specified number of elements
    pub fn new(len: usize) -> Result<Self, GpuError> {
        if len == 0 {
            return Ok(DeviceBuffer {
                ptr: ptr::null_mut(),
                len: 0,
                capacity: 0,
                _phantom: PhantomData,
            });
        }

        let mut device_ptr: amd_rocm::hipDeviceptr_t = ptr::null_mut();
        let size = len * std::mem::size_of::<T>();

        // SAFETY:
        // - device_ptr is a valid mutable pointer to a hipDeviceptr_t
        // - size is the total number of bytes to allocate
        // - hipMalloc allocates GPU memory and stores the pointer in device_ptr
        // - The allocation is valid for the lifetime of the DeviceBuffer
        unsafe {
            let result = amd_rocm::hipMalloc(&mut device_ptr, size);
            if result != amd_rocm::HIP_SUCCESS {
                return Err(GpuError::AllocationFailed(result));
            }
        }

        Ok(DeviceBuffer {
            ptr: device_ptr,
            len,
            capacity: len,
            _phantom: PhantomData,
        })
    }

    /// Creates a device buffer and copies data from a host slice
    pub fn from_host_slice(data: &[T]) -> Result<Self, GpuError>
    where
        T: Clone,
    {
        let mut buffer = Self::new(data.len())?;
        buffer.copy_from_host(data)?;
        Ok(buffer)
    }

    /// Returns the length of the buffer
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns true if the buffer is empty
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the capacity of the buffer
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Returns a pointer to the device memory
    pub fn as_ptr(&self) -> amd_rocm::hipDeviceptr_t {
        self.ptr
    }

    /// Returns a mutable pointer to the device memory
    pub fn as_mut_ptr(&mut self) -> amd_rocm::hipDeviceptr_t {
        self.ptr
    }

    /// Copies data from host slice to device buffer
    pub fn copy_from_host(&mut self, data: &[T]) -> Result<(), GpuError>
    where
        T: Clone,
    {
        if data.len() != self.len {
            return Err(GpuError::InvalidParameter(
                "Data length must match buffer length".to_string(),
            ));
        }

        if self.len == 0 {
            return Ok(());
        }

        // SAFETY:
        // - self.ptr is a valid device pointer allocated by hipMalloc
        // - data.as_ptr() is a valid host pointer to the source data
        // - size is the correct size of the data in bytes
        // - HIP_MEMCPY_HOST_TO_DEVICE specifies the correct copy direction
        // - Both pointers remain valid during the copy operation
        unsafe {
            let result = amd_rocm::hipMemcpy(
                self.ptr,
                data.as_ptr() as *const std::ffi::c_void,
                std::mem::size_of_val(data),
                HIP_MEMCPY_HOST_TO_DEVICE,
            );
            if result != amd_rocm::HIP_SUCCESS {
                return Err(GpuError::MemcpyFailed(result));
            }
        }

        Ok(())
    }

    /// Copies data from device buffer to host slice
    pub fn copy_to_host(&self, data: &mut [T]) -> Result<(), GpuError>
    where
        T: Clone,
    {
        if data.len() != self.len {
            return Err(GpuError::InvalidParameter(
                "Data length must match buffer length".to_string(),
            ));
        }

        if self.len == 0 {
            return Ok(());
        }

        // SAFETY:
        // - data.as_mut_ptr() is a valid mutable host pointer for writing
        // - self.ptr is a valid device pointer allocated by hipMalloc
        // - size is the correct size of the data in bytes
        // - HIP_MEMCPY_DEVICE_TO_HOST specifies the correct copy direction
        // - Both pointers remain valid during the copy operation
        unsafe {
            let result = amd_rocm::hipMemcpy(
                data.as_mut_ptr() as *mut std::ffi::c_void,
                self.ptr,
                std::mem::size_of_val(data),
                HIP_MEMCPY_DEVICE_TO_HOST,
            );
            if result != amd_rocm::HIP_SUCCESS {
                return Err(GpuError::MemcpyFailed(result));
            }
        }

        Ok(())
    }

    /// Creates a new DeviceBuffer by copying from another DeviceBuffer
    pub fn copy_from_device(src: &DeviceBuffer<T>) -> Result<Self, GpuError>
    where
        T: Clone,
    {
        let dst = Self::new(src.len())?;

        if src.is_empty() {
            return Ok(dst);
        }

        // SAFETY:
        // - dst.ptr is a valid device pointer allocated by hipMalloc
        // - src.ptr is a valid device pointer allocated by hipMalloc
        // - size is the correct number of bytes to copy
        // - HIP_MEMCPY_DEVICE_TO_DEVICE specifies the correct copy direction
        // - Both device pointers remain valid during the copy operation
        unsafe {
            let result = amd_rocm::hipMemcpy(
                dst.ptr,
                src.ptr,
                src.len() * std::mem::size_of::<T>(),
                HIP_MEMCPY_DEVICE_TO_DEVICE,
            );
            if result != amd_rocm::HIP_SUCCESS {
                return Err(GpuError::MemcpyFailed(result));
            }
        }

        Ok(dst)
    }
}

impl<T> Drop for DeviceBuffer<T> {
    fn drop(&mut self) {
        if !self.ptr.is_null() && self.capacity > 0 {
            // SAFETY:
            // - self.ptr is a valid device pointer previously allocated by hipMalloc
            // - The pointer is not null and has capacity > 0
            // - hipFree releases the GPU memory without taking ownership
            // - This is called from Drop, so no double-free can occur
            unsafe {
                let result = amd_rocm::hipFree(self.ptr);
                if result != amd_rocm::HIP_SUCCESS {
                    eprintln!("hipFree failed with code {}", result);
                }
            }
        }
    }
}