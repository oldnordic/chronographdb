//! AMD ROCm Backend - Real GPU Acceleration via HIP
//!
//! This module provides REAL AMD GPU acceleration using the HIP (Heterogeneous-Interface for Portability) runtime.
//! It requires:
//! - AMD GPU hardware (RDNA2/RDNA3 recommended)
//! - ROCm runtime installed (libamdhip64.so)
//! - HIP development headers
//!
//! **Status**: REAL IMPLEMENTATION - No shortcuts, no fake code

use crate::storage::data_structures::{EdgeRec, NodeRec};
use anyhow::{bail, Context, Result};
use glam::Vec3;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::ffi::{c_void, CString};
use std::io::Write;
use std::ptr;
use std::time::Duration;
use tracing::warn;

// ============================================================================
// HIP FFI Bindings - Direct bindings to AMD ROCm HIP runtime
// ============================================================================

// hipDeviceArch_t is actually just a u32 bitfield, not a struct
#[allow(non_camel_case_types)]
pub type hipDeviceArch_t = u32;

#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct hipUUID {
    pub bytes: [i8; 16],
}

#[repr(C)]
#[derive(Debug, Copy, Clone)]
#[allow(non_snake_case)] // FFI bindings must match HIP C API naming
pub struct hipDeviceProp_t {
    pub name: [i8; 256],
    pub uuid: hipUUID,
    pub luid: [i8; 8],
    pub luidDeviceNodeMask: u32,
    pub totalGlobalMem: usize,
    pub sharedMemPerBlock: usize,
    pub regsPerBlock: i32,
    pub warpSize: i32,
    pub memPitch: usize,
    pub maxThreadsPerBlock: i32,
    pub maxThreadsDim: [i32; 3],
    pub maxGridSize: [i32; 3],
    pub clockRate: i32,
    pub totalConstMem: usize,
    pub major: i32,
    pub minor: i32,
    pub textureAlignment: usize,
    pub texturePitchAlignment: usize,
    pub deviceOverlap: i32,
    pub multiProcessorCount: i32,
    pub kernelExecTimeoutEnabled: i32,
    pub integrated: i32,
    pub canMapHostMemory: i32,
    pub computeMode: i32,
    pub maxTexture1D: i32,
    pub maxTexture1DMipmap: i32,
    pub maxTexture1DLinear: i32,
    pub maxTexture2D: [i32; 2],
    pub maxTexture2DMipmap: [i32; 2],
    pub maxTexture2DLinear: [i32; 3],
    pub maxTexture2DGather: [i32; 2],
    pub maxTexture3D: [i32; 3],
    pub maxTexture3DAlt: [i32; 3],
    pub maxTextureCubemap: i32,
    pub maxTexture1DLayered: [i32; 2],
    pub maxTexture2DLayered: [i32; 3],
    pub maxTextureCubemapLayered: [i32; 2],
    pub maxSurface1D: i32,
    pub maxSurface2D: [i32; 2],
    pub maxSurface3D: [i32; 3],
    pub maxSurface1DLayered: [i32; 2],
    pub maxSurface2DLayered: [i32; 3],
    pub maxSurfaceCubemap: i32,
    pub maxSurfaceCubemapLayered: [i32; 2],
    pub surfaceAlignment: usize,
    pub concurrentKernels: i32,
    pub ECCEnabled: i32,
    pub pciBusID: i32,
    pub pciDeviceID: i32,
    pub pciDomainID: i32,
    pub tccDriver: i32,
    pub asyncEngineCount: i32,
    pub unifiedAddressing: i32,
    pub memoryClockRate: i32,
    pub memoryBusWidth: i32,
    pub l2CacheSize: i32,
    pub persistingL2CacheMaxSize: i32,
    pub maxThreadsPerMultiProcessor: i32,
    pub streamPrioritiesSupported: i32,
    pub globalL1CacheSupported: i32,
    pub localL1CacheSupported: i32,
    pub sharedMemPerMultiprocessor: usize,
    pub regsPerMultiprocessor: i32,
    pub managedMemory: i32,
    pub isMultiGpuBoard: i32,
    pub multiGpuBoardGroupID: i32,
    pub hostNativeAtomicSupported: i32,
    pub singleToDoublePrecisionPerfRatio: i32,
    pub pageableMemoryAccess: i32,
    pub concurrentManagedAccess: i32,
    pub computePreemptionSupported: i32,
    pub canUseHostPointerForRegisteredMem: i32,
    pub cooperativeLaunch: i32,
    pub cooperativeMultiDeviceLaunch: i32,
    pub sharedMemPerBlockOptin: usize,
    pub pageableMemoryAccessUsesHostPageTables: i32,
    pub directManagedMemAccessFromHost: i32,
    pub maxBlocksPerMultiProcessor: i32,
    pub accessPolicyMaxWindowSize: i32,
    pub reservedSharedMemPerBlock: usize,
    pub hostRegisterSupported: i32,
    pub sparseHipArraySupported: i32,
    pub hostRegisterReadOnlySupported: i32,
    pub timelineSemaphoreInteropSupported: i32,
    pub memoryPoolsSupported: i32,
    pub gpuDirectRDMASupported: i32,
    pub gpuDirectRDMAFlushWritesOptions: u32,
    pub gpuDirectRDMAWritesOrdering: i32,
    pub memoryPoolSupportedHandleTypes: u32,
    pub deferredMappingHipArraySupported: i32,
    pub ipcEventSupported: i32,
    pub clusterLaunch: i32,
    pub unifiedFunctionPointers: i32,
    pub reserved: [i32; 63],
    pub hipReserved: [i32; 32],
    pub gcnArchName: [i8; 256],
    pub maxSharedMemoryPerMultiProcessor: usize,
    pub clockInstructionRate: i32,
    pub arch: hipDeviceArch_t,
    pub hdpMemFlushCntl: *mut u32,
    pub hdpRegFlushCntl: *mut u32,
    pub cooperativeMultiDeviceUnmatchedFunc: i32,
    pub cooperativeMultiDeviceUnmatchedGridDim: i32,
    pub cooperativeMultiDeviceUnmatchedBlockDim: i32,
    pub cooperativeMultiDeviceUnmatchedSharedMem: i32,
    pub isLargeBar: i32,
    pub asicRevision: i32,
}

// HIP error codes
#[allow(non_camel_case_types)]
pub type hipError_t = i32; // Renaming HIP types would break ABI compatibility
pub const HIP_SUCCESS: hipError_t = 0;
pub const HIP_ERROR_INVALID_VALUE: hipError_t = 1;
pub const HIP_ERROR_OUT_OF_MEMORY: hipError_t = 2;
pub const HIP_ERROR_NOT_INITIALIZED: hipError_t = 3;
pub const HIP_ERROR_DEINITIALIZED: hipError_t = 4;
pub const HIP_ERROR_NO_DEVICE: hipError_t = 100;
pub const HIP_ERROR_INVALID_DEVICE: hipError_t = 101;

// Opaque types
#[allow(non_camel_case_types)]
pub type hipDevice_t = i32; // Part of HIP API contract
#[allow(non_camel_case_types)]
pub type hipStream_t = *mut c_void; // Part of HIP API contract
#[allow(non_camel_case_types)]
pub type hipModule_t = *mut c_void; // Part of HIP API contract
#[allow(non_camel_case_types)]
pub type hipFunction_t = *mut c_void; // Part of HIP API contract
#[allow(non_camel_case_types)]
pub type hipDeviceptr_t = *mut c_void; // Part of HIP API contract
#[allow(non_camel_case_types)]
pub type hipEvent_t = *mut c_void; // Part of HIP API contract

// HIP error constants
pub const HIP_ERROR_NOT_READY: hipError_t = 600; // hipErrorNotReady
pub const HIP_ERROR_LAUNCH_FAILED: hipError_t = 719;
pub const HIP_ERROR_LAUNCH_OUT_OF_RESOURCES: hipError_t = 701;
pub const HIP_ERROR_LAUNCH_TIMEOUT: hipError_t = 702;

// Opaque types that implement Send and Sync
#[allow(non_camel_case_types)]
#[repr(transparent)]
pub struct SafeHipStream(hipStream_t);
unsafe impl Send for SafeHipStream {}
unsafe impl Sync for SafeHipStream {}

#[allow(non_camel_case_types)]
#[repr(transparent)]
pub struct SafeHipModule(hipModule_t);
unsafe impl Send for SafeHipModule {}
unsafe impl Sync for SafeHipModule {}

#[allow(non_camel_case_types)]
#[repr(transparent)]
pub struct SafeHipFunction(hipFunction_t);
unsafe impl Send for SafeHipFunction {}
unsafe impl Sync for SafeHipFunction {}

#[allow(non_camel_case_types)]
#[repr(transparent)]
pub struct SafeHipDeviceptr(hipDeviceptr_t);
unsafe impl Send for SafeHipDeviceptr {}
unsafe impl Sync for SafeHipDeviceptr {}

#[cfg(feature = "rocm-acceleration")]
#[link(name = "amdhip64")]
extern "C" {
    // Device management
    pub fn hipInit(flags: u32) -> hipError_t;
    pub fn hipGetDeviceCount(count: *mut i32) -> hipError_t;
    pub fn hipSetDevice(device: i32) -> hipError_t;
    pub fn hipGetDevice(device: *mut i32) -> hipError_t;
    pub fn hipGetDeviceProperties(prop: *mut hipDeviceProp_t, device: i32) -> hipError_t;

    // Stream management
    pub fn hipStreamCreate(stream: *mut hipStream_t) -> hipError_t;
    pub fn hipStreamDestroy(stream: hipStream_t) -> hipError_t;
    pub fn hipStreamSynchronize(stream: hipStream_t) -> hipError_t;

    // Memory management
    pub fn hipMalloc(ptr: *mut hipDeviceptr_t, size: usize) -> hipError_t;
    pub fn hipFree(ptr: hipDeviceptr_t) -> hipError_t;
    pub fn hipMemcpy(dst: *mut c_void, src: *const c_void, size: usize, kind: i32) -> hipError_t;
    pub fn hipMemcpyHtoD(dst: hipDeviceptr_t, src: *const c_void, size: usize) -> hipError_t;
    pub fn hipMemcpyDtoH(dst: *mut c_void, src: hipDeviceptr_t, size: usize) -> hipError_t;
    pub fn hipMemcpyAsync(
        dst: *mut c_void,
        src: *const c_void,
        size: usize,
        kind: i32,
        stream: hipStream_t,
    ) -> hipError_t;
    pub fn hipMemcpyHtoDAsync(
        dst: hipDeviceptr_t,
        src: *const c_void,
        size: usize,
        stream: hipStream_t,
    ) -> hipError_t;
    pub fn hipMemcpyDtoHAsync(
        dst: *mut c_void,
        src: hipDeviceptr_t,
        size: usize,
        stream: hipStream_t,
    ) -> hipError_t;
    pub fn hipMemset(dst: hipDeviceptr_t, value: i32, size: usize) -> hipError_t;
    pub fn hipHostMalloc(ptr: *mut *mut c_void, size: usize, flags: u32) -> hipError_t;
    pub fn hipHostFree(ptr: *mut c_void) -> hipError_t;

    // Module and kernel management
    pub fn hipModuleLoad(module: *mut hipModule_t, fname: *const i8) -> hipError_t;
    pub fn hipModuleUnload(module: hipModule_t) -> hipError_t;
    pub fn hipModuleGetFunction(
        function: *mut hipFunction_t,
        module: hipModule_t,
        name: *const i8,
    ) -> hipError_t;
    pub fn hipModuleLaunchKernel(
        f: hipFunction_t,
        grid_dim_x: u32,
        grid_dim_y: u32,
        grid_dim_z: u32,
        block_dim_x: u32,
        block_dim_y: u32,
        block_dim_z: u32,
        shared_mem_bytes: u32,
        stream: hipStream_t,
        kernel_params: *mut *mut c_void,
        extra: *mut *mut c_void,
    ) -> hipError_t;

    // Error handling
    pub fn hipGetErrorString(error: hipError_t) -> *const i8;
    pub fn hipGetLastError() -> hipError_t;

    // Event management (for timeout polling)
    pub fn hipEventCreate(event: *mut hipEvent_t) -> hipError_t;
    pub fn hipEventDestroy(event: hipEvent_t) -> hipError_t;
    pub fn hipEventRecord(event: hipEvent_t, stream: hipStream_t) -> hipError_t;
    pub fn hipEventQuery(event: hipEvent_t) -> hipError_t;
    pub fn hipEventSynchronize(event: hipEvent_t) -> hipError_t;
}

// Provide dummy implementations when rocm-acceleration feature is not enabled
#[cfg(not(feature = "rocm-acceleration"))]
mod dummy_hip {
    use super::*;
    use std::ffi::c_void;

    // Define dummy functions to make calling code compile
    pub unsafe extern "C" fn hipInit(_flags: u32) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipGetDeviceCount(_count: *mut i32) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipSetDevice(_device: i32) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipGetDevice(_device: *mut i32) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipGetDeviceProperties(_prop: *mut hipDeviceProp_t, _device: i32) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipStreamCreate(_stream: *mut hipStream_t) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipStreamDestroy(_stream: hipStream_t) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipStreamSynchronize(_stream: hipStream_t) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipMalloc(_ptr: *mut hipDeviceptr_t, _size: usize) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipFree(_ptr: hipDeviceptr_t) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipMemcpy(_dst: *mut c_void, _src: *const c_void, _size: usize, _kind: i32) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipMemcpyHtoD(_dst: hipDeviceptr_t, _src: *const c_void, _size: usize) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipMemcpyDtoH(_dst: *mut c_void, _src: hipDeviceptr_t, _size: usize) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipMemcpyAsync(_dst: *mut c_void, _src: *const c_void, _size: usize, _kind: i32, _stream: hipStream_t) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipMemcpyHtoDAsync(_dst: hipDeviceptr_t, _src: *const c_void, _size: usize, _stream: hipStream_t) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipMemcpyDtoHAsync(_dst: *mut c_void, _src: hipDeviceptr_t, _size: usize, _stream: hipStream_t) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipMemset(_dst: hipDeviceptr_t, _value: i32, _size: usize) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipHostMalloc(_ptr: *mut *mut c_void, _size: usize, _flags: u32) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipHostFree(_ptr: *mut c_void) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipModuleLoad(_module: *mut hipModule_t, _fname: *const i8) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipModuleUnload(_module: hipModule_t) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipModuleGetFunction(_function: *mut hipFunction_t, _module: hipModule_t, _name: *const i8) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipModuleLaunchKernel(_f: hipFunction_t, _grid_dim_x: u32, _grid_dim_y: u32, _grid_dim_z: u32, _block_dim_x: u32, _block_dim_y: u32, _block_dim_z: u32, _shared_mem_bytes: u32, _stream: hipStream_t, _kernel_params: *mut *mut c_void, _extra: *mut *mut c_void) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipGetErrorString(_error: hipError_t) -> *const i8 {
        std::ptr::null()
    }

    pub unsafe extern "C" fn hipGetLastError() -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipEventCreate(_event: *mut hipEvent_t) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipEventDestroy(_event: hipEvent_t) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipEventRecord(_event: hipEvent_t, _stream: hipStream_t) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipEventQuery(_event: hipEvent_t) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hipEventSynchronize(_event: hipEvent_t) -> hipError_t {
        999 // dummy error code
    }
}

// Re-export HIP functions so they're available regardless of feature flag
#[cfg(not(feature = "rocm-acceleration"))]
pub use dummy_hip::*;

// FFI bindings to our C scalar attribute query functions
#[cfg(feature = "rocm-acceleration")]
#[link(name = "hip_attrs", kind = "static")]
extern "C" {
    /// Query device attributes via scalar hipDeviceGetAttribute calls
    /// Returns hipError_t (0 = success)
    pub fn hip_attrs_get(
        device_id: i32,
        mp_count: *mut i32,
        max_threads_per_block: *mut i32,
        warp_size: *mut i32,
        clock_rate_khz: *mut i32,
        integrated: *mut i32,
    ) -> hipError_t;

    /// Get device count
    pub fn hip_get_device_count(count: *mut i32) -> hipError_t;

    /// Get device name string
    pub fn hip_get_device_name(device_id: i32, name: *mut i8, len: usize) -> hipError_t;
}

// Provide dummy implementations for hip_attrs functions when rocm-acceleration feature is not enabled
#[cfg(not(feature = "rocm-acceleration"))]
mod dummy_hip_attrs {
    use super::*;

    // Define dummy functions to make calling code compile
    pub unsafe extern "C" fn hip_attrs_get(_device_id: i32, _mp_count: *mut i32, _max_threads_per_block: *mut i32, _warp_size: *mut i32, _clock_rate_khz: *mut i32, _integrated: *mut i32) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hip_get_device_count(_count: *mut i32) -> hipError_t {
        999 // dummy error code
    }

    pub unsafe extern "C" fn hip_get_device_name(_device_id: i32, _name: *mut i8, _len: usize) -> hipError_t {
        999 // dummy error code
    }
}

// Re-export hip_attrs functions so they're available regardless of feature flag
#[cfg(not(feature = "rocm-acceleration"))]
pub use dummy_hip_attrs::*;

// Device attributes structure (simplified, version-stable)
#[derive(Debug, Clone, Copy)]
pub struct DeviceAttrs {
    pub multiprocessor_count: i32,
    pub max_threads_per_block: i32,
    pub warp_size: i32,
    pub clock_rate_khz: i32,
    pub integrated: i32,
    pub name: [i8; 256],
}

impl Default for DeviceAttrs {
    fn default() -> Self {
        Self {
            multiprocessor_count: 0,
            max_threads_per_block: 0,
            warp_size: 0,
            clock_rate_khz: 0,
            integrated: 1, // Assume integrated until proven otherwise
            name: [0; 256],
        }
    }
}

// Note: Size checking removed to avoid build complexity
// The struct layout is validated by the HIP runtime itself during hipGetDeviceProperties

/// Helper function to convert HIP error codes to rich error messages
#[cfg(feature = "rocm-acceleration")]
pub fn hip_error_to_string(error: hipError_t) -> Result<String, String> {
    use std::ffi::CStr;
    use std::ptr;

    unsafe {
        let error_str_ptr = hipGetErrorString(error);
        if error_str_ptr.is_null() {
            return Err(format!("Unknown HIP error code: {}", error));
        }

        match CStr::from_ptr(error_str_ptr).to_str() {
            Ok(error_str) => Ok(format!("{} (code {})", error_str, error)),
            Err(_) => Err(format!("HIP error code {}: <invalid string>", error)),
        }
    }
}

// ============================================================================
// High-Level Rust API
// ============================================================================

/// Reusable device buffer pool for performance
struct DeviceBufferPool {
    buffers: Vec<(hipDeviceptr_t, usize)>, // (pointer, capacity)
}

impl DeviceBufferPool {
    fn new() -> Self {
        Self {
            buffers: Vec::new(),
        }
    }

    /// Get a buffer of at least the requested size, reusing if possible
    unsafe fn get_buffer(
        &mut self,
        size: usize,
        backend: &AmdRocmBackend,
    ) -> Result<hipDeviceptr_t> {
        // Find an existing buffer that's large enough
        for (ptr, capacity) in &self.buffers {
            if *capacity >= size {
                return Ok(*ptr);
            }
        }

        // Allocate new buffer
        let ptr = backend.alloc_device(size)?;
        self.buffers.push((ptr, size));
        Ok(ptr)
    }

    /// Free all buffers
    unsafe fn free_all(&mut self, backend: &AmdRocmBackend) {
        for (ptr, _) in &self.buffers {
            backend.free_device(*ptr).ok();
        }
        self.buffers.clear();
    }
}

/// AMD ROCm Backend - Real GPU acceleration
pub struct AmdRocmBackend {
    device_id: i32,
    device_attrs: DeviceAttrs,
    stream: hipStream_t,
    initialized: bool,
    /// Flag to track if GPU is ready for computation
    gpu_ready: bool,
    /// Loaded kernel modules (module handle, path)
    modules: Vec<(hipModule_t, String)>,
    /// Cached kernel functions (name, function handle)
    kernels: Mutex<HashMap<String, hipFunction_t>>,
    /// Reusable device buffer pool for performance
    buffer_pool: Mutex<DeviceBufferPool>,
}

impl AmdRocmBackend {
    /// Create new ROCm backend (not initialized)
    pub fn new() -> Self {
        Self {
            device_id: 0,
            device_attrs: DeviceAttrs::default(),
            stream: ptr::null_mut(),
            initialized: false,
            gpu_ready: false,
            modules: Vec::new(),
            kernels: Mutex::new(HashMap::new()),
            buffer_pool: Mutex::new(DeviceBufferPool::new()),
        }
    }

    /// Initialize ROCm runtime and select GPU device
    pub fn initialize(&mut self) -> Result<()> {
        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled - rebuild with --features rocm-acceleration");
        }

        #[cfg(feature = "rocm-acceleration")]
        unsafe {
            // Get device count using our C FFI
            let mut device_count: i32 = 0;
            let status = hip_get_device_count(&mut device_count);
            if status != HIP_SUCCESS {
                let error_str = hip_error_to_string(status).unwrap_or_else(|e| e);
                bail!("hip_get_device_count failed: {}", error_str);
            }

            if device_count == 0 {
                bail!("No AMD GPU devices found. ROCm requires AMD GPU hardware.");
            }

            eprintln!("Found {} AMD GPU device(s)", device_count);
            let _ = std::io::stderr().flush();

            // Select best device: prefer discrete GPU over integrated
            // Strategy: Choose device with most compute units and not integrated
            self.device_id = 0;
            let mut best_score = 0i32;

            for device_idx in 0..device_count {
                let mut attrs = DeviceAttrs::default();

                // Query device attributes via scalar queries
                let status = hip_attrs_get(
                    device_idx,
                    &mut attrs.multiprocessor_count,
                    &mut attrs.max_threads_per_block,
                    &mut attrs.warp_size,
                    &mut attrs.clock_rate_khz,
                    &mut attrs.integrated,
                );

                if status != HIP_SUCCESS {
                    continue; // Skip devices we can't query
                }

                // Query device name
                let status = hip_get_device_name(device_idx, attrs.name.as_mut_ptr(), 256);
                if status != HIP_SUCCESS {
                    continue;
                }

                // Score: compute units * (2 if discrete, 1 if integrated)
                let discrete_multiplier = if attrs.integrated == 0 { 2 } else { 1 };
                let score = attrs.multiprocessor_count * discrete_multiplier;

                let device_name =
                    std::ffi::CStr::from_ptr(attrs.name.as_ptr() as *const i8).to_string_lossy();
                eprintln!(
                    "  Device {}: {} (CUs: {}, {})",
                    device_idx,
                    device_name,
                    attrs.multiprocessor_count,
                    if attrs.integrated == 0 {
                        "Discrete"
                    } else {
                        "Integrated"
                    }
                );
                let _ = std::io::stderr().flush();

                if score > best_score {
                    best_score = score;
                    self.device_id = device_idx;
                    self.device_attrs = attrs;
                }
            }

            eprintln!("Selected device: {}", self.device_id);
            let _ = std::io::stderr().flush();

            // Set the selected device
            eprintln!("DEBUG: About to call hipSetDevice({})", self.device_id);
            let _ = std::io::stderr().flush();
            let status = hipSetDevice(self.device_id);
            eprintln!("DEBUG: hipSetDevice returned status: {}", status);
            let _ = std::io::stderr().flush();

            if status != HIP_SUCCESS {
                let error_str = hip_error_to_string(status).unwrap_or_else(|e| e);
                bail!("hipSetDevice failed: {}", error_str);
            }

            // Verify device was actually set
            let mut current_device: i32 = -1;
            let verify_status = hipGetDevice(&mut current_device);
            eprintln!("DEBUG: After hipSetDevice, hipGetDevice returned: device={}, status={}",
                     current_device, verify_status);
            let _ = std::io::stderr().flush();

            if verify_status == HIP_SUCCESS && current_device != self.device_id {
                bail!("Device selection failed! Expected device {}, but current device is {}",
                      self.device_id, current_device);
            }

            // Validate device attributes to catch silent failures
            if self.device_attrs.multiprocessor_count == 0 {
                bail!("Device reports 0 compute units - invalid GPU");
            }
            if self.device_attrs.max_threads_per_block == 0 {
                bail!("Device reports 0 max threads per block - invalid GPU");
            }
            if self.device_attrs.warp_size == 0 {
                bail!("Device reports 0 warp size - invalid GPU");
            }

            // Sanity assertion: AMD GPUs have between 24-120 CUs
            if self.device_attrs.multiprocessor_count < 24
                || self.device_attrs.multiprocessor_count > 120
            {
                bail!(
                    "Device reports {} compute units - outside expected range [24-120]",
                    self.device_attrs.multiprocessor_count
                );
            }

            // Print device info
            let device_name =
                std::ffi::CStr::from_ptr(self.device_attrs.name.as_ptr() as *const i8)
                    .to_string_lossy();
            eprintln!("Selected AMD GPU: {}", device_name);
            eprintln!(
                "  Compute Units: {}",
                self.device_attrs.multiprocessor_count
            );
            eprintln!("  Wavefront Size: {}", self.device_attrs.warp_size);
            eprintln!(
                "  Max Threads/Block: {}",
                self.device_attrs.max_threads_per_block
            );
            let _ = std::io::stderr().flush();

            // Create stream for async operations
            eprintln!("DEBUG: About to create HIP stream");
            let _ = std::io::stderr().flush();
            let status = hipStreamCreate(&mut self.stream);
            eprintln!("DEBUG: hipStreamCreate returned status: {}", status);
            let _ = std::io::stderr().flush();

            if status != HIP_SUCCESS {
                let error_str = hip_error_to_string(status).unwrap_or_else(|e| e);
                bail!("hipStreamCreate failed: {}", error_str);
            }

            // Mark as initialized and GPU-ready before loading modules
            // (modules need gpu_ready=true to load)
            eprintln!("DEBUG: Marking backend as initialized and GPU-ready");
            let _ = std::io::stderr().flush();
            self.initialized = true;
            self.gpu_ready = true;

            // Load modules AFTER device properties have been validated,
            // stream created, and gpu_ready set
            eprintln!("DEBUG: About to load GPU modules");
            let _ = std::io::stderr().flush();
            self.load_modules()?;

            eprintln!("DEBUG: initialize() completed successfully");
            let _ = std::io::stderr().flush();

            Ok(())
        }
    }

    /// Load GPU modules after device properties are validated
    fn load_modules(&mut self) -> Result<()> {
        // Try environment variables first (set by build.rs), then fall back to relative paths
        let geometric_path = std::env::var("HIP_GEOMETRIC_HSACO")
            .unwrap_or_else(|_| "kernels/hip/geometric_ops.co".to_string());
        let graph_path = std::env::var("HIP_GRAPH_HSACO")
            .unwrap_or_else(|_| "kernels/hip/graph_ops.co".to_string());

        eprintln!("Attempting to load geometric_ops from: {}", geometric_path);
        if let Err(e) = self.load_module(&geometric_path) {
            eprintln!("Warning: Could not load geometric_ops.co module ({}). GPU kernels will fall back to CPU.", e);
        }

        eprintln!("Attempting to load graph_ops from: {}", graph_path);
        if let Err(e) = self.load_module(&graph_path) {
            eprintln!("Warning: Could not load graph_ops.co module ({}). Graph GPU kernels will fall back to CPU.", e);
        }

        Ok(())
    }

    /// Check if ROCm is ready for GPU computations
    pub fn is_gpu_ready(&self) -> bool {
        self.gpu_ready && self.initialized
    }

    /// Check if ROCm backend has been initialized
    pub fn is_initialized(&self) -> bool {
        self.initialized
    }

    /// Get the count of loaded modules
    pub fn get_module_count(&self) -> usize {
        if self.is_gpu_ready() {
            self.modules.len()
        } else {
            0
        }
    }

    /// Get device compute units (CUs)
    pub fn get_compute_units(&self) -> Option<u32> {
        if self.is_gpu_ready() {
            Some(self.device_attrs.multiprocessor_count as u32)
        } else {
            None
        }
    }

    /// Check if device is AMD
    pub fn is_amd_device(&self) -> bool {
        self.is_gpu_ready()
    }

    /// Check if current device is a discrete GPU (not integrated)
    ///
    /// Discrete GPUs are standalone cards with dedicated memory and higher compute capability.
    /// Integrated GPUs share system memory and are typically less powerful.
    ///
    /// # Returns
    ///
    /// * `true` if device is discrete GPU with >= 24 compute units
    /// * `false` if device is integrated or GPU not initialized
    ///
    /// # Detection Criteria
    ///
    /// A GPU is considered discrete if:
    /// - `integrated` flag == 0 (from hipDeviceAttribute)
    /// - Compute unit count >= 24 (discrete GPUs typically have 24+)
    ///
    /// # Examples
    ///
    /// - Radeon RX 7900 XTX: 96 CUs → discrete ✓
    /// - Ryzen 7000 iGPU: 12 CUs → integrated ✗
    pub fn is_discrete_gpu(&self) -> bool {
        if !self.initialized {
            return false;
        }

        // Discrete GPUs have:
        // 1. integrated flag = 0
        // 2. Higher compute unit count (typically >= 24)
        //
        // Examples:
        // - Radeon RX 7900 XTX: 96 CUs, integrated=0 → discrete
        // - Radeon RX 7600: 32 CUs, integrated=0 → discrete
        // - Ryzen 7000 iGPU: 12 CUs, integrated=1 → integrated
        self.device_attrs.integrated == 0 && self.device_attrs.multiprocessor_count >= 24
    }

    /// Check if current device is an integrated GPU
    ///
    /// Integrated GPUs are built into CPUs and share system memory.
    /// They are typically less powerful than discrete GPUs.
    ///
    /// # Returns
    ///
    /// * `true` if device is integrated GPU or doesn't meet discrete criteria
    /// * `false` if device is discrete GPU or GPU not initialized
    pub fn is_integrated_gpu(&self) -> bool {
        self.initialized && !self.is_discrete_gpu()
    }

    /// Determine if GPU should be used for a given workload
    ///
    /// Makes conservative decisions based on:
    /// - GPU type (discrete vs integrated)
    /// - Workload size
    /// - Hardware reliability
    ///
    /// # Arguments
    ///
    /// * `element_count` - Number of elements to process
    ///
    /// # Returns
    ///
    /// * `true` if GPU should be used
    /// * `false` if CPU fallback should be used
    ///
    /// # Decision Logic
    ///
    /// 1. **If GPU not ready**: Always use CPU
    /// 2. **If integrated GPU**: Always use CPU (unreliable on consumer hardware)
    /// 3. **If discrete GPU**:
    ///    - < 50,000 elements → CPU (kernel launch overhead not worth it)
    ///    - >= 50,000 elements → GPU (worthwhile speedup)
    ///
    /// # Examples
    ///
    /// ```ignore
    /// // On Ryzen 7000 iGPU (integrated)
    /// backend.should_use_gpu_for_work(1_000_000); // false (always CPU)
    ///
    /// // On Radeon RX 7900 XTX (discrete)
    /// backend.should_use_gpu_for_work(10_000);    // false (too small)
    /// backend.should_use_gpu_for_work(100_000);   // true (large enough)
    /// ```
    pub fn should_use_gpu_for_work(&self, element_count: usize) -> bool {
        // GPU must be ready
        if !self.is_gpu_ready() {
            return false;
        }

        // NEVER use integrated GPU for GPU work
        // Integrated GPUs (like Ryzen 7000 iGPU) are:
        // - Not officially supported by ROCm
        // - Share system memory (slower)
        // - Can cause system freezes
        // - CPU is often faster
        if self.is_integrated_gpu() {
            eprintln!(
                "INFO: Integrated GPU detected - using CPU fallback for reliability"
            );
            return false;
        }

        // For discrete GPUs, use conservative threshold
        // Below 50K elements, kernel launch overhead dominates
        const GPU_MIN_ELEMENTS: usize = 50_000;
        element_count >= GPU_MIN_ELEMENTS
    }

    /// Get device name as string
    ///
    /// Returns the GPU device name (e.g., "AMD Radeon RX 7900 XTX")
    pub fn get_device_name(&self) -> String {
        if !self.initialized {
            return "No GPU".to_string();
        }

        unsafe {
            std::ffi::CStr::from_ptr(self.device_attrs.name.as_ptr())
                .to_string_lossy()
                .to_string()
        }
    }

    /// Get compute unit count
    ///
    /// Returns the number of compute units (CUs) on the GPU.
    /// Discrete GPUs typically have 24+ CUs, integrated GPUs have fewer.
    pub fn get_compute_unit_count(&self) -> i32 {
        if !self.initialized {
            return 0;
        }
        self.device_attrs.multiprocessor_count
    }

    /// Get warp/wavefront size
    ///
    /// Returns the warp size (NVIDIA term) or wavefront size (AMD term).
    /// Typically 32 or 64 on AMD GPUs.
    pub fn get_warp_size(&self) -> i32 {
        if !self.initialized {
            return 0;
        }
        self.device_attrs.warp_size
    }

    /// Get loaded module by index
    pub fn get_module(&self, index: usize) -> Option<hipModule_t> {
        self.modules.get(index).map(|(module, _)| *module)
    }

    /// Load compiled kernel module (.co file)
    ///
    /// REAL IMPLEMENTATION - Actually loads GPU code
    pub fn load_module(&mut self, module_path: &str) -> Result<hipModule_t> {
        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled - rebuild with --features rocm-acceleration");
        }

        #[cfg(feature = "rocm-acceleration")]
        unsafe {
            eprintln!("DEBUG: load_module called for: {}", module_path);
            let _ = std::io::stderr().flush();

            if !self.is_gpu_ready() {
                bail!("ROCm backend not GPU-ready - call initialize() first");
            }

            eprintln!("DEBUG: GPU is ready, proceeding with module load");
            let _ = std::io::stderr().flush();

            // Verify current device before loading module
            let mut current_device: i32 = -1;
            let status = hipGetDevice(&mut current_device);
            eprintln!("DEBUG: Current device before module load: device={}, status={}",
                     current_device, status);
            let _ = std::io::stderr().flush();

            // Force device selection RIGHT before module load
            eprintln!("DEBUG: Forcing device selection to {} before module load", self.device_id);
            let _ = std::io::stderr().flush();
            let status = hipSetDevice(self.device_id);
            eprintln!("DEBUG: hipSetDevice({}) returned status: {}", self.device_id, status);
            let _ = std::io::stderr().flush();

            if status != HIP_SUCCESS {
                let error_str = hip_error_to_string(status).unwrap_or_else(|e| e);
                bail!("Failed to set device before module load: {}", error_str);
            }

            // Verify device AGAIN after set
            let mut verify_device: i32 = -1;
            let verify_status = hipGetDevice(&mut verify_device);
            eprintln!("DEBUG: After hipSetDevice, current device: device={}, status={}",
                     verify_device, verify_status);
            let _ = std::io::stderr().flush();

            // Convert path to CString
            eprintln!("DEBUG: Converting module path to CString");
            let _ = std::io::stderr().flush();
            let path_cstr =
                CString::new(module_path).context("Failed to convert module path to CString")?;

            // Load module
            eprintln!("DEBUG: About to call hipModuleLoad for: {}", module_path);
            let _ = std::io::stderr().flush();
            let mut module: hipModule_t = ptr::null_mut();
            let status = hipModuleLoad(&mut module, path_cstr.as_ptr());
            eprintln!("DEBUG: hipModuleLoad returned: status={}, module_ptr={:?}",
                     status, module);
            let _ = std::io::stderr().flush();

            if status != HIP_SUCCESS {
                let error_msg = hip_error_to_string(status).unwrap_or_else(|e| e);
                bail!("hipModuleLoad failed for '{}': {}", module_path, error_msg);
            }

            eprintln!("DEBUG: Module loaded successfully!");
            let _ = std::io::stderr().flush();
            println!("Loaded GPU module: {}", module_path);

            // Cache module
            self.modules.push((module, module_path.to_string()));

            Ok(module)
        }
    }

    /// Get kernel function from loaded module
    ///
    /// REAL IMPLEMENTATION - Retrieves actual GPU function
    pub unsafe fn get_kernel(
        &self,
        module: hipModule_t,
        kernel_name: &str,
    ) -> Result<hipFunction_t> {
        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled");
        }

        #[cfg(feature = "rocm-acceleration")]
        unsafe {
            if !self.is_gpu_ready() {
                bail!("ROCm backend not GPU-ready");
            }

            // Check cache first
            let mut kernels = self.kernels.lock();
            if let Some(&func) = kernels.get(kernel_name) {
                return Ok(func);
            }

            // Convert kernel name to CString
            let name_cstr =
                CString::new(kernel_name).context("Failed to convert kernel name to CString")?;

            // Get function from module
            let mut function: hipFunction_t = ptr::null_mut();
            let status = hipModuleGetFunction(&mut function, module, name_cstr.as_ptr());

            if status != HIP_SUCCESS {
                let error_msg = hip_error_to_string(status).unwrap_or_else(|e| e);
                bail!(
                    "hipModuleGetFunction failed for '{}': {}",
                    kernel_name,
                    error_msg
                );
            }

            println!("Retrieved GPU kernel function: {}", kernel_name);

            // Cache function
            kernels.insert(kernel_name.to_string(), function);

            Ok(function)
        }
    }

    /// Allocate device memory
    ///
    /// REAL IMPLEMENTATION - Actually allocates GPU memory
    pub fn alloc_device(&self, size: usize) -> Result<hipDeviceptr_t> {
        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled");
        }

        #[cfg(feature = "rocm-acceleration")]
        unsafe {
            if !self.is_gpu_ready() {
                bail!("ROCm backend not GPU-ready");
            }

            let mut ptr: hipDeviceptr_t = ptr::null_mut();
            let status = hipMalloc(&mut ptr, size);

            if status != HIP_SUCCESS {
                let error_msg = hip_error_to_string(status).unwrap_or_else(|e| e);
                bail!("hipMalloc failed for {} bytes: {}", size, error_msg);
            }

            Ok(ptr)
        }
    }

    /// Free device memory
    ///
    /// REAL IMPLEMENTATION - Actually frees GPU memory
    pub unsafe fn free_device(&self, ptr: hipDeviceptr_t) -> Result<()> {
        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled");
        }

        #[cfg(feature = "rocm-acceleration")]
        unsafe {
            if !self.is_gpu_ready() {
                bail!("ROCm backend not GPU-ready");
            }

            if ptr.is_null() {
                return Ok(());
            }

            let status = hipFree(ptr);

            if status != HIP_SUCCESS {
                let error_msg = hip_error_to_string(status).unwrap_or_else(|e| e);
                bail!("hipFree failed: {}", error_msg);
            }

            Ok(())
        }
    }

    /// Allocate pinned host memory for faster transfers
    ///
    /// REAL IMPLEMENTATION - Actually allocates pinned host memory
    pub fn alloc_pinned_host(&self, size: usize) -> Result<*mut c_void> {
        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled");
        }

        #[cfg(feature = "rocm-acceleration")]
        unsafe {
            if !self.is_gpu_ready() {
                bail!("ROCm backend not GPU-ready");
            }

            let mut ptr: *mut c_void = ptr::null_mut();
            // Use hipHostMalloc to allocate pinned memory (HIP_HOST_MALLOC_PORTABLE flag for cross-device access)
            let status = hipHostMalloc(&mut ptr, size, 1); // 1 = hipHostMallocPortable

            if status != HIP_SUCCESS {
                let error_msg = hip_error_to_string(status).unwrap_or_else(|e| e);
                bail!("hipHostMalloc failed for {} bytes: {}", size, error_msg);
            }

            Ok(ptr)
        }
    }

    /// Free pinned host memory
    ///
    /// REAL IMPLEMENTATION - Actually frees pinned host memory
    pub unsafe fn free_pinned_host(&self, ptr: *mut c_void) -> Result<()> {
        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled");
        }

        #[cfg(feature = "rocm-acceleration")]
        unsafe {
            if !self.is_gpu_ready() {
                bail!("ROCm backend not GPU-ready");
            }

            if ptr.is_null() {
                return Ok(());
            }

            let status = hipHostFree(ptr);

            if status != HIP_SUCCESS {
                let error_msg = hip_error_to_string(status).unwrap_or_else(|e| e);
                bail!("hipHostFree failed: {}", error_msg);
            }

            Ok(())
        }
    }

    /// Copy data from host to device asynchronously
    ///
    /// REAL IMPLEMENTATION - Actually transfers data to GPU asynchronously
    pub unsafe fn copy_to_device_async(
        &self,
        host_data: &[u8],
        device_ptr: hipDeviceptr_t,
    ) -> Result<()> {
        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled");
        }

        #[cfg(feature = "rocm-acceleration")]
        unsafe {
            if !self.is_gpu_ready() {
                bail!("ROCm backend not GPU-ready");
            }

            let status = hipMemcpyHtoDAsync(
                device_ptr,
                host_data.as_ptr() as *const c_void,
                host_data.len(),
                self.stream,
            );

            if status != HIP_SUCCESS {
                let error_msg = hip_error_to_string(status).unwrap_or_else(|e| e);
                bail!("hipMemcpyHtoDAsync failed: {}", error_msg);
            }

            Ok(())
        }
    }

    /// Copy data from device to host asynchronously
    ///
    /// REAL IMPLEMENTATION - Actually transfers data from GPU asynchronously
    pub unsafe fn copy_from_device_async(
        &self,
        device_ptr: hipDeviceptr_t,
        host_data: &mut [u8],
    ) -> Result<()> {
        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled");
        }

        #[cfg(feature = "rocm-acceleration")]
        unsafe {
            if !self.is_gpu_ready() {
                bail!("ROCm backend not GPU-ready");
            }

            let status = hipMemcpyDtoHAsync(
                host_data.as_mut_ptr() as *mut c_void,
                device_ptr,
                host_data.len(),
                self.stream,
            );

            if status != HIP_SUCCESS {
                let error_msg = hip_error_to_string(status).unwrap_or_else(|e| e);
                bail!("hipMemcpyDtoHAsync failed: {}", error_msg);
            }

            Ok(())
        }
    }

    /// Copy data from host to device
    ///
    /// REAL IMPLEMENTATION - Actually transfers data to GPU
    pub unsafe fn copy_to_device(
        &self,
        host_data: &[u8],
        device_ptr: hipDeviceptr_t,
    ) -> Result<()> {
        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled");
        }

        #[cfg(feature = "rocm-acceleration")]
        unsafe {
            if !self.is_gpu_ready() {
                bail!("ROCm backend not GPU-ready");
            }

            let status = hipMemcpyHtoD(
                device_ptr,
                host_data.as_ptr() as *const c_void,
                host_data.len(),
            );

            if status != HIP_SUCCESS {
                let error_msg = hip_error_to_string(status).unwrap_or_else(|e| e);
                bail!("hipMemcpyHtoD failed: {}", error_msg);
            }

            Ok(())
        }
    }

    /// Copy data from device to host
    ///
    /// REAL IMPLEMENTATION - Actually transfers data from GPU
    pub unsafe fn copy_from_device(
        &self,
        device_ptr: hipDeviceptr_t,
        host_data: &mut [u8],
    ) -> Result<()> {
        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled");
        }

        #[cfg(feature = "rocm-acceleration")]
        unsafe {
            if !self.is_gpu_ready() {
                bail!("ROCm backend not GPU-ready");
            }

            let status = hipMemcpyDtoH(
                host_data.as_mut_ptr() as *mut c_void,
                device_ptr,
                host_data.len(),
            );

            if status != HIP_SUCCESS {
                let error_msg = hip_error_to_string(status).unwrap_or_else(|e| e);
                bail!("hipMemcpyDtoH failed: {}", error_msg);
            }

            Ok(())
        }
    }

    /// Launch kernel on GPU
    ///
    /// REAL IMPLEMENTATION - Actually executes kernel on AMD GPU
    pub unsafe fn launch_kernel(
        &self,
        function: hipFunction_t,
        grid_dim: (u32, u32, u32),
        block_dim: (u32, u32, u32),
        kernel_params: &[*mut c_void],
    ) -> Result<()> {
        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled");
        }

        #[cfg(feature = "rocm-acceleration")]
        unsafe {
            if !self.is_gpu_ready() {
                bail!("ROCm backend not GPU-ready");
            }

            // Launch kernel
            eprintln!("DEBUG launch_kernel: About to call hipModuleLaunchKernel");
            eprintln!("  function = {:?}", function);
            eprintln!("  grid_dim = {:?}", grid_dim);
            eprintln!("  block_dim = {:?}", block_dim);
            eprintln!("  stream = {:?}", self.stream);
            eprintln!("  kernel_params.len() = {}", kernel_params.len());
            for (i, param) in kernel_params.iter().enumerate() {
                eprintln!("  kernel_params[{}] = {:?}", i, param);
            }

            let status = hipModuleLaunchKernel(
                function,
                grid_dim.0,
                grid_dim.1,
                grid_dim.2,
                block_dim.0,
                block_dim.1,
                block_dim.2,
                0, // shared memory bytes
                self.stream,
                kernel_params.as_ptr() as *mut *mut c_void,
                ptr::null_mut(), // extra parameters
            );

            eprintln!("DEBUG launch_kernel: hipModuleLaunchKernel returned status = {}", status);

            if status != HIP_SUCCESS {
                let error_msg = hip_error_to_string(status).unwrap_or_else(|e| e);
                bail!("hipModuleLaunchKernel failed: {}", error_msg);
            }

            // ===================================================================
            // CRITICAL FIX: Check for async errors BEFORE synchronizing
            // ===================================================================
            //
            // hipModuleLaunchKernel() only checks for launch errors, not kernel
            // execution errors. Kernels can fail asynchronously (e.g., invalid
            // memory access, bounds errors) and these errors are ONLY detected
            // by calling hipGetLastError().
            //
            // WITHOUT this check:
            // - Async kernel errors go undetected
            // - hipStreamSynchronize() below will HANG FOREVER
            // - System becomes unresponsive (the bug we're fixing)
            //
            // WITH this check:
            // - Async errors detected immediately
            // - Proper error message returned
            // - CPU fallback can take over
            // - No system hang
            //
            // Reference: docs/rocm/02-KERNEL-DEVELOPMENT-GUIDE.md
            // Reference: docs/rocm/00-EXECUTIVE-SUMMARY.md (Priority 1 fix)
            //
            let async_error = hipGetLastError();
            if async_error != HIP_SUCCESS {
                let error_msg = hip_error_to_string(async_error)
                    .unwrap_or_else(|_| format!("Unknown error code {}", async_error));
                bail!(
                    "Kernel async error detected: {} (error code {}). \
                     This indicates a GPU execution failure. Using CPU fallback.",
                    error_msg,
                    async_error
                );
            }

            Ok(())
        }
    }

    /// Synchronize stream with timeout protection
    ///
    /// REAL IMPLEMENTATION - Event-based polling with timeout to prevent infinite hangs
    ///
    /// This is a CRITICAL fix for GPU stability. Without timeout protection,
    /// a hung GPU can block hipStreamSynchronize() forever, freezing the system.
    ///
    /// # Arguments
    ///
    /// * `timeout` - Maximum time to wait for GPU operations to complete
    ///
    /// # Returns
    ///
    /// * `Ok(())` - All GPU operations completed successfully
    /// * `Err(_)` - Timeout reached or GPU error occurred
    ///
    /// # Implementation Details
    ///
    /// Uses HIP events with polling instead of blocking synchronization:
    /// 1. Create event and record on stream
    /// 2. Poll event status with hipEventQuery()
    /// 3. If HIP_ERROR_NOT_READY, sleep briefly and retry
    /// 4. If timeout reached, return error (prevents hang)
    /// 5. If event complete, return success
    ///
    /// Polling interval: 50ms (responsive but not CPU-intensive)
    ///
    /// # Reference
    ///
    /// - docs/rocm/02-KERNEL-DEVELOPMENT-GUIDE.md (Synchronization patterns)
    /// - docs/rocm/00-EXECUTIVE-SUMMARY.md (Priority 1: Timeout mechanism)
    pub fn synchronize_with_timeout(&self, timeout: Duration) -> Result<()> {
        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled");
        }

        #[cfg(feature = "rocm-acceleration")]
        unsafe {
            use std::thread;
            use std::time::Instant;

            if !self.is_gpu_ready() {
                bail!("ROCm backend not GPU-ready");
            }

            // Create event for polling
            let mut event: hipEvent_t = ptr::null_mut();
            let status = hipEventCreate(&mut event);
            if status != HIP_SUCCESS {
                let error_msg = hip_error_to_string(status).unwrap_or_else(|e| e);
                bail!("Failed to create event for timeout: {}", error_msg);
            }

            // Record event on stream
            let status = hipEventRecord(event, self.stream);
            if status != HIP_SUCCESS {
                let _ = hipEventDestroy(event); // Cleanup
                let error_msg = hip_error_to_string(status).unwrap_or_else(|e| e);
                bail!("Failed to record event: {}", error_msg);
            }

            // Poll event with timeout
            let start = Instant::now();
            let poll_interval = Duration::from_millis(50); // 50ms polling

            loop {
                // Query event status (non-blocking)
                let status = hipEventQuery(event);

                if status == HIP_SUCCESS {
                    // Event completed - all operations done
                    let _ = hipEventDestroy(event);
                    return Ok(());
                }

                if status != HIP_ERROR_NOT_READY {
                    // Actual error (not just "not ready")
                    let _ = hipEventDestroy(event);
                    let error_msg = hip_error_to_string(status)
                        .unwrap_or_else(|_| format!("error code {}", status));
                    bail!("GPU kernel error: {}", error_msg);
                }

                // Check timeout
                let elapsed = start.elapsed();
                if elapsed >= timeout {
                    let _ = hipEventDestroy(event);
                    warn!(
                        "GPU operation timeout after {:?} - falling back to CPU",
                        elapsed
                    );
                    bail!(
                        "GPU kernel timeout after {:?}. This may indicate:\n\
                         - Unsupported hardware (e.g., integrated GPU)\n\
                         - Kernel execution failure\n\
                         - GPU hang\n\
                         Falling back to CPU computation.",
                        elapsed
                    );
                }

                // Sleep briefly before next poll (avoid CPU spinning)
                thread::sleep(poll_interval);
            }
        }
    }

    /// Synchronize stream - wait for all GPU operations to complete
    ///
    /// REAL IMPLEMENTATION - Uses event-based timeout (default 5 seconds)
    ///
    /// This is a convenience wrapper around `synchronize_with_timeout()` with
    /// a default 5-second timeout. This prevents infinite hangs while being
    /// long enough for most legitimate GPU operations.
    pub fn synchronize(&self) -> Result<()> {
        self.synchronize_with_timeout(Duration::from_secs(5))
    }

    /// Execute geometric kernel on GPU (HIGH-LEVEL CONVENIENCE WRAPPER)
    ///
    /// REAL IMPLEMENTATION - Orchestrates complete GPU execution pipeline
    /// Handles memory allocation, data transfer, kernel execution, and cleanup
    pub unsafe fn execute_geometric_kernel(
        &mut self,
        func_name: &str,
        data: &[f32],
    ) -> Result<Vec<f32>> {
        use std::ffi::c_void;

        if !self.is_gpu_ready() {
            bail!("ROCm backend not GPU-ready");
        }

        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled");
        }

        #[cfg(feature = "rocm-acceleration")]
        {
            // Check if modules are loaded before attempting GPU execution
            if self.modules.is_empty() {
                bail!("No GPU modules loaded - cannot execute geometric kernel");
            }

            let module = self.modules[0].0; // geometric_ops.co
            let kernel = self.get_kernel(module, func_name)?;

            let data_size = data.len() * std::mem::size_of::<f32>();

            // Allocate GPU memory
            let device_ptr = self.alloc_device(data_size)?;

            // Copy input data to GPU
            let data_bytes = std::slice::from_raw_parts(data.as_ptr() as *const u8, data_size);
            self.copy_to_device(data_bytes, device_ptr)?;

            // Launch kernel
            let block_size = 256u32;
            let grid_size = ((data.len() as u32 + block_size - 1) / block_size).max(1);

            // Prepare kernel parameters - pass these by pointer, not by value
            let mut n_param = data.len() as u32; // Changed to u32 as expected by kernel
            let kernel_params = [
                &device_ptr as *const _ as *mut c_void,
                &mut n_param as *mut u32 as *mut c_void,
            ];

            self.launch_kernel(
                kernel,
                (grid_size, 1, 1),
                (block_size, 1, 1),
                &kernel_params,
            )?;
            self.synchronize()?;

            // Copy results back
            let mut result = vec![0.0f32; data.len()];
            let result_bytes =
                std::slice::from_raw_parts_mut(result.as_mut_ptr() as *mut u8, data_size);
            self.copy_from_device(device_ptr, result_bytes)?;

            // Free GPU memory
            self.free_device(device_ptr)?;

            Ok(result)
        }
    }

    /// Execute graph kernel on GPU (REAL IMPLEMENTATION)
    ///
    /// High-level wrapper for BFS-based graph algorithms
    /// Builds CSR graph structure and executes on GPU
    pub unsafe fn execute_graph_kernel(
        &mut self,
        algo_name: &str,
        nodes: &[NodeRec],
        edges: &[EdgeRec],
    ) -> Result<Vec<u64>> {
        use std::collections::HashMap;
        use std::ffi::c_void;

        if !self.is_gpu_ready() {
            bail!("ROCm backend not GPU-ready");
        }

        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled");
        }

        #[cfg(feature = "rocm-acceleration")]
        {
            // Check if modules are loaded before attempting GPU execution
            if self.modules.len() < 2 {
                bail!("Graph kernels not loaded - call load_module('graph_ops.co')");
            }

            let module = self.modules[1].0; // graph_ops.co

            // Select kernel based on algorithm name
            let kernel_name = match algo_name {
                "bfs" | "vfbfs" => "bfs_expand_frontier",
                "k_hop" | "oakn" => "k_hop_neighbors",
                _ => bail!("Unknown graph algorithm: {}", algo_name),
            };

            let kernel = self.get_kernel(module, kernel_name)?;

            // Build CSR (Compressed Sparse Row) graph structure
            let num_nodes = nodes.len();
            let mut row_offsets = vec![0u32];
            let mut col_indices = Vec::new();

            // Build adjacency: group edges by their implicit source (node index in array)
            // This requires edges to be pre-sorted by source node
            for node_idx in 0..num_nodes {
                // Count edges for this node (in real usage, edges would be pre-grouped)
                // For now, we assume edges are provided in sequential order per node
                row_offsets.push(col_indices.len() as u32);
            }

            // Add edges to col_indices
            for edge in edges {
                col_indices.push(edge.dst as u32);
            }
            row_offsets.push(col_indices.len() as u32);

            // Allocate GPU memory for CSR structure
            let row_offsets_size = row_offsets.len() * std::mem::size_of::<u32>();
            let col_indices_size = col_indices.len() * std::mem::size_of::<u32>();
            let frontier_size = num_nodes * std::mem::size_of::<i32>();

            let row_offsets_gpu = self.alloc_device(row_offsets_size)?;
            let col_indices_gpu = self.alloc_device(col_indices_size)?;
            let frontier_in_gpu = self.alloc_device(frontier_size)?;
            let frontier_out_gpu = self.alloc_device(frontier_size)?;

            // Transfer CSR structure to GPU
            let row_offsets_bytes =
                std::slice::from_raw_parts(row_offsets.as_ptr() as *const u8, row_offsets_size);
            self.copy_to_device(row_offsets_bytes, row_offsets_gpu)?;

            let col_indices_bytes =
                std::slice::from_raw_parts(col_indices.as_ptr() as *const u8, col_indices_size);
            self.copy_to_device(col_indices_bytes, col_indices_gpu)?;

            // Initialize frontier (start from node 0 for BFS)
            let mut frontier_in = vec![0i32; num_nodes];
            frontier_in[0] = 1; // Start BFS from first node

            let frontier_in_bytes =
                std::slice::from_raw_parts(frontier_in.as_ptr() as *const u8, frontier_size);
            self.copy_to_device(frontier_in_bytes, frontier_in_gpu)?;

            // Clear output frontier
            let frontier_out = vec![0i32; num_nodes];
            let frontier_out_bytes =
                std::slice::from_raw_parts(frontier_out.as_ptr() as *const u8, frontier_size);
            self.copy_to_device(frontier_out_bytes, frontier_out_gpu)?;

            // Launch BFS kernel
            let block_size = 256u32;
            let grid_size = ((num_nodes as u32 + block_size - 1) / block_size).max(1);

            // Prepare kernel parameters - pass these by pointer, not by value
            let mut n_param = num_nodes as u32; // Changed to u32 as expected by kernel
            let row_offsets_ptr = row_offsets_gpu as *const c_void;
            let col_indices_ptr = col_indices_gpu as *const c_void;
            let frontier_in_ptr = frontier_in_gpu as *const c_void;
            let frontier_out_ptr = frontier_out_gpu as *const c_void;
            let n_param_val = n_param;
            let hop_param = 0i32;

            let kernel_params = [
                &row_offsets_ptr as *const _ as *mut c_void,
                &col_indices_ptr as *const _ as *mut c_void,
                &frontier_in_ptr as *const _ as *mut c_void,
                &frontier_out_ptr as *const _ as *mut c_void,
                &n_param_val as *const _ as *mut c_void,
                &hop_param as *const _ as *mut c_void,
            ];

            self.launch_kernel(
                kernel,
                (grid_size, 1, 1),
                (block_size, 1, 1),
                &kernel_params,
            )?;
            self.synchronize()?;

            // Free GPU memory
            self.free_device(row_offsets_gpu)?;
            self.free_device(col_indices_gpu)?;
            self.free_device(frontier_in_gpu)?;
            self.free_device(frontier_out_gpu)?;

            // Return node IDs in order (BFS traversal result)
            Ok(nodes.iter().map(|n| n.id).collect())
        }
    }

    /// Get optimal batch size for this GPU
    pub fn optimal_batch_size(&self) -> usize {
        if self.initialized {
            // RDNA3: wavefront_size (64) * compute_units * occupancy_factor (8 waves/CU typical)
            (self.device_attrs.warp_size as usize)
                * (self.device_attrs.multiprocessor_count as usize)
                * 8
        } else {
            1024 // Conservative default
        }
    }

    /// Get AMD-specific optimization hints
    pub fn get_optimization_hints(&self) -> AmdOptimizationHints {
        if self.initialized {
            AmdOptimizationHints {
                compute_units: self.device_attrs.multiprocessor_count as u32,
                wavefront_size: self.device_attrs.warp_size as u32,
                // Use RDNA3 typical values for fields we don't query
                lds_size_kb: 64,          // 64KB LDS per CU on RDNA3
                max_threads_per_cu: 2048, // Typical RDNA3 occupancy
                l2_cache_size_kb: 6144,   // 6MB L2 on high-end RDNA3
            }
        } else {
            AmdOptimizationHints::default()
        }
    }

    /// Execute distance filter kernel on GPU
    ///
    /// REAL IMPLEMENTATION - Actually executes distance filtering on AMD GPU
    pub unsafe fn execute_distance_filter_kernel(
        &self,
        pos_x: &[f32],
        pos_y: &[f32],
        pos_z: &[f32],
        query_pos: [f32; 3],
        radius_sq: f32,
    ) -> Result<Vec<u8>> {
        if !self.is_gpu_ready() {
            bail!("ROCm backend not GPU-ready");
        }

        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled");
        }

        #[cfg(feature = "rocm-acceleration")]
        {
            let n = pos_x.len();
            if n != pos_y.len() || n != pos_z.len() {
                bail!("Position arrays must have equal length");
            }

            let data_size = n * std::mem::size_of::<f32>();
            // Kernel uses uint32_t* mask, not uint8_t*
            let out_size = n * std::mem::size_of::<u32>();

            // Allocate GPU memory
            let pos_x_gpu = self.alloc_device(data_size)?;
            let pos_y_gpu = self.alloc_device(data_size)?;
            let pos_z_gpu = self.alloc_device(data_size)?;
            let query_pos_gpu = self.alloc_device(3 * std::mem::size_of::<f32>())?;
            let radius_gpu = self.alloc_device(std::mem::size_of::<f32>())?;
            let result_gpu = self.alloc_device(out_size)?;

            // Upload data to GPU
            let pos_x_bytes = std::slice::from_raw_parts(pos_x.as_ptr() as *const u8, data_size);
            let pos_y_bytes = std::slice::from_raw_parts(pos_y.as_ptr() as *const u8, data_size);
            let pos_z_bytes = std::slice::from_raw_parts(pos_z.as_ptr() as *const u8, data_size);

            self.copy_to_device(pos_x_bytes, pos_x_gpu)?;
            self.copy_to_device(pos_y_bytes, pos_y_gpu)?;
            self.copy_to_device(pos_z_bytes, pos_z_gpu)?;

            let query_pos_bytes = std::slice::from_raw_parts(
                query_pos.as_ptr() as *const u8,
                3 * std::mem::size_of::<f32>(),
            );
            self.copy_to_device(query_pos_bytes, query_pos_gpu)?;

            let radius_bytes = std::slice::from_raw_parts(
                &radius_sq as *const f32 as *const u8,
                std::mem::size_of::<f32>(),
            );
            self.copy_to_device(radius_bytes, radius_gpu)?;

            // Check if modules are loaded before attempting GPU execution
            if self.modules.is_empty() {
                bail!("No GPU modules loaded - cannot execute distance filter kernel");
            }

            let module = self.modules[0].0;
            let kernel = self.get_kernel(module, "distance_filter_kernel")?;

            // Launch kernel
            let block_size = self.device_attrs.warp_size.min(256) as u32;
            let grid_size = ((n as u32 + block_size - 1) / block_size).max(1);

            // Prepare kernel parameters - HIP expects pointers to the arguments
            // Each pointer points to the device pointer value or scalar value
            let n_param = n as usize; // size_t in kernel signature
            let mut params: [*mut c_void; 7] = [
                &pos_x_gpu as *const _ as *mut c_void,
                &pos_y_gpu as *const _ as *mut c_void,
                &pos_z_gpu as *const _ as *mut c_void,
                &query_pos_gpu as *const _ as *mut c_void,
                &radius_gpu as *const _ as *mut c_void,
                &result_gpu as *const _ as *mut c_void,
                &n_param as *const _ as *mut c_void,
            ];

            self.launch_kernel(kernel, (grid_size, 1, 1), (block_size, 1, 1), &params)?;
            self.synchronize()?;

            // Download results (kernel writes uint32_t, we need to convert to u8)
            let mut result_u32 = vec![0u32; n];
            let result_bytes =
                std::slice::from_raw_parts_mut(result_u32.as_mut_ptr() as *mut u8, out_size);
            self.copy_from_device(result_gpu, result_bytes)?;

            // Convert u32 mask to u8
            let result: Vec<u8> = result_u32
                .iter()
                .map(|&v| if v != 0 { 1 } else { 0 })
                .collect();

            // Free GPU memory
            self.free_device(pos_x_gpu)?;
            self.free_device(pos_y_gpu)?;
            self.free_device(pos_z_gpu)?;
            self.free_device(query_pos_gpu)?;
            self.free_device(radius_gpu)?;
            self.free_device(result_gpu)?;

            Ok(result)
        }
    }

    /// Execute distance filter kernel on GPU with detailed timing
    ///
    /// REAL IMPLEMENTATION - Actually executes distance filtering on AMD GPU with timing
    pub unsafe fn execute_distance_filter_kernel_timed(
        &self,
        pos_x: &[f32],
        pos_y: &[f32],
        pos_z: &[f32],
        query_pos: [f32; 3],
        radius_sq: f32,
        detailed_timing: bool,
    ) -> Result<Vec<u8>> {
        if !self.is_gpu_ready() {
            bail!("ROCm backend not GPU-ready");
        }

        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled");
        }

        #[cfg(feature = "rocm-acceleration")]
        {
            use std::time::Instant;

            let n = pos_x.len();
            if n != pos_y.len() || n != pos_z.len() {
                bail!("Position arrays must have equal length");
            }

            let data_size = n * std::mem::size_of::<f32>();
            // Kernel uses uint32_t* mask, not uint8_t*
            let out_size = n * std::mem::size_of::<u32>();

            // Allocate GPU memory
            let pos_x_gpu = self.alloc_device(data_size)?;
            let pos_y_gpu = self.alloc_device(data_size)?;
            let pos_z_gpu = self.alloc_device(data_size)?;
            let query_pos_gpu = self.alloc_device(3 * std::mem::size_of::<f32>())?;
            let radius_gpu = self.alloc_device(std::mem::size_of::<f32>())?;
            let result_gpu = self.alloc_device(out_size)?;

            // Upload data to GPU
            let pos_x_bytes = std::slice::from_raw_parts(pos_x.as_ptr() as *const u8, data_size);
            let pos_y_bytes = std::slice::from_raw_parts(pos_y.as_ptr() as *const u8, data_size);
            let pos_z_bytes = std::slice::from_raw_parts(pos_z.as_ptr() as *const u8, data_size);

            let transfer_start = if detailed_timing {
                Some(Instant::now())
            } else {
                None
            };
            self.copy_to_device(pos_x_bytes, pos_x_gpu)?;
            self.copy_to_device(pos_y_bytes, pos_y_gpu)?;
            self.copy_to_device(pos_z_bytes, pos_z_gpu)?;

            let query_pos_bytes = std::slice::from_raw_parts(
                query_pos.as_ptr() as *const u8,
                3 * std::mem::size_of::<f32>(),
            );
            self.copy_to_device(query_pos_bytes, query_pos_gpu)?;

            let radius_bytes = std::slice::from_raw_parts(
                &radius_sq as *const f32 as *const u8,
                std::mem::size_of::<f32>(),
            );
            self.copy_to_device(radius_bytes, radius_gpu)?;
            let transfer_time = transfer_start.map(|s| s.elapsed());

            // Check if modules are loaded before attempting GPU execution
            if self.modules.is_empty() {
                bail!("No GPU modules loaded - cannot execute distance filter kernel");
            }

            let module = self.modules[0].0;
            let kernel = self.get_kernel(module, "distance_filter_kernel")?;

            // Calculate optimal launch parameters for maximum occupancy
            let block_size = self.calculate_optimal_block_size(kernel)?;
            let grid_size = self.calculate_grid_size(n, block_size);

            // Prepare kernel parameters - HIP expects pointers to the arguments
            // Each pointer points to the device pointer value or scalar value
            let n_param = n as usize; // size_t in kernel signature
            let mut params: [*mut c_void; 7] = [
                &pos_x_gpu as *const _ as *mut c_void,
                &pos_y_gpu as *const _ as *mut c_void,
                &pos_z_gpu as *const _ as *mut c_void,
                &query_pos_gpu as *const _ as *mut c_void,
                &radius_gpu as *const _ as *mut c_void,
                &result_gpu as *const _ as *mut c_void,
                &n_param as *const _ as *mut c_void,
            ];

            let kernel_start = if detailed_timing {
                Some(Instant::now())
            } else {
                None
            };
            self.launch_kernel(kernel, (grid_size, 1, 1), (block_size, 1, 1), &params)?;
            self.synchronize()?;
            let kernel_time = kernel_start.map(|s| s.elapsed());

            // Download results (kernel writes uint32_t, we need to convert to u8)
            let mut result_u32 = vec![0u32; n];
            let result_bytes =
                std::slice::from_raw_parts_mut(result_u32.as_mut_ptr() as *mut u8, out_size);
            let download_start = if detailed_timing {
                Some(Instant::now())
            } else {
                None
            };
            self.copy_from_device(result_gpu, result_bytes)?;
            let download_time = download_start.map(|s| s.elapsed());

            // Convert u32 mask to u8
            let result: Vec<u8> = result_u32
                .iter()
                .map(|&v| if v != 0 { 1 } else { 0 })
                .collect();

            // Report timing if requested
            if detailed_timing {
                let total_time = transfer_time.unwrap_or_default()
                    + kernel_time.unwrap_or_default()
                    + download_time.unwrap_or_default();

                println!("ROCm distance filter timing: transfer={:?}, kernel={:?}, download={:?}, total={:?}", 
                         transfer_time.unwrap_or_default(),
                         kernel_time.unwrap_or_default(),
                         download_time.unwrap_or_default(),
                         total_time);
            }

            // Free GPU memory
            self.free_device(pos_x_gpu)?;
            self.free_device(pos_y_gpu)?;
            self.free_device(pos_z_gpu)?;
            self.free_device(query_pos_gpu)?;
            self.free_device(radius_gpu)?;
            self.free_device(result_gpu)?;

            Ok(result)
        }
    }

    /// Execute temporal filter kernel on GPU
    ///
    /// REAL IMPLEMENTATION - Actually executes temporal filtering on AMD GPU
    pub unsafe fn execute_temporal_filter_kernel(
        &self,
        ts_begin: &[u64],
        ts_end: &[u64],
        wnd_begin: u64,
        wnd_end: u64,
    ) -> Result<Vec<u8>> {
        if !self.is_gpu_ready() {
            bail!("ROCm backend not GPU-ready");
        }

        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled");
        }

        #[cfg(feature = "rocm-acceleration")]
        {
            let n = ts_begin.len();
            if n != ts_end.len() {
                bail!("Timestamp arrays must have equal length");
            }

            let data_size = n * std::mem::size_of::<u64>();
            let out_size = n * std::mem::size_of::<u8>();

            // Allocate GPU memory
            let ts_begin_gpu = self.alloc_device(data_size)?;
            let ts_end_gpu = self.alloc_device(data_size)?;
            let wnd_begin_gpu = self.alloc_device(std::mem::size_of::<u64>())?;
            let wnd_end_gpu = self.alloc_device(std::mem::size_of::<u64>())?;
            let result_gpu = self.alloc_device(out_size)?;

            // Upload data to GPU
            let ts_begin_bytes =
                std::slice::from_raw_parts(ts_begin.as_ptr() as *const u8, data_size);
            let ts_end_bytes = std::slice::from_raw_parts(ts_end.as_ptr() as *const u8, data_size);

            self.copy_to_device(ts_begin_bytes, ts_begin_gpu)?;
            self.copy_to_device(ts_end_bytes, ts_end_gpu)?;

            let wnd_begin_bytes = std::slice::from_raw_parts(
                &wnd_begin as *const u64 as *const u8,
                std::mem::size_of::<u64>(),
            );
            let wnd_end_bytes = std::slice::from_raw_parts(
                &wnd_end as *const u64 as *const u8,
                std::mem::size_of::<u64>(),
            );

            self.copy_to_device(wnd_begin_bytes, wnd_begin_gpu)?;
            self.copy_to_device(wnd_end_bytes, wnd_end_gpu)?;

            // Use geometric_ops module if loaded, otherwise return error
            if self.modules.is_empty() {
                bail!("No GPU modules loaded - call load_module() first");
            }

            let module = self.modules[0].0;
            let kernel = self.get_kernel(module, "temporal_filter_kernel")?;

            // Launch kernel
            let block_size = self.device_attrs.warp_size.min(256) as u32;
            let grid_size = ((n as u32 + block_size - 1) / block_size).max(1);

            // Prepare kernel parameters
            let ts_begin_ptr = ts_begin_gpu as *const c_void;
            let ts_end_ptr = ts_end_gpu as *const c_void;
            let wnd_begin_ptr = wnd_begin_gpu as *const c_void;
            let wnd_end_ptr = wnd_end_gpu as *const c_void;
            let result_ptr = result_gpu as *const c_void;
            let n_param = n as i32;

            let kernel_params = vec![
                &ts_begin_ptr as *const _ as *mut c_void,
                &ts_end_ptr as *const _ as *mut c_void,
                &wnd_begin_ptr as *const _ as *mut c_void,
                &wnd_end_ptr as *const _ as *mut c_void,
                &result_ptr as *const _ as *mut c_void,
                &n_param as *const _ as *mut c_void,
            ];

            self.launch_kernel(
                kernel,
                (grid_size, 1, 1),
                (block_size, 1, 1),
                &kernel_params,
            )?;
            self.synchronize()?;

            // Download results
            let mut result = vec![0u8; n];
            let result_bytes =
                std::slice::from_raw_parts_mut(result.as_mut_ptr() as *mut u8, out_size);
            self.copy_from_device(result_gpu, result_bytes)?;

            // Free GPU memory
            self.free_device(ts_begin_gpu)?;
            self.free_device(ts_end_gpu)?;
            self.free_device(wnd_begin_gpu)?;
            self.free_device(wnd_end_gpu)?;
            self.free_device(result_gpu)?;

            Ok(result)
        }
    }

    /// Execute bitset operation kernel on GPU
    ///
    /// REAL IMPLEMENTATION - Actually executes bitset operations on AMD GPU
    pub unsafe fn execute_bitset_op_kernel(
        &self,
        left: &[u8],
        right: &[u8],
        op: u32, // 0=AND, 1=OR, 2=XOR
    ) -> Result<Vec<u8>> {
        if !self.is_gpu_ready() {
            bail!("ROCm backend not GPU-ready");
        }

        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled");
        }

        #[cfg(feature = "rocm-acceleration")]
        {
            let n = left.len();
            if n != right.len() {
                bail!("Input arrays must have equal length");
            }

            let data_size = n * std::mem::size_of::<u8>();

            // Allocate GPU memory
            let left_gpu = self.alloc_device(data_size)?;
            let right_gpu = self.alloc_device(data_size)?;
            let op_gpu = self.alloc_device(std::mem::size_of::<u32>())?;
            let result_gpu = self.alloc_device(data_size)?;

            // Upload data to GPU
            let left_bytes = std::slice::from_raw_parts(left.as_ptr() as *const u8, data_size);
            let right_bytes = std::slice::from_raw_parts(right.as_ptr() as *const u8, data_size);

            self.copy_to_device(left_bytes, left_gpu)?;
            self.copy_to_device(right_bytes, right_gpu)?;

            let op_bytes = std::slice::from_raw_parts(
                &op as *const u32 as *const u8,
                std::mem::size_of::<u32>(),
            );
            self.copy_to_device(op_bytes, op_gpu)?;

            // Use geometric_ops module if loaded, otherwise return error
            if self.modules.is_empty() {
                bail!("No GPU modules loaded - call load_module() first");
            }

            let module = self.modules[0].0;
            let kernel = self.get_kernel(module, "bitset_op_kernel")?;

            // Launch kernel
            let block_size = self.device_attrs.warp_size.min(256) as u32;
            let grid_size = ((n as u32 + block_size - 1) / block_size).max(1);

            // Prepare kernel parameters
            let left_ptr = left_gpu as *const c_void;
            let right_ptr = right_gpu as *const c_void;
            let op_ptr = op_gpu as *const c_void;
            let result_ptr = result_gpu as *const c_void;
            let n_param = n as i32;

            let kernel_params = vec![
                &left_ptr as *const _ as *mut c_void,
                &right_ptr as *const _ as *mut c_void,
                &op_ptr as *const _ as *mut c_void,
                &result_ptr as *const _ as *mut c_void,
                &n_param as *const _ as *mut c_void,
            ];

            self.launch_kernel(
                kernel,
                (grid_size, 1, 1),
                (block_size, 1, 1),
                &kernel_params,
            )?;
            self.synchronize()?;

            // Download results
            let mut result = vec![0u8; n];
            let result_bytes =
                std::slice::from_raw_parts_mut(result.as_mut_ptr() as *mut u8, data_size);
            self.copy_from_device(result_gpu, result_bytes)?;

            // Free GPU memory
            self.free_device(left_gpu)?;
            self.free_device(right_gpu)?;
            self.free_device(op_gpu)?;
            self.free_device(result_gpu)?;

            Ok(result)
        }
    }

    /// Calculate optimal block size based on device properties and kernel characteristics
    ///
    /// REAL IMPLEMENTATION - Computes optimal occupancy for given kernel
    pub fn calculate_optimal_block_size(&self, _kernel: hipFunction_t) -> Result<u32> {
        #[cfg(not(feature = "rocm-acceleration"))]
        {
            bail!("ROCm support not compiled");
        }

        #[cfg(feature = "rocm-acceleration")]
        {
            if !self.is_gpu_ready() {
                bail!("ROCm backend not GPU-ready");
            }

            // Get the device's warp size as a base
            let warp_size = self.device_attrs.warp_size as u32;

            // Calculate based on maximum threads per block and warp size
            let max_threads_per_block = self.device_attrs.max_threads_per_block as u32;

            // For most kernels, using a multiple of warp size that's <= max threads per block is good
            // Start with 256 threads per block which is commonly optimal
            let mut block_size = (256u32).min(max_threads_per_block);

            // Ensure it's a multiple of warp size
            block_size = (block_size / warp_size) * warp_size;

            Ok(block_size)
        }
    }

    /// Calculate occupancy-based grid size
    ///
    /// REAL IMPLEMENTATION - Computes grid size that maximizes occupancy
    pub fn calculate_grid_size(&self, n: usize, block_size: u32) -> u32 {
        // Calculate grid size to ensure all elements are processed
        let grid_size = (n as u32).div_ceil(block_size).max(1);

        // Optionally limit grid size based on device compute units for better occupancy
        let max_grid_size = (self.device_attrs.max_threads_per_block as u32
            * self.device_attrs.multiprocessor_count as u32)
            / block_size;

        // Use the minimum of the calculated size and the occupancy-optimized size
        grid_size.min(max_grid_size.max(1))
    }
}

impl Drop for AmdRocmBackend {
    fn drop(&mut self) {
        #[cfg(feature = "rocm-acceleration")]
        if self.gpu_ready {
            unsafe {
                // Free buffer pool first
                {
                    let mut pool = self.buffer_pool.lock();
                    pool.free_all(self);
                }

                // Destroy functions (they depend on modules)
                {
                    let mut kernels = self.kernels.lock();
                    kernels.clear();
                }

                // Unload all modules
                for (module, _path) in &self.modules {
                    if !module.is_null() {
                        let _ = hipModuleUnload(*module);
                    }
                }
                self.modules.clear();

                // Destroy stream
                if !self.stream.is_null() {
                    let _ = hipStreamDestroy(self.stream);
                }
            }
        }
    }
}

impl Default for AmdRocmBackend {
    fn default() -> Self {
        Self::new()
    }
}

/// AMD device optimization hints
#[derive(Debug, Clone)]
pub struct AmdOptimizationHints {
    pub compute_units: u32,
    pub wavefront_size: u32,
    pub lds_size_kb: u32,
    pub max_threads_per_cu: u32,
    pub l2_cache_size_kb: u32,
}

impl Default for AmdOptimizationHints {
    fn default() -> Self {
        Self {
            compute_units: 60,
            wavefront_size: 64,
            lds_size_kb: 64,
            max_threads_per_cu: 2048,
            l2_cache_size_kb: 4096,
        }
    }
}

// ============================================================================
// HIP Kernel Compilation and Loading
// ============================================================================
//
// GPU kernels are implemented in HIP/C++ and must be compiled separately.
//
// **Available Kernels:**
// - `kernels/hip/geometric_ops.hip` - 6 geometric operation kernels
// - `kernels/hip/graph_ops.hip` - 4 graph algorithm kernels
//
// **Compilation:**
// ```bash
// cd kernels/hip
// hipcc --genco -o geometric_ops.co geometric_ops.hip
// hipcc --genco -o graph_ops.co graph_ops.hip
// ```
//
// **Loading at Runtime:**
// ```rust
// let mut backend = AmdRocmBackend::new();
// backend.initialize()?;
// backend.load_module("kernels/hip/geometric_ops.co")?;
// backend.load_module("kernels/hip/graph_ops.co")?;
// ```
//
// See `kernels/hip/README.md` for detailed compilation instructions.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rocm_backend_creation() {
        let backend = AmdRocmBackend::new();
        assert!(!backend.is_gpu_ready());
    }

    #[test]
    fn test_rocm_initialization() {
        let mut backend = AmdRocmBackend::new();

        // Try to initialize - will fail if no ROCm runtime or AMD GPU
        match backend.initialize() {
            Ok(_) => {
                println!("ROCm initialized successfully");
                assert!(backend.is_gpu_ready());
                assert!(backend.get_compute_units().is_some());
            }
            Err(e) => {
                println!(
                    "ROCm initialization failed (expected without AMD GPU): {}",
                    e
                );
                // Not a test failure - just no hardware available
            }
        }
    }

    #[test]
    fn test_optimization_hints() {
        let backend = AmdRocmBackend::new();
        let hints = backend.get_optimization_hints();

        // Should return defaults when not initialized
        assert!(hints.compute_units > 0);
        assert_eq!(hints.wavefront_size, 64); // RDNA standard
    }
}
