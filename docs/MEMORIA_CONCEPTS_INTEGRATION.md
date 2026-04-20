# Memoria Concepts Integration Map

**Date:** 2026-03-15
**Purpose:** Document related concepts from the Memoria project that have potential integration points with GeoGraphDB

---

## 1. Louvain Community Detection

### Source
- **Memoria:** `src/backend/cpu_backend/louvain.rs`
- **Lines:** ~917 lines with comprehensive tests

### Overview
Louvain community detection is a graph clustering algorithm used in Memoria to find groups of neurons that tend to activate together in transformer inference. The algorithm optimizes modularity to detect community structures.

### Algorithms Implemented

#### Label Propagation (O(m) per iteration)
```rust
pub struct LabelPropagation {
    max_iterations: usize,
    tolerance: f64,
}
```
- **Complexity:** O(m) where m = number of edges
- **Use case:** Fast approximate community detection
- **Convergence:** Usually <5 iterations

#### Louvain Algorithm (O(n×m) per iteration)
```rust
pub struct Louvain {
    config: LouvainConfig {
        resolution: f64,           // 1.0 default
        min_community_size: usize, // 5 default
        max_iterations: usize,     // 100 default
        tolerance: f64,            // 1e-6 default
    }
}
```
- **Complexity:** O(n×m) per iteration
- **Quality:** Higher quality communities than label propagation
- **Modularity:** Optimizes Q = Σ(A_ij - γ*k_i*k_j/2m)δ(c_i,c_j)

### Chunked Processing ("Minecraft-Style")
```rust
const CHUNK_SIZE: usize = 256; // 256 nodes per chunk

pub fn detect_communities_chunked(
    &self,
    n_nodes: usize,
    edges: impl Iterator<Item = (usize, usize, f64)>,
) -> Communities
```

**Phase 1:** Process each chunk independently
**Phase 2:** Merge communities across chunk boundaries

### GeoGraphDB Integration Potential

| Use Case | Description |
|----------|-------------|
| **Spatial Clustering** | Detect natural clusters in geometric graphs (e.g., asteroid fields, building complexes) |
| **Path Planning** | Community-aware pathfinding that prefers intra-community paths |
| **Load Balancing** | Partition graph for distributed processing |
| **Semantic Regions** | Identify functional areas in robotics/ISS routing |

### Implementation Location (Proposed)
```
crates/geographdb_prototype/src/graph_analysis/community.rs
```

---

## 2. Minecraft-Style Spatial Chunks

### Source
- **GeoGraphDB:** `crates/memoria_spatial_core/src/chunk.rs`
- **Memoria:** Referenced in `src/backend/cpu_backend/louvain.rs` (256-node chunks)

### Overview
Minecraft popularized the concept of dividing infinite worlds into fixed-size chunks for efficient loading and rendering. Both projects use this pattern but with different sizes and purposes.

### GeoGraphDB Implementation
```rust
pub const DEFAULT_CHUNK_SIZE: f32 = 64.0; // 64×64×64 world units
pub const MAX_NEIGHBOR_CHUNKS: usize = 26; // 3×3×3 cube minus center

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ChunkId {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}
```

**Coordinate Mapping:**
```
cx = floor(x / 64.0)
cy = floor(y / 64.0)
cz = floor(z / 64.0)
```

### Memoria Implementation
```rust
const CHUNK_SIZE: usize = 256; // 256 nodes per chunk (Louvain)
```

Used for:
- Processing large graphs in fixed-size chunks
- Memory-efficient community detection
- Parallel processing boundaries

### Cross-Project Comparison

| Aspect | GeoGraphDB Spatial | Memoria Louvain |
|--------|-------------------|-----------------|
| **Chunk Size** | 64 world units | 256 nodes |
| **Dimension** | 3D spatial (x,y,z) | Graph nodes |
| **Purpose** | Spatial indexing | Graph processing |
| **Neighbors** | 26 (3×3×3-1) | Varies by edge |
| **Persistence** | Derived on-the-fly | Processing-time only |

### Integration Potential

1. **Unified Chunking Strategy**
   - Align 64-unit spatial chunks with Memoria's processing chunks
   - Use spatial chunks as natural partition boundaries for graph algorithms

2. **Hierarchical Chunking**
   - Level 0: 64-unit spatial chunks (GeoGraphDB)
   - Level 1: 256-node processing chunks (Memoria-style)
   - Level 2: Octree cells for fine-grained queries

---

## 3. Block Allocation Systems

### Source
- **GeoGraphDB:** `src/storage_new/block_allocator.rs`
- **Memoria:** `src/kv_cache/blocks.rs`, `src/backend/cpu_backend/sparse/block_*.rs`

### Overview
Both projects use block-based allocation but for different purposes:

### GeoGraphDB Block Allocator
```rust
pub const DEFAULT_BLOCK_SIZE: usize = 4096; // 4KB blocks
pub type BlockId = u64;

pub trait BlockAllocator: Send + Sync {
    fn alloc(&mut self) -> Result<BlockId>;
    fn free(&mut self, id: BlockId) -> Result<()>;
    fn offset_of(&self, id: BlockId) -> Result<u64>;
}
```

**Architecture:**
```
Layer 3: Domain-Specific (KV Cache, Blob Store, Geometric Chunks)
         ↓ uses
Layer 2: Domain Primitives (KvBlockRec, BlobRec, ChunkId)
         ↓ uses
Layer 1: Foundation (BlockId, BitmapAllocator, 4KB blocks)
```

**Note from source:** "Geometric Chunks: SEPARATE - 64-unit spatial indexing, NOT 4KB blocks"

### Memoria Block Systems
Multiple block concepts:
- **KV Cache Blocks:** Paged attention block size (typically 256 tokens)
- **Sparse Block-FFN:** Block-structured Feed-Forward Network routing
- **Weight Loading Blocks:** Chunked model weight loading

### Key Difference

| System | Block Size | Purpose |
|--------|-----------|---------|
| GeoGraphDB Storage | 4KB | Raw storage allocation |
| GeoGraphDB Spatial | 64 units | Spatial indexing |
| Memoria KV Cache | 256 tokens | Attention paging |
| Memoria Louvain | 256 nodes | Graph processing |

---

## 4. Concept Relationship Diagram

```
┌─────────────────────────────────────────────────────────────────┐
│                      MEMORIA + GEOGRAPHDB                       │
├─────────────────────────────────────────────────────────────────┤
│                                                                 │
│  ┌─────────────────┐        ┌─────────────────┐                │
│  │  LOUVAIN        │        │  SPATIAL        │                │
│  │  Community      │◄──────►│  CHUNKS (64)    │                │
│  │  Detection      │        │                 │                │
│  │                 │        │  - ChunkId      │                │
│  │  - 256 nodes    │        │  - Neighbors    │                │
│  │  - Modularity   │        │  - Bounds       │                │
│  │  - Chunked      │        │                 │                │
│  └────────┬────────┘        └────────┬────────┘                │
│           │                          │                          │
│           ▼                          ▼                          │
│  ┌─────────────────────────────────────────┐                   │
│  │      GRAPH ANALYSIS LAYER               │                   │
│  │  - Spatial clustering                   │                   │
│  │  - Community-aware routing              │                   │
│  │  - Dual-octree spatial join             │                   │
│  └─────────────────────────────────────────┘                   │
│           │                                                     │
│           ▼                                                     │
│  ┌─────────────────────────────────────────┐                   │
│  │      STORAGE LAYER                      │                   │
│  │  - 4KB Block Allocator                  │                   │
│  │  - Octree spatial indexing              │                   │
│  │  - Temporal MVCC                        │                   │
│  └─────────────────────────────────────────┘                   │
│                                                                 │
└─────────────────────────────────────────────────────────────────┘
```

---

## 5. Proposed Integration Points

### 5.1 Community-Aware Spatial Routing
```rust
// New module: src/graph_analysis/community.rs
pub struct CommunityAwareRouter {
    communities: Communities,
    chunk_index: HashMap<ChunkId, CommunityId>,
}

impl CommunityAwareRouter {
    /// Prefer paths that stay within communities
    pub fn find_community_path(&self, start: u64, goal: u64) -> Vec<u64>;
}
```

### 5.2 Chunk-Aligned Louvain
```rust
// Process Louvain in 64-unit spatial chunks
pub fn detect_communities_spatial(
    nodes: &[NodePoint],
    chunk_size: f32, // 64.0 to align with spatial chunks
) -> Communities {
    // Group nodes by spatial chunk first
    // Then run Louvain on each chunk
    // Finally merge across chunk boundaries
}
```

### 5.3 Hierarchical Indexing
```rust
/// Three-level spatial hierarchy
pub enum SpatialIndex {
    /// 64-unit chunks for coarse filtering
    Chunk(ChunkId),
    /// Octree for medium queries
    Octree(OctreeNode),
    /// Raw coordinates for precise queries
    Point(Vec3),
}
```

---

## 6. Files to Create/Modify

### New Files (Proposed)
| File | Purpose |
|------|---------|
| `src/graph_analysis/community.rs` | Louvain community detection |
| `src/graph_analysis/mod.rs` | Graph analysis module root |
| `docs/COMMUNITY_DETECTION.md` | Algorithm documentation |

### Existing Files to Reference
| File | Concept |
|------|---------|
| `crates/memoria_spatial_core/src/chunk.rs` | 64-unit spatial chunks |
| `src/storage_new/block_allocator.rs` | 4KB block allocation |
| `src/engine/spatial/dual_octree.rs` | Spatial join optimization |
| `/home/feanor/Projects/Memoria/src/backend/cpu_backend/louvain.rs` | Louvain reference |

---

## 7. Summary

The Memoria project contains several concepts that could enhance GeoGraphDB:

1. **Louvain Community Detection** - For graph clustering and community-aware routing
2. **256-node Processing Chunks** - Complements GeoGraphDB's 64-unit spatial chunks
3. **Block-structured Processing** - Pattern for scaling algorithms to large graphs

These concepts share a common theme: **divide large spatial/graph problems into manageable chunks**, process them efficiently, then merge results. The "Minecraft chunk" pattern appears in both projects, suggesting a natural integration point.

**Next Steps:**
- Port Louvain algorithm to GeoGraphDB's graph analysis module
- Experiment with community-aware pathfinding (G3-A* enhancement)
- Evaluate hierarchical chunking (64-unit + 256-node) for large datasets

---

**Related Documents:**
- `docs/DUAL_OCTREE_IMPLEMENTATION_REPORT.md` - Spatial join optimization
- `docs/ALGORITHMS.md` - Existing graph algorithms
- `/home/feanor/Projects/Memoria/src/backend/cpu_backend/louvain.rs` - Reference implementation
- `crates/memoria_spatial_core/src/chunk.rs` - Spatial chunk system
