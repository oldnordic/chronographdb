# rocPRIM and HIP API Reference for FFI Wrapper Implementation

**Source**: Official AMD ROCm Documentation
**Date**: 2025-11-13
**Purpose**: Exact API specifications for implementing rocPRIM C++ FFI wrapper

---

## Table of Contents

1. [rocPRIM radix_sort_pairs API](#rocprim-radix_sort_pairs-api)
2. [HIP Memory Management API](#hip-memory-management-api)
3. [HIP Error Codes](#hip-error-codes)
4. [Implementation Examples](#implementation-examples)

---

## rocPRIM radix_sort_pairs API

### Function Overview

**Purpose**: Performs device-wide radix sorting of key-value pairs with stable sorting semantics (preserves relative ordering of equivalent keys).

**Stability**: radix_sort_pairs is stable - it preserves the relative ordering of equivalent keys.

**Header**: `#include <rocprim/rocprim.hpp>`

**Namespace**: `rocprim::`

---

### Ascending Sort with Iterators

```cpp
template<class Config = default_config,
         class KeysInputIterator,
         class KeysOutputIterator,
         class ValuesInputIterator,
         class ValuesOutputIterator,
         class Size>
hipError_t rocprim::radix_sort_pairs(
    void* temporary_storage,
    size_t& storage_size,
    KeysInputIterator keys_input,
    KeysOutputIterator keys_output,
    ValuesInputIterator values_input,
    ValuesOutputIterator values_output,
    Size size,
    unsigned int begin_bit = 0,
    unsigned int end_bit = 8 * sizeof(Key),
    hipStream_t stream = 0,
    bool debug_synchronous = false
)
```

---

### Descending Sort with Iterators

```cpp
template<class Config = default_config,
         class KeysInputIterator,
         class KeysOutputIterator,
         class ValuesInputIterator,
         class ValuesOutputIterator,
         class Size>
hipError_t rocprim::radix_sort_pairs_desc(
    void* temporary_storage,
    size_t& storage_size,
    KeysInputIterator keys_input,
    KeysOutputIterator keys_output,
    ValuesInputIterator values_input,
    ValuesOutputIterator values_output,
    Size size,
    unsigned int begin_bit = 0,
    unsigned int end_bit = 8 * sizeof(Key),
    hipStream_t stream = 0,
    bool debug_synchronous = false
)
```

---

### Double-Buffer Variant (Ascending)

```cpp
template<class Config = default_config, class Key, class Value, class Size>
hipError_t rocprim::radix_sort_pairs(
    void* temporary_storage,
    size_t& storage_size,
    double_buffer<Key>& keys,
    double_buffer<Value>& values,
    Size size,
    unsigned int begin_bit = 0,
    unsigned int end_bit = 8 * sizeof(Key),
    hipStream_t stream = 0,
    bool debug_synchronous = false
)
```

---

### Template Parameters

| Parameter | Description |
|-----------|-------------|
| **Config** | Optional configuration type (default: `default_config` or `radix_sort_config`) |
| **KeysInputIterator** | Random-access iterator type for input keys |
| **KeysOutputIterator** | Random-access iterator type for output keys |
| **ValuesInputIterator** | Random-access iterator type for input values |
| **ValuesOutputIterator** | Random-access iterator type for output values |
| **Size** | Integral type representing problem size |
| **Key** | Key type (auto-deduced from iterator) |
| **Value** | Value type (auto-deduced from iterator) |

---

### Function Parameters

| Parameter | Type | Direction | Description |
|-----------|------|-----------|-------------|
| **temporary_storage** | `void*` | in | Device-accessible temporary storage. **If nullptr, returns required size** |
| **storage_size** | `size_t&` | in/out | Reference to storage size in bytes. Updated with required size on nullptr input |
| **keys_input** | `KeysInputIterator` | in | Pointer to first input key element |
| **keys_output** | `KeysOutputIterator` | out | Pointer to first output key element |
| **values_input** | `ValuesInputIterator` | in | Pointer to first input value element |
| **values_output** | `ValuesOutputIterator` | out | Pointer to first output value element |
| **size** | `Size` | in | Number of elements in input/output ranges |
| **begin_bit** | `unsigned int` | in | [Optional] Starting bit index for sorting (default: 0) |
| **end_bit** | `unsigned int` | in | [Optional] Past-the-end bit index (default: 8 * sizeof(Key)) |
| **stream** | `hipStream_t` | in | [Optional] HIP stream for async execution (default: 0 = default stream) |
| **debug_synchronous** | `bool` | in | [Optional] Enable synchronous debugging (default: false) |

---

### Return Value

Returns `hipError_t` status code:
- **`hipSuccess` (0)**: Operation completed successfully
- **Other codes**: HIP runtime error (see [HIP Error Codes](#hip-error-codes))

---

### Key Usage Notes

1. **Two-Phase Allocation Pattern**:
   ```cpp
   // Phase 1: Query required temp storage size
   size_t temp_storage_bytes = 0;
   rocprim::radix_sort_pairs(
       nullptr,                    // nullptr signals size query
       temp_storage_bytes,         // Output: required size
       keys_in, keys_out,
       values_in, values_out,
       size
   );

   // Phase 2: Allocate temp storage and execute sort
   void* d_temp_storage;
   hipMalloc(&d_temp_storage, temp_storage_bytes);
   rocprim::radix_sort_pairs(
       d_temp_storage,             // Actual storage
       temp_storage_bytes,         // Required size
       keys_in, keys_out,
       values_in, values_out,
       size
   );
   ```

2. **Stability Guarantee**: Equivalent keys maintain their relative ordering from input.

3. **In-Place Sorting Not Supported**: Requires separate input/output buffers.

4. **Bit Range Optimization**: Sorting fewer bits (`begin_bit` to `end_bit`) improves performance for keys with known ranges.

---

## HIP Memory Management API

**Header**: `#include <hip/hip_runtime.h>`

---

### hipMalloc()

**Purpose**: Allocates memory on the default accelerator (GPU device).

**Signature**:
```c
hipError_t hipMalloc(void** ptr, size_t size)
```

**Parameters**:
- `ptr` (output): Pointer to the allocated memory location
- `size` (input): Requested memory size in bytes

**Return Values**:
- `hipSuccess`: Memory allocation completed successfully
- `hipErrorOutOfMemory`: Insufficient device memory available
- `hipErrorInvalidValue`: Invalid parameters (null pointer or bad context)

**Special Cases**:
- If `size == 0`: No memory allocated, `*ptr` returns nullptr, function returns `hipSuccess`

**Example**:
```c
float* d_data;
hipError_t err = hipMalloc((void**)&d_data, 1024 * sizeof(float));
if (err != hipSuccess) {
    // Handle allocation failure
}
```

---

### hipMemcpy()

**Purpose**: Transfers data between host and device memory.

**Signature**:
```c
hipError_t hipMemcpy(
    void* dst,
    const void* src,
    size_t sizeBytes,
    hipMemcpyKind kind
)
```

**Parameters**:
- `dst`: Destination memory pointer
- `src`: Source memory pointer
- `sizeBytes`: Number of bytes to copy
- `kind`: Direction of transfer (see `hipMemcpyKind` enum below)

**Return Values**:
- `hipSuccess`: Copy operation completed
- `hipErrorInvalidValue`: Invalid memory copy direction
- `hipErrorInvalidDevicePointer`: Invalid device pointer
- `hipErrorInvalidMemcpyDirection`: Unsupported transfer direction

**Key Notes**:
- **Synchronous operation**: Blocks until transfer completes
- **No overlap allowed**: `src` and `dst` must not overlap
- **Current device**: Copy performed by device set via `hipSetDevice()`

**Example**:
```c
// Copy from host to device
float h_data[1024];
float* d_data;
hipMalloc((void**)&d_data, 1024 * sizeof(float));
hipMemcpy(d_data, h_data, 1024 * sizeof(float), hipMemcpyHostToDevice);

// Copy from device to host
hipMemcpy(h_data, d_data, 1024 * sizeof(float), hipMemcpyDeviceToHost);
```

---

### hipMemcpyKind Enum

Specifies the direction of memory transfers:

```c
typedef enum {
    hipMemcpyHostToHost = 0,      // Host to Host
    hipMemcpyHostToDevice = 1,    // Host to Device (most common)
    hipMemcpyDeviceToHost = 2,    // Device to Host (most common)
    hipMemcpyDeviceToDevice = 3,  // Device to Device
    hipMemcpyDefault = 4          // Runtime determines direction
} hipMemcpyKind;
```

---

### hipFree()

**Purpose**: Deallocates GPU memory previously allocated via `hipMalloc()`.

**Signature**:
```c
hipError_t hipFree(void* ptr)
```

**Parameters**:
- `ptr` (input): Pointer to memory to be freed

**Return Values**:
- `hipSuccess`: Memory freed successfully
- `hipErrorInvalidDevicePointer`: Invalid pointer (including host pointers from `hipHostMalloc`)

**Key Notes**:
- **Implicit synchronization**: Performs `hipDeviceSynchronize()` before freeing
- **nullptr safe**: If `ptr == nullptr`, runtime initializes and returns `hipSuccess`
- **Cannot free host memory**: Use `hipHostFree()` for pinned host allocations

**Example**:
```c
hipFree(d_data);
d_data = nullptr;  // Good practice
```

---

## HIP Error Codes

### hipError_t Enum

Common error codes encountered in memory and compute operations:

| Error Code | Value | Description |
|------------|-------|-------------|
| `hipSuccess` | 0 | Successful completion |
| `hipErrorOutOfMemory` | 2 | Insufficient memory available |
| `hipErrorNotInitialized` | 3 | HIP runtime not properly initialized |
| `hipErrorInvalidValue` | 1 | Invalid parameter provided |
| `hipErrorInvalidDevice` | 101 | Invalid device ordinal |
| `hipErrorInvalidDevicePointer` | 17 | Invalid device pointer reference |
| `hipErrorInvalidMemcpyDirection` | 21 | Unsupported copy direction |
| `hipErrorMemoryAllocation` | 2 | Memory allocation failed |
| `hipErrorInitializationError` | 3 | Initialization error |
| `hipErrorLaunchFailure` | 719 | Unspecified launch failure |
| `hipErrorLaunchOutOfResources` | 701 | Too many resources requested |

### Error Handling Pattern

```c
hipError_t err = hipMalloc(&ptr, size);
if (err != hipSuccess) {
    const char* error_name = hipGetErrorName(err);
    const char* error_string = hipGetErrorString(err);
    fprintf(stderr, "HIP Error: %s (%s)\n", error_name, error_string);
    return err;
}
```

---

## Implementation Examples

### Example 1: Basic rocPRIM Wrapper for f32 Keys + u64 Values

```cpp
// rocprim_wrapper.cpp
#include <hip/hip_runtime.h>
#include <rocprim/rocprim.hpp>

extern "C" {

// Sort f32 keys with u64 values (ascending)
hipError_t rocprim_radix_sort_f32_u64(
    void* temp_storage,
    size_t* storage_size,
    const float* keys_in,
    float* keys_out,
    const uint64_t* values_in,
    uint64_t* values_out,
    size_t size
) {
    return rocprim::radix_sort_pairs(
        temp_storage,
        *storage_size,
        keys_in,
        keys_out,
        values_in,
        values_out,
        size
    );
}

// Sort f32 keys with u64 values (descending)
hipError_t rocprim_radix_sort_f32_u64_desc(
    void* temp_storage,
    size_t* storage_size,
    const float* keys_in,
    float* keys_out,
    const uint64_t* values_in,
    uint64_t* values_out,
    size_t size
) {
    return rocprim::radix_sort_pairs_desc(
        temp_storage,
        *storage_size,
        keys_in,
        keys_out,
        values_in,
        values_out,
        size
    );
}

} // extern "C"
```

---

### Example 2: Complete End-to-End Usage

```cpp
#include <hip/hip_runtime.h>
#include <rocprim/rocprim.hpp>
#include <vector>
#include <iostream>

int main() {
    const size_t N = 10000;

    // Host data
    std::vector<float> h_keys(N);
    std::vector<uint64_t> h_values(N);

    // Initialize with random data
    for (size_t i = 0; i < N; i++) {
        h_keys[i] = static_cast<float>(rand()) / RAND_MAX;
        h_values[i] = i;
    }

    // Allocate device memory
    float *d_keys_in, *d_keys_out;
    uint64_t *d_values_in, *d_values_out;

    hipMalloc(&d_keys_in, N * sizeof(float));
    hipMalloc(&d_keys_out, N * sizeof(float));
    hipMalloc(&d_values_in, N * sizeof(uint64_t));
    hipMalloc(&d_values_out, N * sizeof(uint64_t));

    // Copy to device
    hipMemcpy(d_keys_in, h_keys.data(), N * sizeof(float), hipMemcpyHostToDevice);
    hipMemcpy(d_values_in, h_values.data(), N * sizeof(uint64_t), hipMemcpyHostToDevice);

    // Phase 1: Get temp storage size
    void* d_temp_storage = nullptr;
    size_t temp_storage_bytes = 0;

    rocprim::radix_sort_pairs(
        d_temp_storage, temp_storage_bytes,
        d_keys_in, d_keys_out,
        d_values_in, d_values_out,
        N
    );

    // Allocate temp storage
    hipMalloc(&d_temp_storage, temp_storage_bytes);

    // Phase 2: Execute sort
    rocprim::radix_sort_pairs(
        d_temp_storage, temp_storage_bytes,
        d_keys_in, d_keys_out,
        d_values_in, d_values_out,
        N
    );

    // Copy results back
    hipMemcpy(h_keys.data(), d_keys_out, N * sizeof(float), hipMemcpyDeviceToHost);
    hipMemcpy(h_values.data(), d_values_out, N * sizeof(uint64_t), hipMemcpyDeviceToHost);

    // Verify sorting
    for (size_t i = 1; i < N; i++) {
        if (h_keys[i] < h_keys[i-1]) {
            std::cerr << "Sort failed at index " << i << std::endl;
            return 1;
        }
    }

    std::cout << "Sort successful!" << std::endl;

    // Cleanup
    hipFree(d_keys_in);
    hipFree(d_keys_out);
    hipFree(d_values_in);
    hipFree(d_values_out);
    hipFree(d_temp_storage);

    return 0;
}
```

---

### Example 3: C Header for Rust FFI

```c
// rocprim_wrapper.h
#ifndef ROCPRIM_WRAPPER_H
#define ROCPRIM_WRAPPER_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// HIP error type (matches hip_runtime_api.h)
typedef enum {
    hipSuccess = 0,
    hipErrorOutOfMemory = 2,
    hipErrorInvalidValue = 1,
    hipErrorInvalidDevicePointer = 17,
    // ... additional error codes as needed
} hipError_t;

// Ascending sort: f32 keys + u64 values
hipError_t rocprim_radix_sort_f32_u64(
    void* temp_storage,
    size_t* storage_size,
    const float* keys_in,
    float* keys_out,
    const uint64_t* values_in,
    uint64_t* values_out,
    size_t size
);

// Descending sort: f32 keys + u64 values
hipError_t rocprim_radix_sort_f32_u64_desc(
    void* temp_storage,
    size_t* storage_size,
    const float* keys_in,
    float* keys_out,
    const uint64_t* values_in,
    uint64_t* values_out,
    size_t size
);

#ifdef __cplusplus
}
#endif

#endif // ROCPRIM_WRAPPER_H
```

---

## References

- **rocPRIM Documentation**: https://rocm.docs.amd.com/projects/rocPRIM/en/latest/device_ops/sort.html
- **HIP API Reference**: https://rocm.docs.amd.com/projects/HIP/en/latest/doxygen/html/group___memory.html
- **rocPRIM GitHub**: https://github.com/ROCm/rocPRIM
- **HIP Programming Guide**: https://rocm.docs.amd.com/projects/HIP/en/latest/

---

**Document Version**: 1.0
**Last Updated**: 2025-11-13
**Verified Against**: ROCm 6.3.3+, rocPRIM 3.4.0+
**Status**: Production-Ready Reference
