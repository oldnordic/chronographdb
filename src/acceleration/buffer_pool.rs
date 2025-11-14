use std::collections::HashMap;
use std::sync::Mutex;

use crate::acceleration::amd_rocm::{hipDeviceptr_t, hipMalloc, hipFree, hipError_t, HIP_SUCCESS};

/// A buffer pool to reduce allocation overhead in ROCm operations
pub struct BufferPool {
    /// Maps buffer size to a list of available buffers
    available_buffers: Mutex<HashMap<usize, Vec<hipDeviceptr_t>>>,
    /// Keep track of all allocated buffers for cleanup
    all_buffers: Mutex<Vec<hipDeviceptr_t>>,
}

impl BufferPool {
    pub fn new() -> Self {
        Self {
            available_buffers: Mutex::new(HashMap::new()),
            all_buffers: Mutex::new(Vec::new()),
        }
    }

    /// Get a buffer of at least the requested size
    pub fn get_buffer(&self, min_size: usize) -> Result<hipDeviceptr_t, hipError_t> {
        // Round up to next power of 2 to enable better reuse
        let size = min_size.next_power_of_two();
        
        let mut available = self.available_buffers.lock().unwrap();
        
        // Check if we have a buffer of this size already
        if let Some(list) = available.get_mut(&size) {
            if let Some(buffer) = list.pop() {
                return Ok(buffer);
            }
        }
        
        // No buffer available, need to allocate a new one
        let mut ptr: hipDeviceptr_t = std::ptr::null_mut();
        let result = unsafe { 
            hipMalloc(&mut ptr, size) 
        };
        
        if result != HIP_SUCCESS {
            return Err(result);
        }
        
        // Track the buffer for cleanup
        self.all_buffers.lock().unwrap().push(ptr);
        
        Ok(ptr)
    }

    /// Return a buffer to the pool
    pub fn return_buffer(&self, ptr: hipDeviceptr_t, size: usize) {
        let size = size.next_power_of_two();
        let mut available = self.available_buffers.lock().unwrap();
        
        available.entry(size)
                 .or_insert_with(Vec::new)
                 .push(ptr);
    }
}

impl Drop for BufferPool {
    fn drop(&mut self) {
        // Free all allocated buffers
        let mut all_buffers = self.all_buffers.lock().unwrap();
        
        for &ptr in all_buffers.iter() {
            if !ptr.is_null() {
                unsafe {
                    let _ = hipFree(ptr);
                }
            }
        }
        
        all_buffers.clear();
    }
}