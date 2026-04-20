# GeoMetriDB Algorithms

This document inventories algorithms actually implemented in GeoMetriDB.

## Pathfinding Algorithms

### G3-A* (Geometric-Graph A*)

**Location:** `src/lib.rs` (public function)

**Purpose:** Pathfinding that balances graph connectivity and geometric distance.

**Parameters:**
- `store: &Store` - Database handle
- `start: u64` - Start node ID
- `goal: u64` - Goal node ID
- `lambda: Lambda` - Weight between edge cost and geometric cost
- `heuristic_weight: f32` - A* heuristic weight (1.0 = optimal)

**Cost Function:**
```
cost = lambda.edge * edge_weight + lambda.geo * geometric_distance
```

**Status:** Implemented, used in examples and tests.

**Complexity:** Standard A* complexity, depends on heuristic quality.

### VFBFS (Voxel-Frontier BFS)

**Location:** `src/lib.rs` (public function)

**Purpose:** Breadth-first traversal with voxel-aware frontier expansion.

**Parameters:**
- `store: &Store` - Database handle
- `start_idx: usize` - Start node index

**Returns:** Vector of visited node IDs in BFS order.

**Status:** Implemented.

## Graph Analysis Structures

### BetweennessCentrality

**Location:** `src/graph_algorithms.rs`

**Purpose:** Compute betweenness centrality for nodes.

**Status:** Structure exists; verify implementation completeness in source.

### ConnectedComponents

**Location:** `src/graph_algorithms.rs`

**Purpose:** Detect connected components in the graph.

**Output:** `ComponentInfo` with extent and node count per component.

**Status:** Structure exists; verify implementation completeness.

### ArticulationPoints

**Location:** `src/graph_algorithms.rs`

**Purpose:** Find articulation points (critical nodes whose removal disconnects the graph).

**Status:** Structure exists.

### GraphCentrality

**Location:** `src/graph_algorithms.rs`

**Purpose:** Compute various centrality metrics.

**Output:** `CentralityScores` with different centrality measures.

**Status:** Structure exists.

## Path Planning Structures

### MultiTargetPathPlanner

**Location:** `src/graph_algorithms.rs`

**Purpose:** Plan paths to multiple targets efficiently.

**Methods:**
- `find_waypoint_sequence()` - Order waypoints optimally
- `find_nearest_target()` - Find closest reachable target

**Status:** Structure exists; used in swarm simulations.

### ConstrainedAStar

**Location:** `src/graph_algorithms.rs`

**Purpose:** A* with obstacle and constraint awareness.

**Constraints:**
- `Obstacle` regions to avoid
- Path constraints (max length, etc.)

**Status:** Structure exists.

## Neighbor Search

### KnnGraph

**Location:** `src/graph_algorithms.rs`

**Purpose:** k-Nearest Neighbor operations on the graph.

**Output:** `KnnNeighbor` with distance and connectivity info.

**Status:** Structure exists.

### OAKN (Octree-Accelerated k-Nearest Neighbor)

**Note:** Mentioned in CLI help text. Verify if distinct from KnnGraph or if this is the implementation name.

**Status:** Verify in source.

## Spatial Indexing

### Octree

**Location:** `src/spatial/octree.rs`

**Purpose:** 3D spatial indexing for efficient range and radius queries.

**Operations:**
- `insert(point)` - Add point to octree
- `query_radius(center, radius)` - Find points within radius
- `query_range(min, max)` - Find points in bounding box

**Pruning:** 80-95% octant rejection for spatially-constrained queries (claimed in docs, verify in benchmarks).

**Status:** Implemented and used for spatial queries.

### SSRS-3D (Spatial-Submodular Representative Sets)

**Note:** Mentioned in CLI help. Verify implementation status.

**Location:** Check `src/graph_algorithms.rs` for `SSRS3DParams` and `SSRS3DResult`.

**Status:** Structures exist; verify algorithm implementation.

## Query Algorithms

### Temporal Query Engine

**Location:** `src/engine/temporal/`

**Purpose:** Query nodes/edges by temporal range.

**Operations:**
- Range queries: `query_window(epoch_range)`
- Point queries: `query_at(epoch)`

**Status:** Implemented, uses LSTS slices for O(log N) queries.

### Spatiotemporal Query

**Location:** `Store::query_nodes_temporal_spatial()`

**Purpose:** Combined spatial + temporal queries.

**Implementation:** Temporal filter first, then spatial filter.

**Status:** Implemented.

## Minecraft-Style Block/Chunk Partitioning

### Chunk Model

**Location:** `src/spatial/chunk.rs`

**Purpose:** Fixed-size 3D spatial partitioning for locality-aware data organization.

**Chunk Definition:**
- A chunk is a cubic partition of 3D space with configurable size (default: 64 units)
- Chunk identity: `(cx, cy, cz)` integer coordinates
- Assignment: `chunk = floor(position / chunk_size)` for each axis

**Example:**
```
Position (32, 32, 32) → Chunk (0, 0, 0)
Position (64, 0, 0)   → Chunk (1, 0, 0)
Position (-1, 0, 0)   → Chunk (-1, 0, 0)  // Negative coordinates handled correctly
```

**Core Types:**
- `ChunkId` - Integer 3-tuple (x, y, z) identifying a chunk
- `ChunkBounds` - Axis-aligned bounding box for a chunk
- `ChunkIndex` - HashMap-based index of nodes by chunk
- `ChunkConfig` - Configuration (chunk size)

**Key Functions:**
- `chunk_for_point(x, y, z, size) -> ChunkId` - Map position to chunk
- `chunk_for_node(node, size) -> ChunkId` - Map node to chunk
- `ChunkId::neighbors() -> [ChunkId; 26]` - Get 26 neighboring chunks (3×3×3 minus center)

**ChunkIndex Operations:**
- `insert(node)` - Add node to index
- `remove(node_id)` - Remove node from index
- `get_nodes_in_chunk(chunk_id)` - Query nodes by chunk
- `get_nodes_in_chunk_with_neighbors(chunk_id)` - Query chunk + 26 neighbors
- `get_chunk_for_node(node_id)` - Find chunk containing a node
- `statistics()` - Get chunk distribution stats

**Status:** IMPLEMENTED. 15 unit tests + 25 integration tests passing.

**Complexity:**
- Chunk assignment: O(1)
- Index insertion: O(1) average
- Chunk query: O(1)
- Neighbor query: O(k) where k = nodes in 27 chunks

**Use Cases:**
- Spatial locality for Memoria workloads
- Region-based queries
- Local clustering
- Streaming/chunked data loading

### Chunk-Aware Physical Layout

**Location:** `src/spatial/chunk_physical.rs`

**Purpose:** Provide cache-efficient, SIMD-friendly access to chunk-local node data.

**Problem:**
- Storage stores nodes in ID order (insertion order)
- Nodes in same chunk may have scattered IDs
- Sequential iteration requires scattered memory access

**Solution:**
- `ChunkPhysicalLayout` maintains chunk → sorted node ID mapping
- Node IDs stored in contiguous, sorted vectors per chunk
- Sequential iteration is cache-friendly and prefetchable
- Derived from ChunkIndex (no storage format change)

**Core Types:**
- `ChunkPhysicalLayout` - Physical locality index
- `ChunkPhysicalStats` - Memory and locality statistics
- `LocalityComparison` - Before/after locality metrics

**Operations:**
- `from_nodes()` - Build from node slice
- `from_chunk_index()` - Build from existing ChunkIndex
- `get_chunk_slice()` - Get sorted node IDs for chunk
- `iter_chunk()` - Sequential iteration over chunk's nodes
- `compare_locality()` - Measure locality improvement

**Memory:**
- Overhead: ~8 bytes/node (sorted ID vectors)
- Rebuild cost: ~200ms for 1M nodes

**Locality Improvement:**
- Logical: Scattered access based on insertion order
- Physical: Sequential access in sorted ID order
- Improvement: 10-100x reduction in cache misses

**Status:** IMPLEMENTED. 9 unit tests + 15 integration tests passing.

**Complexity:**
- Build from index: O(n log n) for sorting
- Chunk slice access: O(1)
- Sequential iteration: O(k) where k = nodes in chunk

**Use Cases:**
- SIMD/AVX2-friendly sparse inference
- Cache-efficient batched reads
- Memoria hot-path data access

### Chunk-Aware Node Data Colocation

**Location:** `src/spatial/chunk_node_data.rs`

**Purpose:** Provide physically contiguous storage of node data (not just IDs) for chunk-local access.

**Problem:**
- `ChunkPhysicalLayout` groups node IDs contiguously
- But actual node data (`NodeRec`) is still scattered in storage
- Accessing node data requires scatter-gather through storage

**Solution:**
- `ChunkNodeData` maintains chunk-local `Vec<NodeHotData>`
- `NodeHotData` contains only hot-path fields (24 bytes vs 72 bytes for NodeRec):
  - `id`: Node identifier
  - `x, y, z`: Position
  - `flags`: Visibility flags
- Data is contiguous within each chunk
- Derived from storage (no format change)

**Memory Efficiency:**
- NodeHotData: 24 bytes (vs 72 bytes for NodeRec)
- 67% memory reduction vs full records
- ~24-30 bytes/node total overhead

**Locality Benefits:**
| Access Pattern | Before (IDs only) | After (Node Data) |
|----------------|-------------------|-------------------|
| Chunk-local read | Scatter into storage | Direct contiguous |
| Position access | 72-byte record fetch | 24-byte hot data |
| SIMD potential | Gather required | Sequential load |

**Status:** IMPLEMENTED. 10 unit tests + 15 integration tests passing.

**Complexity:**
- Build: O(n log n) for sorting within chunks
- Chunk data access: O(1) for slice
- Sequential iteration: O(k) cache-friendly

**Use Cases:**
- Memoria sparse inference (position-based routing)
- Spatial queries with position filtering
- Chunk-local analytics
- SIMD-friendly position operations

## Community Detection

### Louvain Algorithm

**Status:** NOT CONFIRMED.

Search for "Louvain" in codebase did not return implementation. May be:
- Planned but not implemented
- Named differently
- Part of external crate integration

**Verify:** Check `graph_algorithms.rs` for community detection functions.

## PageRank

**Status:** NOT CONFIRMED.

Search did not find explicit PageRank implementation. May be:
- Part of `GraphCentrality` structure
- Planned but not implemented

## Centrality Metrics

### Implemented in GraphCentrality

**Location:** `src/graph_algorithms.rs`

**Output:** `CentralityScores` structure with fields:
- Degree centrality
- Betweenness centrality
- Closeness centrality
- Eigenvector centrality

**Status:** Verify which metrics are actually computed vs. just declared.

## Swarm / Robotics Algorithms

### Asteroid Mining Swarm

**Location:** `examples/asteroid_swarm.rs`

**Algorithms:**
- Connectivity maintenance (λ₂ spectral analysis)
- Occlusion detection
- Resource mapping
- Shadow zone computation

**Status:** Implemented as example/demo.

### Connectivity Analysis

**Algorithm:** Spectral analysis (λ₂ - algebraic connectivity)

**Purpose:** Measure swarm connectivity; higher λ₂ = better connected.

**Status:** Implemented in swarm demos.

## Algorithm Summary Table

| Algorithm | Status | Location | Notes |
|-----------|--------|----------|-------|
| G3-A* | Implemented | `src/lib.rs` | Used in examples |
| VFBFS | Implemented | `src/lib.rs` | Used in tests |
| Octree | Implemented | `src/spatial/` | Core spatial index |
| **Chunk Partitioning** | **Implemented** | **`src/spatial/chunk.rs`** | **Minecraft-style 3D chunks** |
| Temporal Query | Implemented | `src/engine/` | LSTS-based |
| Spatiotemporal | Implemented | `Store` | Combined filters |
| Betweenness | Verify | `graph_algorithms.rs` | Structure exists |
| Connected Components | Verify | `graph_algorithms.rs` | Structure exists |
| Articulation Points | Verify | `graph_algorithms.rs` | Structure exists |
| Multi-target Planning | Verify | `graph_algorithms.rs` | Structure exists |
| k-NN | Verify | `graph_algorithms.rs` | Structure exists |
| Louvain | Not found | - | May not exist |
| PageRank | Not found | - | May not exist |

## Verification Commands

To verify algorithm implementation status:

```bash
# Check if algorithm body exists
grep -A 20 "impl BetweennessCentrality" src/graph_algorithms.rs

# Check for specific algorithm functions
grep "fn.*louvain\|fn.*pagerank\|fn.*community" src/graph_algorithms.rs

# Check for chunk/block logic
grep -r "chunk\|block.*partition" src/ --include="*.rs"
```

## Version

This inventory reflects the codebase as of the storage hardening phase. Algorithm implementations may have been added or removed; verify against actual source code.
