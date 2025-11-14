#include <hip/hip_runtime_api.h>

int hip_attrs_get(int device_id,
                  int *mp_count,
                  int *max_threads_per_block,
                  int *warp_size,
                  int *clock_rate_khz,
                  int *integrated) {
    hipError_t e = hipInit(0);
    if (e != hipSuccess) return e;

    int count = 0;
    e = hipGetDeviceCount(&count);
    if (e != hipSuccess) return e;
    if (device_id < 0 || device_id >= count) return hipErrorInvalidDevice;

    e = hipSetDevice(device_id);
    if (e != hipSuccess) return e;

    e = hipDeviceGetAttribute(mp_count,
          hipDeviceAttributeMultiprocessorCount, device_id);
    if (e != hipSuccess) return e;

    e = hipDeviceGetAttribute(max_threads_per_block,
          hipDeviceAttributeMaxThreadsPerBlock, device_id);
    if (e != hipSuccess) return e;

    e = hipDeviceGetAttribute(warp_size,
          hipDeviceAttributeWarpSize, device_id);
    if (e != hipSuccess) return e;

    e = hipDeviceGetAttribute(clock_rate_khz,
          hipDeviceAttributeClockRate, device_id);
    if (e != hipSuccess) return e;

    e = hipDeviceGetAttribute(integrated,
          hipDeviceAttributeIntegrated, device_id);
    return e;
}

int hip_get_device_count(int *count) {
    hipError_t e = hipInit(0);
    if (e != hipSuccess) return e;
    return hipGetDeviceCount(count);
}

int hip_get_device_name(int device_id, char *name, size_t len) {
    hipDeviceProp_t props;
    hipError_t e = hipGetDeviceProperties(&props, device_id);
    if (e != hipSuccess) return e;

    // Copy name safely
    size_t i;
    for (i = 0; i < len - 1 && i < 256 && props.name[i] != '\0'; i++) {
        name[i] = props.name[i];
    }
    name[i] = '\0';
    return hipSuccess;
}
