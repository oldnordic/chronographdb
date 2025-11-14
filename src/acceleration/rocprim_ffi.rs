//! Raw FFI declarations for rocPRIM wrapper functions
//!
//! This module provides raw FFI bindings to the C++ rocPRIM wrapper functions.
//! These functions are unsafe to call and should only be used by safe wrapper code.

use std::ffi::c_void;

/// HIP error codes as defined in the HIP runtime
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum HipError {
    Success = 0,
    InvalidValue = 1,
    OutOfMemory = 2,
    NotInitialized = 3,
    Deinitialized = 4,
    NoDevice = 100,
    InvalidDevice = 101,
    InvalidDevicePointer = 17,
    InvalidMemcpyDirection = 21,
    LaunchFailed = 719,
    LaunchOutOfResources = 701,
    LaunchTimeout = 702,
    LaunchUnboundDevice = 703,
    NotReady = 600,
}

impl From<i32> for HipError {
    fn from(value: i32) -> Self {
        match value {
            0 => HipError::Success,
            1 => HipError::InvalidValue,
            2 => HipError::OutOfMemory,
            3 => HipError::NotInitialized,
            4 => HipError::Deinitialized,
            100 => HipError::NoDevice,
            101 => HipError::InvalidDevice,
            17 => HipError::InvalidDevicePointer,
            21 => HipError::InvalidMemcpyDirection,
            719 => HipError::LaunchFailed,
            701 => HipError::LaunchOutOfResources,
            702 => HipError::LaunchTimeout,
            703 => HipError::LaunchUnboundDevice,
            600 => HipError::NotReady,
            _ => HipError::InvalidValue, // Default to InvalidValue for unknown codes
        }
    }
}

impl From<HipError> for crate::acceleration::gpu_error::GpuError {
    fn from(err: HipError) -> Self {
        crate::acceleration::gpu_error::GpuError::from_hip_error_code(err as i32)
    }
}

// Link to the rocprim_wrapper static library (only when ROCm is enabled)
#[cfg_attr(feature = "rocm-acceleration", link(name = "rocprim_wrapper", kind = "static"))]
#[cfg_attr(feature = "rocm-acceleration", link(name = "amdhip64", kind = "dylib"))]
extern "C" {
    /// Sort f32 keys with u64 values in ascending order
    pub fn rocprim_radix_sort_f32_u64(
        temp_storage: *mut c_void,
        storage_size: *mut usize,
        keys_in: *const f32,
        keys_out: *mut f32,
        values_in: *const u64,
        values_out: *mut u64,
        size: usize,
    ) -> HipError;

    /// Sort f32 keys with u64 values in descending order
    pub fn rocprim_radix_sort_f32_u64_desc(
        temp_storage: *mut c_void,
        storage_size: *mut usize,
        keys_in: *const f32,
        keys_out: *mut f32,
        values_in: *const u64,
        values_out: *mut u64,
        size: usize,
    ) -> HipError;

    /// Sort u32 keys with u64 values in ascending order
    pub fn rocprim_radix_sort_u32_u64(
        temp_storage: *mut c_void,
        storage_size: *mut usize,
        keys_in: *const u32,
        keys_out: *mut u32,
        values_in: *const u64,
        values_out: *mut u64,
        size: usize,
    ) -> HipError;

    /// Sort u32 keys with u64 values in descending order
    pub fn rocprim_radix_sort_u32_u64_desc(
        temp_storage: *mut c_void,
        storage_size: *mut usize,
        keys_in: *const u32,
        keys_out: *mut u32,
        values_in: *const u64,
        values_out: *mut u64,
        size: usize,
    ) -> HipError;
}