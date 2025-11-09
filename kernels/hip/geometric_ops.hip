/**
 * HIP Kernel: Geometric Operations
 *
 * Real AMD GPU kernels for geometric computations
 * Compiled with hipcc to create binary modules
 *
 * Build: hipcc --genco -o geometric_ops.co geometric_ops.hip
 */

#include <hip/hip_runtime.h>
#include <hip/hip_math_constants.h>

/**
 * Compute square root of all elements
 * Optimized for AMD RDNA3 architecture (wavefront size 64)
 */
extern "C" __global__ void geometric_sqrt(float* data, int n) {
    int idx = blockIdx.x * blockDim.x + threadIdx.x;

    if (idx < n) {
        data[idx] = sqrtf(data[idx]);
    }
}

/**
 * Compute 3D distance between point pairs
 * Input: points_a[3*n], points_b[3*n] (x,y,z interleaved)
 * Output: distances[n]
 */
extern "C" __global__ void geometric_distance_3d(
    const float* __restrict__ points_a,
    const float* __restrict__ points_b,
    float* __restrict__ distances,
    int n
) {
    int idx = blockIdx.x * blockDim.x + threadIdx.x;

    if (idx < n) {
        int base = idx * 3;
        float dx = points_b[base + 0] - points_a[base + 0];
        float dy = points_b[base + 1] - points_a[base + 1];
        float dz = points_b[base + 2] - points_a[base + 2];

        distances[idx] = sqrtf(dx * dx + dy * dy + dz * dz);
    }
}

/**
 * Morton encoding (Z-order curve) for 3D coordinates
 * Optimized using bit interleaving
 *
 * Input: coords[3*n] (x,y,z normalized [0,1])
 * Output: morton_codes[n] (64-bit codes)
 * resolution: bits per dimension (21 max for 64-bit output)
 */
extern "C" __global__ void morton_encode_3d(
    const float* __restrict__ coords,
    unsigned long long* __restrict__ morton_codes,
    int n,
    int resolution
) {
    int idx = blockIdx.x * blockDim.x + threadIdx.x;

    if (idx < n) {
        int base = idx * 3;

        // Convert float [0,1] to integer coordinates
        unsigned int scale = (1u << resolution) - 1;
        unsigned int x = (unsigned int)(coords[base + 0] * scale);
        unsigned int y = (unsigned int)(coords[base + 1] * scale);
        unsigned int z = (unsigned int)(coords[base + 2] * scale);

        // Clamp to valid range
        x = min(x, scale);
        y = min(y, scale);
        z = min(z, scale);

        // Bit interleaving for Morton code
        unsigned long long code = 0;
        for (int i = 0; i < resolution; i++) {
            code |= ((unsigned long long)((x >> i) & 1)) << (3 * i);
            code |= ((unsigned long long)((y >> i) & 1)) << (3 * i + 1);
            code |= ((unsigned long long)((z >> i) & 1)) << (3 * i + 2);
        }

        morton_codes[idx] = code;
    }
}

/**
 * Parallel k-NN distance computation
 * Computes distances from query point to all candidates
 *
 * Input: query[3], candidates[3*n]
 * Output: distances[n]
 */
extern "C" __global__ void knn_distances(
    const float* __restrict__ query,
    const float* __restrict__ candidates,
    float* __restrict__ distances,
    int n
) {
    int idx = blockIdx.x * blockDim.x + threadIdx.x;

    if (idx < n) {
        int base = idx * 3;
        float dx = candidates[base + 0] - query[0];
        float dy = candidates[base + 1] - query[1];
        float dz = candidates[base + 2] - query[2];

        distances[idx] = sqrtf(dx * dx + dy * dy + dz * dz);
    }
}

/**
 * Vector normalization
 * Normalizes 3D vectors to unit length
 */
extern "C" __global__ void normalize_vectors_3d(
    float* vectors,
    int n
) {
    int idx = blockIdx.x * blockDim.x + threadIdx.x;

    if (idx < n) {
        int base = idx * 3;
        float x = vectors[base + 0];
        float y = vectors[base + 1];
        float z = vectors[base + 2];

        float length = sqrtf(x * x + y * y + z * z);

        if (length > 1e-6f) {
            vectors[base + 0] = x / length;
            vectors[base + 1] = y / length;
            vectors[base + 2] = z / length;
        }
    }
}

/**
 * Batch matrix-vector multiplication for transformations
 * Applies 4x4 transformation matrices to 3D points (homogeneous coords)
 */
extern "C" __global__ void transform_points_3d(
    const float* __restrict__ matrices,  // n * 16 (4x4 row-major)
    const float* __restrict__ points_in,  // n * 3
    float* __restrict__ points_out,       // n * 3
    int n
) {
    int idx = blockIdx.x * blockDim.x + threadIdx.x;

    if (idx < n) {
        const float* mat = matrices + idx * 16;
        const float* p_in = points_in + idx * 3;
        float* p_out = points_out + idx * 3;

        // Homogeneous coordinates (x, y, z, 1)
        float x = p_in[0];
        float y = p_in[1];
        float z = p_in[2];
        float w = 1.0f;

        // Matrix multiplication
        p_out[0] = mat[0]*x + mat[1]*y + mat[2]*z + mat[3]*w;
        p_out[1] = mat[4]*x + mat[5]*y + mat[6]*z + mat[7]*w;
        p_out[2] = mat[8]*x + mat[9]*y + mat[10]*z + mat[11]*w;
    }
}
