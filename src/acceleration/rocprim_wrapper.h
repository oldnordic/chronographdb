// src/acceleration/rocprim_wrapper.h
#ifndef ROCPRIM_WRAPPER_H
#define ROCPRIM_WRAPPER_H

#include <stddef.h>
#include <stdint.h>

// HIP error type (matches hip_runtime_api.h)
typedef enum {
    HIP_SUCCESS = 0,
    HIP_ERROR_INVALID_VALUE = 1,
    HIP_ERROR_OUT_OF_MEMORY = 2,
    HIP_ERROR_NOT_INITIALIZED = 3,
    HIP_ERROR_DEINITIALIZED = 4,
    HIP_ERROR_NO_DEVICE = 100,
    HIP_ERROR_INVALID_DEVICE = 101,
    HIP_ERROR_INVALID_DEVICE_POINTER = 17,
    HIP_ERROR_INVALID_MEMCPY_DIRECTION = 21,
    HIP_ERROR_LAUNCH_FAILED = 719,
    HIP_ERROR_LAUNCH_OUT_OF_RESOURCES = 701,
    HIP_ERROR_LAUNCH_TIMEOUT = 702,
    HIP_ERROR_LAUNCH_UNBOUND_DEVICE = 703,
    HIP_ERROR_NOT_READY = 600,
} hipError_t;

#ifdef __cplusplus
extern "C" {
#endif

// Ascending sort: f32 keys + u64 values
hipError_t rocprim_radix_sort_f32_u64(
    void* temp_storage,
    size_t* storage_size,
    float* keys_in,
    float* keys_out,
    uint64_t* values_in,
    uint64_t* values_out,
    size_t size
);

// Descending sort: f32 keys + u64 values
hipError_t rocprim_radix_sort_f32_u64_desc(
    void* temp_storage,
    size_t* storage_size,
    float* keys_in,
    float* keys_out,
    uint64_t* values_in,
    uint64_t* values_out,
    size_t size
);

// Ascending sort: u32 keys + u64 values
hipError_t rocprim_radix_sort_u32_u64(
    void* temp_storage,
    size_t* storage_size,
    uint32_t* keys_in,
    uint32_t* keys_out,
    uint64_t* values_in,
    uint64_t* values_out,
    size_t size
);

// Descending sort: u32 keys + u64 values
hipError_t rocprim_radix_sort_u32_u64_desc(
    void* temp_storage,
    size_t* storage_size,
    uint32_t* keys_in,
    uint32_t* keys_out,
    uint64_t* values_in,
    uint64_t* values_out,
    size_t size
);

#ifdef __cplusplus
}
#endif

#endif // ROCPRIM_WRAPPER_H