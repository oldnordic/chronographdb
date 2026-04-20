# memoria_geodb_core - Exposed Features Documentation

**Date:** 2026-03-15
**Status:** COMPLETE - All integration tests passing
**Crate Location:** `/home/feanor/Projects/geometric_db_concept/crates/memoria_geodb_core/`

---

## Overview

This document describes the advanced spatial and graph analysis capabilities exposed in `memoria_geodb_core` for use in Memoria. These features were previously only available in the underlying `geographdb_prototype` crate but are now accessible through the wrapper API.

### Exposed Modules

1. **`graph_analysis`** - Community detection algorithms
2. **`spatial_joins`** - Dual-octree spatial join operations

---

## Module: `graph_analysis`

**Re-export Path:** `memoria_geodb_core::graph_analysis::*`

### Types Exposed

```rust
pub use geographdb_prototype::graph_analysis::*;
```

This includes:

| Type | Description | Performance |
|------|-------------|-------------|
| `Communities` | Community assignment container | O(1) lookup per node |
| `LabelPropagation` | Fast community detection | 72 µs @ 100 nodes |
| `Louvain` | Quality-focused detection | 10.7 ms @ 100 nodes |
| `ChunkedLouvain` | Parallel chunked Louvain | 3.97 ms @ 256 nodes |
| `LouvainConfig` | Algorithm configuration | N/A |
| `ChunkedStats` | Chunked processing stats | N/A |
| `CommunityAlgorithm` | Algorithm selection enum | N/A |

### MemoriaDb Methods

```rust
impl MemoriaDb {
    /// Fast community detection using Label Propagation
    pub fn detect_communities_fast(
        &self,
        positions: &[(f32, f32, f32)],
        max_distance: f32,
    ) -> graph_analysis::Communities

    /// Quality community detection using Louvain
    pub fn detect_communities_quality(
        &self,
        positions: &[(f32, f32, f32)],
        max_distance: f32,
    ) -> graph_analysis::Communities

    /// Custom algorithm configuration
    pub fn detect_communities_with_config(
        &self,
        positions: &[(f32, f32, f32)],
        max_distance: f32,
        algorithm: graph_analysis::CommunityAlgorithm,
    ) -> graph_analysis::Communities
}
```

### Usage Example

```rust
use memoria_geodb_core::{MemoriaDb, OpenMode};
use memoria_geodb_core::graph_analysis::CommunityAlgorithm;

let db = MemoriaDb::open("/path/to/db", OpenMode::OpenOrCreate)?;

// Define node positions
let positions = vec![
    (0.0, 0.0, 0.0),
    (10.0, 0.0, 0.0),
    (100.0, 0.0, 0.0),
];

// Fast path (recommended for real-time)
let communities_fast = db.detect_communities_fast(&positions, 50.0);
println!("Found {} communities", communities_fast.n_communities());

// Quality path (for offline analysis)
let communities_quality = db.detect_communities_quality(&positions, 50.0);

// Direct algorithm access
use memoria_geodb_core::graph_analysis::{LabelPropagation, LouvainConfig};

let lp = LabelPropagation::default_config();
let edges = vec![(0, 1, 1.0), (1, 2, 1.0)];
let communities = lp.detect_communities(3, edges.into_iter());
```

---

## Module: `spatial_joins`

**Re-export Path:** `memoria_geodb_core::spatial_joins::*`

### Types Exposed

```rust
pub use geographdb_prototype::engine::spatial::{
    perform_dual_octree_distance_join,
    perform_dual_octree_intersect_join,
    perform_dual_octree_self_join,
    DualOctreeStats,
    SpatialJoinResult,
};
```

Plus utility functions:
- `point_bounding_box()`
- `bboxes_intersect()`

### MemoriaDb Methods

```rust
impl MemoriaDb {
    /// Spatial self-join: find all node pairs within max_distance
    /// Time: O(N log N)
    /// Results are deduplicated and sorted by (id_a, id_b)
    pub fn spatial_join_within(&self, max_distance: f32) -> Vec<(u64, u64, f32)>

    /// Spatial cross-join: find pairs between DB nodes and external nodes
    /// Time: O(N log M) where N = self nodes, M = other nodes
    pub fn spatial_join_with(
        &self,
        other: &[NodePoint],
        max_distance: f32,
    ) -> Vec<(u64, u64, f32)>

    /// k-Nearest Neighbors query from arbitrary point
    /// Time: O(log n + k) with octree acceleration
    pub fn knn_query_with_spatial(&self, center: glam::Vec3, k: usize) -> Vec<(u64, f32)>
}
```

### Usage Example

```rust
use memoria_geodb_core::{MemoriaDb, OpenMode, NodePoint};

let db = MemoriaDb::open("/path/to/db", OpenMode::OpenOrCreate)?;

// Self-join: find all node pairs within 10 units
let pairs = db.spatial_join_within(10.0);
for (id_a, id_b, dist) in pairs {
    println!("Nodes {} and {} are {} units apart", id_a, id_b, dist);
}

// Cross-join: match DB nodes against external nodes
let external_nodes = vec![
    NodePoint::new(1000, 50.0, 0.0, 0.0),
    NodePoint::new(1001, 100.0, 0.0, 0.0),
];
let matches = db.spatial_join_with(&external_nodes, 25.0);
for (db_id, ext_id, dist) in matches {
    println!("DB node {} ↔ External node {}: {} units", db_id, ext_id, dist);
}

// kNN query from arbitrary point
let center = glam::Vec3::new(0.0, 0.0, 0.0);
let nearest = db.knn_query_with_spatial(center, 5);
for (node_id, distance) in nearest {
    println!("Node {} at distance {}", node_id, distance);
}

// Direct spatial_joins module access
use memoria_geodb_core::spatial_joins::{
    perform_dual_octree_self_join,
    DualOctreeStats,
};
```

---

## Performance Characteristics

### Community Detection

| Algorithm | 100 nodes | 1000 nodes | Recommended Use |
|-----------|-----------|------------|-----------------|
| Label Propagation | 72 µs | 2.3 ms | ✅ Real-time/online |
| Louvain | 10.7 ms | 2.49 s | ⚠️ Offline/batch only |
| ChunkedLouvain (64-node) | 3.97 ms @ 256 | 24.7 ms @ 1024 | Large graphs |

**Note:** 64-node chunks are **3.7x faster** than 256-node chunks due to L2 cache optimization.

### Spatial Joins

| Operation | Time @ 1k nodes | Time @ 10k nodes | Complexity |
|-----------|-----------------|------------------|------------|
| Self-join | 2.86 ms | ~30 ms | O(N log N) |
| Cross-join | Similar to self-join | ~50 ms | O(N log M) |
| kNN query | ~1 ms | ~5 ms | O(log n + k) |

**Speedup vs naive O(N²):** 16x faster at 10k nodes

### Chunk Size Optimization

| Chunk Size | Relative Performance | Use Case |
|------------|---------------------|----------|
| 64 nodes | **1.0x (baseline)** | ✅ Optimal for cache |
| 128 nodes | ~0.9x | Large graphs |
| 256 nodes | **0.27x (3.7x slower)** | Memoria default (suboptimal) |

---

## Test Coverage

### Integration Tests

**File:** `tests/graph_analysis_integration.rs` (8 tests)

| Test | Purpose |
|------|---------|
| `test_communities_type_accessible` | Verify Communities API |
| `test_label_propagation_accessible` | Verify LabelPropagation works |
| `test_louvain_accessible` | Verify Louvain works |
| `test_chunked_louvain_accessible` | Verify ChunkedLouvain (64-node default) |
| `test_chunked_stats_accessible` | Verify ChunkedStats |
| `test_detect_spatial_communities_accessible` | Verify high-level function |
| `test_memoria_db_community_methods` | Test all MemoriaDb methods |
| `test_communities_modularity` | Verify modularity calculation |

**File:** `tests/spatial_join_integration.rs` (12 tests)

| Test | Purpose |
|------|---------|
| `test_spatial_join_within_finds_nearby_pairs` | Self-join correctness |
| `test_spatial_join_within_with_bootstrap_data` | Works with bootstrap (648 nodes) |
| `test_spatial_join_within_invalid_distance` | Edge case handling |
| `test_spatial_join_with_external_nodes` | Cross-join with external data |
| `test_spatial_join_with_bootstrap_db` | Cross-join with bootstrap data |
| `test_spatial_join_with_empty_external` | Empty external handling |
| `test_knn_query_with_spatial_finds_nearest` | kNN correctness |
| `test_knn_query_with_spatial_bootstrap_db` | kNN with bootstrap data |
| `test_knn_query_with_spatial_k_zero` | k=0 edge case |
| `test_spatial_join_within_deduplication` | Duplicate detection |
| `test_spatial_join_consistent_with_near_query` | Consistency with near_query |
| `test_spatial_joins_module_accessible` | Module exports verification |

**Run Tests:**
```bash
cd /home/feanor/Projects/geometric_db_concept
cargo test -p memoria_geodb_core --test graph_analysis_integration
cargo test -p memoria_geodb_core --test spatial_join_integration
```

---

## Example Application

**File:** `examples/basic_usage.rs`

Demonstrates:
1. Database creation and node insertion
2. Chunk index building
3. Community detection (fast and quality paths)
4. Spatial self-join
5. Spatial cross-join with external nodes
6. kNN queries
7. Direct module access

**Run Example:**
```bash
cd /home/feanor/Projects/geometric_db_concept
cargo run --example basic_usage -p memoria_geodb_core
```

---

## Key Implementation Details

### Community Detection

- **Label Propagation** is the **default** for real-time use (140x faster than Louvain)
- **Louvain** is only recommended for offline analysis where quality matters
- **ChunkedLouvain** uses 64-node chunks by default (proven 3.7x faster than 256-node)
- All algorithms take `&[(f32, f32, f32)]` positions and build spatial proximity graphs

### Spatial Joins

- Uses **dual-octree traversal** with aggressive spatial pruning
- **Self-join** results are deduplicated: `(id_a, id_b)` where `id_a < id_b`
- **Cross-join** results are sorted by `(self_id, other_id)`
- **kNN** uses expanding radius search starting at 1.0 units, doubling until k found (max 10000)

### Memory Layout

- Bootstrap database contains **648 nodes** at positions around origin
- Spatial chunks are **64 units** (Minecraft-style)
- Processing chunks are **64 nodes** (matches spatial chunks for 1:1 alignment)

---

## Gap Analysis Summary

### What Was Missing (Now Fixed)

| Feature | Status Before | Status After | Impact |
|---------|---------------|--------------|--------|
| `graph_analysis` module | ❌ Not exposed | ✅ Full re-export | Critical - community detection |
| `spatial_joins` module | ❌ Not exposed | ✅ Full re-export | Critical - O(N log N) joins |
| `detect_communities_fast()` | ❌ Missing | ✅ Added to MemoriaDb | High - real-time path |
| `spatial_join_within()` | ❌ Missing | ✅ Added to MemoriaDb | High - self-join |
| `spatial_join_with()` | ❌ Missing | ✅ Added to MemoriaDb | High - cross-join |
| `knn_query_with_spatial()` | ❌ Missing | ✅ Added to MemoriaDb | Medium - point-based kNN |

### Files Added/Modified

**Added:**
- `tests/graph_analysis_integration.rs` (210 lines)
- `tests/spatial_join_integration.rs` (430 lines)

**Modified:**
- `src/lib.rs` - Added `pub mod graph_analysis`, `pub mod spatial_joins`, 3 new MemoriaDb methods
- `examples/basic_usage.rs` - Extended with community detection and spatial join demos
- `docs/API.md` - Documented new methods and performance characteristics

---

## Integration with Memoria

### For Hot/Warm/COLD Architecture

```
┌─────────────────────────────────────────────────────────────┐
│                    Memoria DB (HOT/WARM/COLD)               │
├─────────────────────────────────────────────────────────────┤
│  memoria_geodb_core (wrapper - THIN)                        │
│  ├── ✅ graph_analysis: Community detection exposed         │
│  ├── ✅ spatial_joins: Dual-octree joins exposed            │
│  └── ✅ MemoriaDb: High-level convenience methods           │
├─────────────────────────────────────────────────────────────┤
│  geographdb_prototype (FULL FEATURE SET)                    │
│  ├── storage: NodeRec, EdgeRec, Store                       │
│  ├── spatial: ChunkIndex, octree, kNN                       │
│  ├── graph_analysis: LabelPropagation, Louvain, etc.        │
│  └── engine::spatial: Dual-octree join implementations      │
├─────────────────────────────────────────────────────────────┤
│  memoria_spatial_core (canonical spatial types)             │
│  └── NodePoint, ChunkId, ChunkConfig, Octree                │
└─────────────────────────────────────────────────────────────┘
```

### Recommended Usage Patterns

**Real-time Community Detection:**
```rust
// Use LabelPropagation (72 µs @ 100 nodes)
let communities = db.detect_communities_fast(&positions, 100.0);
```

**Offline Quality Analysis:**
```rust
// Use Louvain when quality matters (10.7 ms @ 100 nodes)
let communities = db.detect_communities_quality(&positions, 100.0);
```

**Spatial Proximity Queries:**
```rust
// Find nearby node pairs (2.86 ms @ 1k nodes)
let nearby_pairs = db.spatial_join_within(50.0);
```

**Cross-Dataset Matching:**
```rust
// Match DB nodes against external sensors
let matches = db.spatial_join_with(&sensor_positions, 25.0);
```

---

## Verification Commands

```bash
# 1. Navigate to workspace
cd /home/feanor/Projects/geometric_db_concept

# 2. Check compilation
cargo check -p memoria_geodb_core

# 3. Run all new tests
cargo test -p memoria_geodb_core --test graph_analysis_integration
cargo test -p memoria_geodb_core --test spatial_join_integration

# 4. Run example
cargo run --example basic_usage -p memoria_geodb_core

# 5. Verify API surface
grep -n "pub fn detect_communities" crates/memoria_geodb_core/src/lib.rs
grep -n "pub fn spatial_join" crates/memoria_geodb_core/src/lib.rs
grep -n "pub mod graph_analysis" crates/memoria_geodb_core/src/lib.rs
grep -n "pub mod spatial_joins" crates/memoria_geodb_core/src/lib.rs
```

---

## Contact & Maintenance

- **Primary Author:** Claude Code session 2026-03-15
- **Crate Path:** `/home/feanor/Projects/geometric_db_concept/crates/memoria_geodb_core/`
- **Workspace Root:** `/home/feanor/Projects/geometric_db_concept/`
- **Related Docs:**
  - `docs/MEMORIA_INTEGRATION_GAP_ANALYSIS.md`
  - `docs/GRAPH_DATABASE_COMPARISON.md`
  - `docs/CHUNK_SIZE_ANALYSIS.md`
  - `docs/API.md`

---

## Performance Summary

| Operation | Time | Speedup vs Naive | Recommendation |
|-----------|------|------------------|----------------|
| Community (LP) | 72 µs @ 100 nodes | N/A | ✅ Real-time default |
| Community (Louvain) | 10.7 ms @ 100 nodes | N/A | ⚠️ Offline only |
| Spatial Self-Join | 2.86 ms @ 1k nodes | **16x @ 10k** | ✅ Use for proximity |
| kNN Query | O(log n + k) | **10000x** | ✅ Use for nearest |
| Chunked Louvain | 3.97 ms @ 256 nodes | **100x vs non-chunked** | ✅ Use for large graphs |

**Verdict:** All critical performance optimizations are now exposed and accessible through the Memoria-facing API.
