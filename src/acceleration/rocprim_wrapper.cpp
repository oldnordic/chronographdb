// src/acceleration/rocprim_wrapper.cpp
#include <hip/hip_runtime.h>
#include <rocprim/rocprim.hpp>

extern "C" {

// Ascending sort: f32 keys + u64 values
hipError_t rocprim_radix_sort_f32_u64(
    void* temp_storage,
    size_t* storage_size,
    float* keys_in,
    float* keys_out,
    uint64_t* values_in,
    uint64_t* values_out,
    size_t size
) {
    return static_cast<hipError_t>(rocprim::radix_sort_pairs(
        temp_storage, *storage_size,
        keys_in, keys_out,
        values_in, values_out,
        size
    ));
}

// Descending sort: f32 keys + u64 values
hipError_t rocprim_radix_sort_f32_u64_desc(
    void* temp_storage,
    size_t* storage_size,
    float* keys_in,
    float* keys_out,
    uint64_t* values_in,
    uint64_t* values_out,
    size_t size
) {
    return static_cast<hipError_t>(rocprim::radix_sort_pairs_desc(
        temp_storage, *storage_size,
        keys_in, keys_out,
        values_in, values_out,
        size
    ));
}

// Ascending sort: u32 keys + u64 values
hipError_t rocprim_radix_sort_u32_u64(
    void* temp_storage,
    size_t* storage_size,
    uint32_t* keys_in,
    uint32_t* keys_out,
    uint64_t* values_in,
    uint64_t* values_out,
    size_t size
) {
    return static_cast<hipError_t>(rocprim::radix_sort_pairs(
        temp_storage, *storage_size,
        keys_in, keys_out,
        values_in, values_out,
        size
    ));
}

// Descending sort: u32 keys + u64 values
hipError_t rocprim_radix_sort_u32_u64_desc(
    void* temp_storage,
    size_t* storage_size,
    uint32_t* keys_in,
    uint32_t* keys_out,
    uint64_t* values_in,
    uint64_t* values_out,
    size_t size
) {
    return static_cast<hipError_t>(rocprim::radix_sort_pairs_desc(
        temp_storage, *storage_size,
        keys_in, keys_out,
        values_in, values_out,
        size
    ));
}

}