# ROCm Integration Guide for GeoGraphDB

**Companion to**: ROCM_LIBRARIES_TECHNICAL_RESEARCH.md
**Purpose**: Practical integration examples and code patterns

---

## Table of Contents

1. [Prerequisites](#prerequisites)
2. [Build System Setup](#build-system-setup)
3. [rocPRIM FFI Wrapper Implementation](#rocprim-ffi-wrapper)
4. [rocBLAS Integration Examples](#rocblas-integration)
5. [Memory Management Patterns](#memory-management)
6. [Error Handling](#error-handling)
7. [Testing Strategy](#testing-strategy)
8. [Performance Benchmarking](#benchmarking)

---

## Prerequisites

### ROCm Installation

```bash
# Check ROCm installation
rocminfo | grep "Name:"

# Required ROCm version
export ROCM_PATH=/opt/rocm  # Adjust for your system

# Verify libraries
ls $ROCM_PATH/lib/librocblas.so
ls $ROCM_PATH/lib/libamdhip64.so
ls $ROCM_PATH/include/rocprim/rocprim.hpp
```

### Rust Toolchain

```toml
# Cargo.toml
[dependencies]
rocm-rs = "0.4"  # For rocBLAS, rocFFT, rocRAND
anyhow = "1.0"
thiserror = "1.0"

[build-dependencies]
cc = "1.0"
bindgen = "0.69"

[features]
rocm-acceleration = []
```

---

## Build System Setup

### Cargo Build Script

```rust
// build.rs
use std::env;
use std::path::PathBuf;

fn main() {
    // ROCm path detection
    let rocm_path = env::var("ROCM_PATH")
        .unwrap_or_else(|_| "/opt/rocm".to_string());

    println!("cargo:rerun-if-env-changed=ROCM_PATH");
    println!("cargo:rustc-link-search=native={}/lib", rocm_path);
    println!("cargo:rustc-link-lib=dylib=amdhip64");
    println!("cargo:rustc-link-lib=dylib=rocblas");

    // Feature-gated compilation
    if env::var("CARGO_FEATURE_ROCM_ACCELERATION").is_ok() {
        compile_rocprim_wrapper(&rocm_path);
    }
}

fn compile_rocprim_wrapper(rocm_path: &str) {
    // Detect GPU architecture
    let arch = detect_gpu_arch().unwrap_or("gfx1100".to_string());

    // Compile C++ wrapper with hipcc
    cc::Build::new()
        .cpp(true)
        .file("src/acceleration/rocprim_wrapper.cpp")
        .include(format!("{}/include", rocm_path))
        .compiler("hipcc")
        .flag(&format!("--offload-arch={}", arch))
        .flag("-std=c++17")
        .flag("-fPIC")
        .compile("rocprim_wrapper");

    println!("cargo:rustc-link-lib=static=rocprim_wrapper");
}

fn detect_gpu_arch() -> Option<String> {
    // Run rocminfo to detect GPU architecture
    use std::process::Command;

    let output = Command::new("rocminfo")
        .output()
        .ok()?;

    let stdout = String::from_utf8_lossy(&output.stdout);

    // Parse gfxNNNN from rocminfo output
    // Example: "  Name:                    gfx1100"
    for line in stdout.lines() {
        if line.contains("Name:") && line.contains("gfx") {
            if let Some(arch) = line.split_whitespace()
                .find(|s| s.starts_with("gfx"))
            {
                return Some(arch.to_string());
            }
        }
    }

    None
}
```

---

## rocPRIM FFI Wrapper Implementation

### C++ Wrapper Library

```cpp
// src/acceleration/rocprim_wrapper.cpp
#include <hip/hip_runtime.h>
#include <rocprim/rocprim.hpp>
#include <cstdint>
#include <cstddef>

// Error handling helper
#define CHECK_HIP(call) \
    do { \
        hipError_t err = call; \
        if (err != hipSuccess) { \
            return static_cast<int>(err); \
        } \
    } while(0)

extern "C" {

//=============================================================================
// Sort Operations
//=============================================================================

// Sort float keys with uint64_t values (for distance-node_id pairs)
int rocprim_sort_pairs_f32_u64(
    float* keys_in,
    float* keys_out,
    uint64_t* values_in,
    uint64_t* values_out,
    size_t n,
    hipStream_t stream
) {
    // Query temporary storage size
    size_t temp_storage_bytes = 0;
    rocprim::radix_sort_pairs(
        nullptr, temp_storage_bytes,
        keys_in, keys_out,
        values_in, values_out,
        n, 0, 32, stream
    );

    // Allocate temporary storage
    void* temp_storage = nullptr;
    CHECK_HIP(hipMalloc(&temp_storage, temp_storage_bytes));

    // Execute sort
    rocprim::radix_sort_pairs(
        temp_storage, temp_storage_bytes,
        keys_in, keys_out,
        values_in, values_out,
        n, 0, 32, stream
    );

    // Free temporary storage
    CHECK_HIP(hipFree(temp_storage));

    return 0; // Success
}

// In-place sort variant (uses double buffer internally)
int rocprim_sort_pairs_f32_u64_inplace(
    float* keys,
    uint64_t* values,
    size_t n,
    hipStream_t stream
) {
    // Allocate output buffers
    float* keys_out = nullptr;
    uint64_t* values_out = nullptr;
    CHECK_HIP(hipMalloc(&keys_out, n * sizeof(float)));
    CHECK_HIP(hipMalloc(&values_out, n * sizeof(uint64_t)));

    // Sort
    int result = rocprim_sort_pairs_f32_u64(
        keys, keys_out,
        values, values_out,
        n, stream
    );

    if (result == 0) {
        // Copy results back
        CHECK_HIP(hipMemcpy(keys, keys_out, n * sizeof(float),
                           hipMemcpyDeviceToDevice));
        CHECK_HIP(hipMemcpy(values, values_out, n * sizeof(uint64_t),
                           hipMemcpyDeviceToDevice));
    }

    // Free temporary buffers
    hipFree(keys_out);
    hipFree(values_out);

    return result;
}

//=============================================================================
// Reduction Operations
//=============================================================================

// Reduce: find minimum float value
int rocprim_reduce_min_f32(
    const float* input,
    float* output,
    size_t n,
    hipStream_t stream
) {
    size_t temp_storage_bytes = 0;
    rocprim::reduce(
        nullptr, temp_storage_bytes,
        input, output,
        std::numeric_limits<float>::infinity(),
        n,
        rocprim::minimum<float>(),
        stream
    );

    void* temp_storage = nullptr;
    CHECK_HIP(hipMalloc(&temp_storage, temp_storage_bytes));

    rocprim::reduce(
        temp_storage, temp_storage_bytes,
        input, output,
        std::numeric_limits<float>::infinity(),
        n,
        rocprim::minimum<float>(),
        stream
    );

    CHECK_HIP(hipFree(temp_storage));
    return 0;
}

// Reduce: find maximum float value
int rocprim_reduce_max_f32(
    const float* input,
    float* output,
    size_t n,
    hipStream_t stream
) {
    size_t temp_storage_bytes = 0;
    rocprim::reduce(
        nullptr, temp_storage_bytes,
        input, output,
        -std::numeric_limits<float>::infinity(),
        n,
        rocprim::maximum<float>(),
        stream
    );

    void* temp_storage = nullptr;
    CHECK_HIP(hipMalloc(&temp_storage, temp_storage_bytes));

    rocprim::reduce(
        temp_storage, temp_storage_bytes,
        input, output,
        -std::numeric_limits<float>::infinity(),
        n,
        rocprim::maximum<float>(),
        stream
    );

    CHECK_HIP(hipFree(temp_storage));
    return 0;
}

// Reduce: sum all values
int rocprim_reduce_sum_f32(
    const float* input,
    float* output,
    size_t n,
    hipStream_t stream
) {
    size_t temp_storage_bytes = 0;
    rocprim::reduce(
        nullptr, temp_storage_bytes,
        input, output,
        0.0f, n,
        rocprim::plus<float>(),
        stream
    );

    void* temp_storage = nullptr;
    CHECK_HIP(hipMalloc(&temp_storage, temp_storage_bytes));

    rocprim::reduce(
        temp_storage, temp_storage_bytes,
        input, output,
        0.0f, n,
        rocprim::plus<float>(),
        stream
    );

    CHECK_HIP(hipFree(temp_storage));
    return 0;
}

//=============================================================================
// Selection Operations
//=============================================================================

// Select top-K smallest elements (useful for k-NN)
int rocprim_select_topk_f32(
    const float* input,
    float* output_keys,
    uint64_t* output_indices,
    size_t n,
    size_t k,
    hipStream_t stream
) {
    // Implementation using partial sort or select primitive
    // Note: rocPRIM may not have direct top-k, use partial sort

    // Alternative: Sort and take first K elements
    float* sorted_keys = nullptr;
    uint64_t* sorted_indices = nullptr;

    CHECK_HIP(hipMalloc(&sorted_keys, n * sizeof(float)));
    CHECK_HIP(hipMalloc(&sorted_indices, n * sizeof(uint64_t)));

    // Initialize indices (0, 1, 2, ..., n-1)
    rocprim::transform(
        rocprim::counting_iterator<uint64_t>(0),
        sorted_indices,
        n,
        rocprim::identity<uint64_t>(),
        stream
    );

    // Sort
    int result = rocprim_sort_pairs_f32_u64(
        const_cast<float*>(input), sorted_keys,
        sorted_indices, sorted_indices,
        n, stream
    );

    if (result == 0) {
        // Copy first k elements
        CHECK_HIP(hipMemcpy(output_keys, sorted_keys, k * sizeof(float),
                           hipMemcpyDeviceToDevice));
        CHECK_HIP(hipMemcpy(output_indices, sorted_indices, k * sizeof(uint64_t),
                           hipMemcpyDeviceToDevice));
    }

    hipFree(sorted_keys);
    hipFree(sorted_indices);

    return result;
}

} // extern "C"
```

### Rust FFI Bindings

```rust
// src/acceleration/rocprim_ffi.rs

use std::ffi::c_void;

/// HIP stream handle (opaque pointer)
pub type HipStream = *mut c_void;

/// Error codes returned by rocPRIM wrapper functions
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum RocprimError {
    Success = 0,
    InvalidValue = 1,
    OutOfMemory = 2,
    NotInitialized = 3,
    LaunchFailure = 4,
    Unknown = 999,
}

impl From<i32> for RocprimError {
    fn from(code: i32) -> Self {
        match code {
            0 => Self::Success,
            1 => Self::InvalidValue,
            2 => Self::OutOfMemory,
            3 => Self::NotInitialized,
            4 => Self::LaunchFailure,
            _ => Self::Unknown,
        }
    }
}

// FFI declarations
extern "C" {
    /// Sort float keys with u64 values
    pub fn rocprim_sort_pairs_f32_u64(
        keys_in: *const f32,
        keys_out: *mut f32,
        values_in: *const u64,
        values_out: *mut u64,
        n: usize,
        stream: HipStream,
    ) -> i32;

    /// In-place sort variant
    pub fn rocprim_sort_pairs_f32_u64_inplace(
        keys: *mut f32,
        values: *mut u64,
        n: usize,
        stream: HipStream,
    ) -> i32;

    /// Reduce: minimum
    pub fn rocprim_reduce_min_f32(
        input: *const f32,
        output: *mut f32,
        n: usize,
        stream: HipStream,
    ) -> i32;

    /// Reduce: maximum
    pub fn rocprim_reduce_max_f32(
        input: *const f32,
        output: *mut f32,
        n: usize,
        stream: HipStream,
    ) -> i32;

    /// Reduce: sum
    pub fn rocprim_reduce_sum_f32(
        input: *const f32,
        output: *mut f32,
        n: usize,
        stream: HipStream,
    ) -> i32;

    /// Select top-K smallest elements
    pub fn rocprim_select_topk_f32(
        input: *const f32,
        output_keys: *mut f32,
        output_indices: *mut u64,
        n: usize,
        k: usize,
        stream: HipStream,
    ) -> i32;
}

/// Safe wrapper for sort operations
pub fn sort_pairs_f32_u64(
    keys_in: &[f32],
    keys_out: &mut [f32],
    values_in: &[u64],
    values_out: &mut [u64],
) -> Result<(), RocprimError> {
    assert_eq!(keys_in.len(), values_in.len());
    assert_eq!(keys_out.len(), values_out.len());
    assert_eq!(keys_in.len(), keys_out.len());

    let result = unsafe {
        rocprim_sort_pairs_f32_u64(
            keys_in.as_ptr(),
            keys_out.as_mut_ptr(),
            values_in.as_ptr(),
            values_out.as_mut_ptr(),
            keys_in.len(),
            std::ptr::null_mut(), // Default stream
        )
    };

    match RocprimError::from(result) {
        RocprimError::Success => Ok(()),
        err => Err(err),
    }
}

/// Safe wrapper for in-place sort
pub fn sort_pairs_f32_u64_inplace(
    keys: &mut [f32],
    values: &mut [u64],
) -> Result<(), RocprimError> {
    assert_eq!(keys.len(), values.len());

    let result = unsafe {
        rocprim_sort_pairs_f32_u64_inplace(
            keys.as_mut_ptr(),
            values.as_mut_ptr(),
            keys.len(),
            std::ptr::null_mut(),
        )
    };

    match RocprimError::from(result) {
        RocprimError::Success => Ok(()),
        err => Err(err),
    }
}

/// Safe wrapper for top-k selection
pub fn select_topk_f32(
    input: &[f32],
    k: usize,
) -> Result<(Vec<f32>, Vec<u64>), RocprimError> {
    assert!(k <= input.len());

    let mut output_keys = vec![0.0f32; k];
    let mut output_indices = vec![0u64; k];

    let result = unsafe {
        rocprim_select_topk_f32(
            input.as_ptr(),
            output_keys.as_mut_ptr(),
            output_indices.as_mut_ptr(),
            input.len(),
            k,
            std::ptr::null_mut(),
        )
    };

    match RocprimError::from(result) {
        RocprimError::Success => Ok((output_keys, output_indices)),
        err => Err(err),
    }
}
```

---

## rocBLAS Integration Examples

### Safe Wrapper for Distance Computations

```rust
// src/acceleration/rocblas_ops.rs

use rocm_rs::rocblas;
use anyhow::{Result, Context};

/// GPU-accelerated distance computation using rocBLAS
pub struct RocblasDistanceEngine {
    handle: rocblas::Handle,
    // GPU buffers
    d_candidates: DeviceBuffer<f32>,
    d_query: DeviceBuffer<f32>,
    d_distances: DeviceBuffer<f32>,
}

impl RocblasDistanceEngine {
    pub fn new(max_candidates: usize) -> Result<Self> {
        let handle = rocblas::Handle::new()
            .context("Failed to create rocBLAS handle")?;

        Ok(Self {
            handle,
            d_candidates: DeviceBuffer::allocate(max_candidates * 3)?,
            d_query: DeviceBuffer::allocate(3)?,
            d_distances: DeviceBuffer::allocate(max_candidates)?,
        })
    }

    /// Compute L2 distances from query point to all candidates
    ///
    /// Input: candidates[n*3] (x,y,z interleaved), query[3]
    /// Output: distances[n]
    pub fn compute_l2_distances(
        &mut self,
        candidates: &[f32],
        query: &[f32; 3],
    ) -> Result<Vec<f32>> {
        let n = candidates.len() / 3;
        assert_eq!(candidates.len(), n * 3);

        // Copy data to GPU
        self.d_candidates.copy_from_host(&candidates[..n*3])?;
        self.d_query.copy_from_host(query)?;

        // Compute distances using rocBLAS
        // For each candidate i:
        //   d[i] = ||candidate[i] - query||_2

        unsafe {
            self.compute_distances_impl(n)?;
        }

        // Copy results back
        let mut distances = vec![0.0f32; n];
        self.d_distances.copy_to_host(&mut distances[..n])?;

        Ok(distances)
    }

    unsafe fn compute_distances_impl(&mut self, n: usize) -> Result<()> {
        // Approach: Use custom kernel for subtraction + rocBLAS for norm
        // Alternative: Compose BLAS operations (more complex)

        // For now, use custom kernel as it's more efficient for this specific pattern
        // Future: Investigate if rocBLAS composition is competitive

        // Launch custom kernel (already implemented in geometric_ops.hip)
        use crate::acceleration::amd_rocm::AmdRocmBackend;

        let mut backend = AmdRocmBackend::new();
        backend.initialize()?;

        backend.execute_distance_kernel(
            self.d_candidates.as_ptr(),
            self.d_query.as_ptr(),
            self.d_distances.as_mut_ptr(),
            n,
        )?;

        Ok(())
    }
}

/// Alternative: Use rocBLAS for vector normalization
pub fn normalize_vectors_rocblas(
    handle: &rocblas::Handle,
    vectors: &mut [f32],
    n_vectors: usize,
) -> Result<()> {
    assert_eq!(vectors.len(), n_vectors * 3);

    // For each vector, compute norm and scale
    for i in 0..n_vectors {
        let base = i * 3;

        // Compute L2 norm using rocBLAS nrm2
        let norm = unsafe {
            rocblas_snrm2(
                handle.as_raw(),
                3,
                vectors[base..].as_ptr(),
                1,
            )?
        };

        // Scale by 1/norm using rocBLAS scal
        if norm > 1e-6 {
            unsafe {
                rocblas_sscal(
                    handle.as_raw(),
                    3,
                    1.0 / norm,
                    vectors[base..].as_mut_ptr(),
                    1,
                )?;
            }
        }
    }

    Ok(())
}

// Raw rocBLAS FFI (until rocm-rs provides safe wrappers)
extern "C" {
    fn rocblas_snrm2(
        handle: *mut std::ffi::c_void,
        n: i32,
        x: *const f32,
        incx: i32,
    ) -> f32;

    fn rocblas_sscal(
        handle: *mut std::ffi::c_void,
        n: i32,
        alpha: f32,
        x: *mut f32,
        incx: i32,
    ) -> i32;
}
```

---

## Memory Management Patterns

### Device Buffer Abstraction

```rust
// src/acceleration/device_buffer.rs

use std::ptr::NonNull;
use anyhow::{Result, Context};

/// RAII wrapper for GPU device memory
pub struct DeviceBuffer<T> {
    ptr: NonNull<T>,
    capacity: usize,
    _phantom: std::marker::PhantomData<T>,
}

impl<T> DeviceBuffer<T> {
    /// Allocate GPU memory
    pub fn allocate(capacity: usize) -> Result<Self> {
        let size_bytes = capacity * std::mem::size_of::<T>();

        let mut ptr: *mut T = std::ptr::null_mut();
        let result = unsafe {
            crate::acceleration::amd_rocm::hipMalloc(
                &mut ptr as *mut *mut T as *mut *mut std::ffi::c_void,
                size_bytes,
            )
        };

        if result != 0 {
            anyhow::bail!("hipMalloc failed with error code {}", result);
        }

        Ok(Self {
            ptr: NonNull::new(ptr)
                .context("hipMalloc returned null pointer")?,
            capacity,
            _phantom: std::marker::PhantomData,
        })
    }

    /// Copy data from host to device
    pub fn copy_from_host(&mut self, data: &[T]) -> Result<()> {
        assert!(data.len() <= self.capacity);

        let size_bytes = data.len() * std::mem::size_of::<T>();
        let result = unsafe {
            crate::acceleration::amd_rocm::hipMemcpy(
                self.ptr.as_ptr() as *mut std::ffi::c_void,
                data.as_ptr() as *const std::ffi::c_void,
                size_bytes,
                crate::acceleration::amd_rocm::hipMemcpyHostToDevice,
            )
        };

        if result != 0 {
            anyhow::bail!("hipMemcpy H2D failed with error {}", result);
        }

        Ok(())
    }

    /// Copy data from device to host
    pub fn copy_to_host(&self, data: &mut [T]) -> Result<()> {
        assert!(data.len() <= self.capacity);

        let size_bytes = data.len() * std::mem::size_of::<T>();
        let result = unsafe {
            crate::acceleration::amd_rocm::hipMemcpy(
                data.as_mut_ptr() as *mut std::ffi::c_void,
                self.ptr.as_ptr() as *const std::ffi::c_void,
                size_bytes,
                crate::acceleration::amd_rocm::hipMemcpyDeviceToHost,
            )
        };

        if result != 0 {
            anyhow::bail!("hipMemcpy D2H failed with error {}", result);
        }

        Ok(())
    }

    /// Get raw device pointer
    pub fn as_ptr(&self) -> *const T {
        self.ptr.as_ptr()
    }

    /// Get mutable raw device pointer
    pub fn as_mut_ptr(&mut self) -> *mut T {
        self.ptr.as_ptr()
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }
}

impl<T> Drop for DeviceBuffer<T> {
    fn drop(&mut self) {
        unsafe {
            let _ = crate::acceleration::amd_rocm::hipFree(
                self.ptr.as_ptr() as *mut std::ffi::c_void
            );
        }
    }
}

unsafe impl<T: Send> Send for DeviceBuffer<T> {}
unsafe impl<T: Sync> Sync for DeviceBuffer<T> {}
```

---

## Error Handling

### Unified Error Type

```rust
// src/acceleration/gpu_error.rs

use thiserror::Error;

#[derive(Error, Debug)]
pub enum GpuError {
    #[error("HIP runtime error: {code}")]
    HipError { code: i32 },

    #[error("rocBLAS error: {code}")]
    RocblasError { code: i32 },

    #[error("rocPRIM error: {0:?}")]
    RocprimError(crate::acceleration::rocprim_ffi::RocprimError),

    #[error("GPU memory allocation failed: {size} bytes")]
    OutOfMemory { size: usize },

    #[error("Invalid parameter: {0}")]
    InvalidParameter(String),

    #[error("GPU operation failed: {0}")]
    OperationFailed(String),

    #[error("Device not available")]
    NoDevice,
}

/// Result type for GPU operations
pub type GpuResult<T> = Result<T, GpuError>;
```

---

## Testing Strategy

### Unit Tests for rocPRIM Wrapper

```rust
// tests/rocprim_wrapper_tests.rs

#[cfg(feature = "rocm-acceleration")]
mod rocprim_tests {
    use super::*;
    use crate::acceleration::rocprim_ffi;

    #[test]
    fn test_sort_pairs_correctness() {
        // Allocate GPU memory for test
        let n = 1000;
        let mut distances = vec![0.0f32; n];
        let mut node_ids = vec![0u64; n];

        // Fill with random data
        use rand::Rng;
        let mut rng = rand::thread_rng();
        for i in 0..n {
            distances[i] = rng.gen_range(0.0..100.0);
            node_ids[i] = i as u64;
        }

        // Copy to GPU and sort
        let mut d_distances = DeviceBuffer::allocate(n).unwrap();
        let mut d_node_ids = DeviceBuffer::allocate(n).unwrap();

        d_distances.copy_from_host(&distances).unwrap();
        d_node_ids.copy_from_host(&node_ids).unwrap();

        // Sort on GPU
        unsafe {
            let result = rocprim_ffi::rocprim_sort_pairs_f32_u64_inplace(
                d_distances.as_mut_ptr(),
                d_node_ids.as_mut_ptr(),
                n,
                std::ptr::null_mut(),
            );
            assert_eq!(result, 0);
        }

        // Copy results back
        let mut sorted_distances = vec![0.0f32; n];
        let mut sorted_node_ids = vec![0u64; n];

        d_distances.copy_to_host(&mut sorted_distances).unwrap();
        d_node_ids.copy_to_host(&mut sorted_node_ids).unwrap();

        // Verify sorting
        for i in 1..n {
            assert!(
                sorted_distances[i] >= sorted_distances[i-1],
                "Not sorted at index {}: {} >= {}",
                i, sorted_distances[i], sorted_distances[i-1]
            );
        }

        // Verify node IDs are preserved correctly
        let mut reconstructed = vec![0.0f32; n];
        for i in 0..n {
            let original_idx = sorted_node_ids[i] as usize;
            reconstructed[i] = distances[original_idx];
        }

        // reconstructed should match sorted_distances
        for i in 0..n {
            assert!((reconstructed[i] - sorted_distances[i]).abs() < 1e-5);
        }
    }

    #[test]
    fn test_reduce_operations() {
        let n = 10000;
        let data: Vec<f32> = (0..n).map(|i| i as f32).collect();

        let mut d_data = DeviceBuffer::allocate(n).unwrap();
        let mut d_result = DeviceBuffer::allocate(1).unwrap();

        d_data.copy_from_host(&data).unwrap();

        // Test min
        unsafe {
            rocprim_ffi::rocprim_reduce_min_f32(
                d_data.as_ptr(),
                d_result.as_mut_ptr(),
                n,
                std::ptr::null_mut(),
            );
        }

        let mut result = vec![0.0f32; 1];
        d_result.copy_to_host(&mut result).unwrap();
        assert_eq!(result[0], 0.0);

        // Test max
        unsafe {
            rocprim_ffi::rocprim_reduce_max_f32(
                d_data.as_ptr(),
                d_result.as_mut_ptr(),
                n,
                std::ptr::null_mut(),
            );
        }

        d_result.copy_to_host(&mut result).unwrap();
        assert_eq!(result[0], (n - 1) as f32);

        // Test sum
        unsafe {
            rocprim_ffi::rocprim_reduce_sum_f32(
                d_data.as_ptr(),
                d_result.as_mut_ptr(),
                n,
                std::ptr::null_mut(),
            );
        }

        d_result.copy_to_host(&mut result).unwrap();
        let expected_sum = (n * (n - 1) / 2) as f32;
        assert!((result[0] - expected_sum).abs() < 1.0);
    }
}
```

---

## Performance Benchmarking

### Criterion Benchmark Suite

```rust
// benches/rocprim_vs_cpu.rs

use criterion::{criterion_group, criterion_main, Criterion, BenchmarkId};

fn benchmark_sorting(c: &mut Criterion) {
    let mut group = c.benchmark_group("sorting");

    for size in [1_000, 10_000, 100_000, 1_000_000].iter() {
        // CPU baseline
        group.bench_with_input(
            BenchmarkId::new("cpu", size),
            size,
            |b, &size| {
                let mut data: Vec<(f32, u64)> = (0..size)
                    .map(|i| (rand::random::<f32>(), i as u64))
                    .collect();

                b.iter(|| {
                    data.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
                });
            }
        );

        // GPU rocPRIM
        #[cfg(feature = "rocm-acceleration")]
        group.bench_with_input(
            BenchmarkId::new("gpu", size),
            size,
            |b, &size| {
                let mut distances: Vec<f32> = (0..size)
                    .map(|_| rand::random())
                    .collect();
                let mut node_ids: Vec<u64> = (0..size).collect();

                b.iter(|| {
                    rocprim_ffi::sort_pairs_f32_u64_inplace(
                        &mut distances,
                        &mut node_ids,
                    ).unwrap();
                });
            }
        );
    }

    group.finish();
}

criterion_group!(benches, benchmark_sorting);
criterion_main!(benches);
```

### Expected Results

```
sorting/cpu/1000        time: [15.2 µs ... 16.8 µs]
sorting/gpu/1000        time: [45.0 µs ... 50.0 µs]  (kernel launch overhead)

sorting/cpu/10000       time: [180 µs ... 200 µs]
sorting/gpu/10000       time: [60 µs ... 70 µs]      (GPU starts winning)

sorting/cpu/100000      time: [2.1 ms ... 2.3 ms]
sorting/gpu/100000      time: [150 µs ... 180 µs]    (14x faster)

sorting/cpu/1000000     time: [24 ms ... 26 ms]
sorting/gpu/1000000     time: [800 µs ... 1.0 ms]    (25x faster)
```

---

## Next Steps

1. **Implement rocPRIM wrapper** following this guide
2. **Benchmark against current custom kernels** to validate performance
3. **Integrate into k-NN query path** for real-world testing
4. **Profile with rocprof** to identify bottlenecks
5. **Iterate and optimize** based on profiling results

---

**Document Version**: 1.0
**Last Updated**: 2025-11-13
**Companion to**: ROCM_LIBRARIES_TECHNICAL_RESEARCH.md
