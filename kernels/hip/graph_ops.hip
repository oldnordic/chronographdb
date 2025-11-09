/**
 * HIP Kernel: Graph Operations
 *
 * Real AMD GPU kernels for graph algorithms
 * Optimized for RDNA3 architecture
 *
 * Build: hipcc --genco -o graph_ops.co graph_ops.hip
 */

#include <hip/hip_runtime.h>

/**
 * Parallel BFS frontier expansion
 *
 * Uses CSR (Compressed Sparse Row) graph format:
 * - row_offsets[n+1]: start/end of each node's edges
 * - col_indices[m]: destination nodes
 * - frontier_in[n]: current frontier (1 = active, 0 = inactive)
 * - frontier_out[n]: next frontier
 * - distances[n]: distances from source
 */
extern "C" __global__ void bfs_expand_frontier(
    const unsigned int* __restrict__ row_offsets,
    const unsigned int* __restrict__ col_indices,
    const int* __restrict__ frontier_in,
    int* __restrict__ frontier_out,
    int* __restrict__ distances,
    int n,
    int current_distance
) {
    int node = blockIdx.x * blockDim.x + threadIdx.x;

    if (node < n && frontier_in[node] == 1) {
        // Node is in current frontier
        unsigned int start = row_offsets[node];
        unsigned int end = row_offsets[node + 1];

        // Explore all neighbors
        for (unsigned int i = start; i < end; i++) {
            unsigned int neighbor = col_indices[i];

            // If neighbor not visited, add to next frontier
            if (atomicCAS(&distances[neighbor], -1, current_distance + 1) == -1) {
                frontier_out[neighbor] = 1;
            }
        }
    }
}

/**
 * k-hop neighborhood discovery
 * Finds all nodes within k hops of source
 *
 * Input: source node, k hops, CSR graph
 * Output: visited[n] bitmap (1 = within k hops)
 */
extern "C" __global__ void k_hop_neighbors(
    const unsigned int* __restrict__ row_offsets,
    const unsigned int* __restrict__ col_indices,
    const int* __restrict__ frontier_current,
    int* __restrict__ frontier_next,
    int* __restrict__ visited,
    int n,
    int hop
) {
    int node = blockIdx.x * blockDim.x + threadIdx.x;

    if (node < n && frontier_current[node] == 1) {
        unsigned int start = row_offsets[node];
        unsigned int end = row_offsets[node + 1];

        for (unsigned int i = start; i < end; i++) {
            unsigned int neighbor = col_indices[i];

            // Mark as visited and add to next frontier if not yet visited
            if (atomicCAS(&visited[neighbor], 0, 1) == 0) {
                frontier_next[neighbor] = 1;
            }
        }
    }
}

/**
 * Parallel edge weight computation
 * Computes geometric weights based on spatial distance
 *
 * Input: node positions, edge list
 * Output: edge weights
 */
extern "C" __global__ void compute_edge_weights(
    const float* __restrict__ node_positions,  // n * 3 (x,y,z)
    const unsigned int* __restrict__ edge_src,  // m edges
    const unsigned int* __restrict__ edge_dst,  // m edges
    float* __restrict__ edge_weights,           // m weights
    int m
) {
    int edge_id = blockIdx.x * blockDim.x + threadIdx.x;

    if (edge_id < m) {
        unsigned int src = edge_src[edge_id];
        unsigned int dst = edge_dst[edge_id];

        const float* pos_src = node_positions + src * 3;
        const float* pos_dst = node_positions + dst * 3;

        float dx = pos_dst[0] - pos_src[0];
        float dy = pos_dst[1] - pos_src[1];
        float dz = pos_dst[2] - pos_src[2];

        edge_weights[edge_id] = sqrtf(dx * dx + dy * dy + dz * dz);
    }
}

/**
 * Parallel shortest path relaxation (Bellman-Ford style)
 * Updates distances based on edge relaxation
 *
 * Returns: 1 if any update occurred, 0 otherwise
 */
extern "C" __global__ void relax_edges(
    const unsigned int* __restrict__ edge_src,
    const unsigned int* __restrict__ edge_dst,
    const float* __restrict__ edge_weights,
    float* __restrict__ distances,
    int* __restrict__ updated,
    int m
) {
    int edge_id = blockIdx.x * blockDim.x + threadIdx.x;

    if (edge_id < m) {
        unsigned int src = edge_src[edge_id];
        unsigned int dst = edge_dst[edge_id];
        float weight = edge_weights[edge_id];

        float src_dist = distances[src];
        float dst_dist = distances[dst];

        if (src_dist < 1e30f) {  // Source is reachable
            float new_dist = src_dist + weight;

            if (new_dist < dst_dist) {
                atomicMin((int*)&distances[dst], __float_as_int(new_dist));
                *updated = 1;
            }
        }
    }
}
