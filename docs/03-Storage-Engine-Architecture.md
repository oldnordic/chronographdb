# GeoGraphDB: Storage Engine Architecture

This document details the proposed storage engine for GeoGraphDB, designed for high-performance geometric and graph queries using memory-mapped files and a log-structured-merge (LSM) like write path.

## Data Model

The core data structures are designed to be simple, fixed-width, and easily memory-mapped.

```rust
// Node Record: Fixed-width struct for a single node
pub struct NodeRec {
    pub id: u64,
    pub pos: [f32; 3],        // 3D coordinates (unitless or domain-specific)
    pub prop_ptr: u64,        // Offset into a separate property store
    pub first_edge_idx: u64,  // Pointer into the edge file (CSR-style)
    pub edge_count: u32,
}

// Edge Record: Represents a directed edge
pub struct EdgeRec {
    pub dst: u64,             // Destination node ID
    pub weight: f32,          // Semantic edge weight
}
```

## File Layout

The database consists of several memory-mapped files:

- **`nodes.dat`**: A contiguous array of fixed-width `NodeRec` structs. This allows for `O(1)` access to any node by its index.
- **`edges.dat`**: A contiguous array of `EdgeRec` structs, organized in a Compressed Sparse Row (CSR) format. All edges for a given source node are stored together, pointed to by `first_edge_idx` in the corresponding `NodeRec`.
- **`props.col`**: A columnar property store. This could be a simple blob store or use more advanced techniques like dictionary encoding for efficiency.
- **`octree.idx`**: The memory-mapped representation of the Octree spatial index. Each cell in the tree stores an offset and length pointing to the nodes it contains within `nodes.dat`.
- **`wal.log`**: An append-only Write-Ahead Log for durability and crash recovery. All mutations are written here first.
- **`manifest.json`**: A small file containing metadata about the database state, such as version numbers, snapshot pointers, and checkpoint locations.

## Indices

- **Primary Index (Octree):** The Octree is the primary index for spatial queries. It partitions the 3D space and allows for rapid pruning of nodes outside a query's area of interest.
- **Secondary Index (Morton Codes):** Morton codes (Z-order curve) are used to assign a unique ID to each voxel (3D cell). This provides a 1D representation of the 3D space, enabling fast range scans by prefix, which is highly beneficial for cache-friendly traversals.
- **Optional Index (BVH):** A Bounding Volume Hierarchy (BVH) can be used as an alternative or supplement to the Octree, especially for graphs with highly irregular densities.

## Write Path & Concurrency (LSM-like)

The write path is inspired by Log-Structured Merge-Trees to handle dynamic updates efficiently.

1.  **Write:** All writes (node/edge insertions, updates, deletions) are first appended to the `wal.log` and then applied to in-memory delta structures (e.g., a skiplist or specialized radial bins).
2.  **MVCC:** Readers operate on an epoch-based snapshot of the main memory-mapped files and do not see the new writes until a compaction occurs. This provides Multi-Version Concurrency Control.
3.  **Minor Compaction:** The in-memory delta structures are periodically flushed and merged into a new, small, on-disk segment (a "delta-octree").
4.  **Major Compaction:** The main data files and the various segment files are periodically merged into a new set of primary `nodes.dat`, `edges.dat`, and `octree.idx` files. Once the merge is complete, the manifest is updated to point to the new files, and old, unreferenced snapshots are garbage collected.

## Caching & Data Placement

- **Voxel Cache:** A cache that stores hot Octree cells (voxels). The eviction policy is distance-aware, combining age and spatial distance from recent queries: `score = a * age + b * distance`.
- **Data Placement:** To improve prefetching and cache performance, nodes and pages are physically grouped on disk according to their Morton order. This ensures that spatially adjacent data is also physically adjacent, maximizing I/O efficiency.

## Core Query Operators

The storage engine exposes a set of low-level operators that higher-level query planners can use:

- `NEAR(x, y, z, R)`: Uses the Octree to return all nodes within a given radius.
- `TRAVERSE(src, k, R?)`: Performs a k-hop traversal, using the OAKN algorithm if a radius is provided.
- `PATH3D(src, dst, cost_mix)`: Finds the shortest path using the G3-A* algorithm.
- `KNN(x, y, z, k)`: Finds the k-nearest neighbors using the D3-kNN structure.
- `SUMMARIZE(m)`: Generates a graph summary using the SSRS-3D algorithm.
