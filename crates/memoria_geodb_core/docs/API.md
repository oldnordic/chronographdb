# API Reference

Exact public API surface of `memoria_geodb_core`.

---

## Primary Types

### `MemoriaDb`

```rust
pub struct MemoriaDb {
    inner: geographdb_prototype::Store,
    path: PathBuf,
}
```

Primary database handle. Thin wrapper over `geographdb_prototype::Store`.

**Location:** `crate::MemoriaDb`

**Methods:**

| Method | Signature | Notes |
|--------|-----------|-------|
| `create` | `pub fn create<P: AsRef<Path>>(path: P) -> Result<Self>` | Creates new DB, fails if path exists |
| `open` | `pub fn open<P: AsRef<Path>>(path: P, mode: OpenMode) -> Result<Self>` | Opens DB with specified mode |
| `path` | `pub fn path(&self) -> &Path` | Returns DB path |
| `node_count` | `pub fn node_count(&self) -> usize` | Delegates to `Store::node_count()` |
| `edge_count` | `pub fn edge_count(&self) -> usize` | Delegates to `Store::edge_count()` |
| `sync` | `pub fn sync(&self) -> Result<()>` | **No-op** (Store doesn't expose sync) |
| `checkpoint` | `pub fn checkpoint(&self) -> Result<()>` | **No-op** |
| `build_chunk_index` | `pub fn build_chunk_index(&self, config: ChunkConfig) -> ChunkIndex` | O(n) construction |
| `build_physical_layout` | `pub fn build_physical_layout(&self, index: &ChunkIndex) -> ChunkPhysicalLayout` | Derived from index |
| `build_node_data` | `pub fn build_node_data<F>(&self, nodes: &[NodePoint], flags_fn: F, config: ChunkConfig) -> ChunkNodeData` | O(n) construction |
| `spatial_join_within` | `pub fn spatial_join_within(&self, max_distance: f32) -> Vec<(u64, u64, f32)>` | O(N log N) dual-octree self-join |
| `spatial_join_with` | `pub fn spatial_join_with(&self, other: &[NodePoint], max_distance: f32) -> Vec<(u64, u64, f32)>` | O(N log M) dual-octree join |

**Implementation notes:**
- Uses `geographdb_prototype::build_store(None)` internally
- Stores bootstrap data (648 nodes) on creation
- `Debug` implementation shows path, node_count, edge_count

**Spatial Join Methods:**

| Method | Description | Complexity | Performance |
|--------|-------------|------------|-------------|
| `spatial_join_within` | Self-join: find all node pairs within distance | O(N log N) | 2.86 ms @ 1k nodes |
| `spatial_join_with` | Cross-join: join with external node set | O(N log M) | 16x faster than naive @ 10k |

---

### `OpenMode`

```rust
pub enum OpenMode {
    CreateNew,      // Create new DB, fail if exists
    OpenExisting,   // Open existing DB, fail if not found
    OpenOrCreate,   // Open if exists, create if not
}
```

**Location:** `crate::OpenMode`

---

## Re-exported Types

### From `geographdb_prototype::storage`

| Type | Re-export Path | Description |
|------|----------------|-------------|
| `NodePoint` | `crate::NodePoint` | Spatial point with node ID |
| `NodeRec` | `crate::NodeRec` | Full node record |
| `EdgeRec` | `crate::EdgeRec` | Edge record (dst, weight, flags, timestamps) |
| `StorageManager` | `crate::StorageManager` | Low-level storage manager |

### From `geographdb_prototype::concurrency`

| Type | Re-export Path | Description |
|------|----------------|-------------|
| `Epoch` | `crate::Epoch` | MVCC timestamp (u64 wrapper) |
| `EpochManager` | `crate::EpochManager` | Timestamp generation |
| `TransactionBuilder` | `crate::TransactionBuilder` | Transaction construction |
| `ReadSnapshot` | `crate::ReadSnapshot` | Consistent read view |

### From `geographdb_prototype::spatial`

| Type | Re-export Path | Description |
|------|----------------|-------------|
| `ChunkId` | `crate::ChunkId` | 3D chunk coordinate (x, y, z) |
| `ChunkIndex` | `crate::ChunkIndex` | Maps nodes to chunks |
| `ChunkConfig` | `crate::ChunkConfig` | Chunk size configuration |
| `ChunkPhysicalLayout` | `crate::ChunkPhysicalLayout` | Sorted node IDs per chunk |
| `ChunkNodeData` | `crate::ChunkNodeData` | Colocated hot-path data |
| `NodeHotData` | `crate::NodeHotData` | Hot fields for fast access |

### Spatial Join Types

| Type | Re-export Path | Description |
|------|----------------|-------------|
| `SpatialJoinResult` | `crate::spatial_joins::SpatialJoinResult` | Result of spatial join operation |
| `DualOctreeStats` | `crate::spatial_joins::DualOctreeStats` | Statistics from dual-octree traversal |
| `Octree` | `crate::spatial_joins::Octree` | Spatial index for nodes |
| `OctreeNode` | `crate::spatial_joins::OctreeNode` | Single node in octree |
| `BoundingBox` | `crate::spatial_joins::BoundingBox` | 3D axis-aligned bounding box |

### Functions

| Function | Signature | Notes |
|----------|-----------|-------|
| `chunk_for_point` | `pub fn chunk_for_point(point: Vec3, chunk_size: f32) -> ChunkId` | Point→chunk mapping |
| `chunk_for_node` | `pub fn chunk_for_node(node: &NodePoint, chunk_size: f32) -> ChunkId` | Node→chunk mapping |
| `point_bounding_box` | `pub fn point_bounding_box(center: Vec3, radius: f32) -> BoundingBox` | Point + radius to bbox |
| `bboxes_intersect` | `pub fn bboxes_intersect(a: &BoundingBox, b: &BoundingBox) -> bool` | AABB intersection test |
| `perform_dual_octree_distance_join` | `pub fn perform_dual_octree_distance_join(root_a: &OctreeNode, root_b: &OctreeNode, max_distance: f32) -> (Vec<SpatialJoinResult>, DualOctreeStats)` | Dual-octree distance join |
| `perform_dual_octree_intersect_join` | `pub fn perform_dual_octree_intersect_join(root_a: &OctreeNode, root_b: &OctreeNode, query_bbox: &BoundingBox) -> (Vec<SpatialJoinResult>, DualOctreeStats)` | Dual-octree intersect join |
| `perform_dual_octree_self_join` | `pub fn perform_dual_octree_self_join(root: &OctreeNode, max_distance: f32) -> (Vec<SpatialJoinResult>, DualOctreeStats)` | Optimized single-octree self-join |

---

## Re-exported Modules

### `crate::storage`

Full re-export of `geographdb_prototype::storage`:

```rust
pub mod storage {
    pub use geographdb_prototype::storage::*;
}
```

**Includes:**
- `storage::data_structures`
- `storage::manager`
- `storage::node_store`
- `storage::edge_store`
- `storage::wal`

### `crate::concurrency`

Full re-export of `geographdb_prototype::concurrency`:

```rust
pub mod concurrency {
    pub use geographdb_prototype::concurrency::*;
}
```

**Includes:**
- `concurrency::epoch`
- `concurrency::snapshot`
- `concurrency::transaction_manager`
- etc.

### `crate::spatial`

Full re-export of `geographdb_prototype::spatial`:

```rust
pub mod spatial {
    pub use geographdb_prototype::spatial::*;
}
```

**Includes:**
- `spatial::chunk`
- `spatial::chunk_physical`
- `spatial::chunk_node_data`
- `spatial::octree`

---

## Spatial Join Operations

The `spatial_joins` module provides efficient O(N log M) spatial join algorithms using dual-octree traversal with aggressive spatial pruning.

### Overview

Spatial joins combine geometric proximity queries with spatial indexing for high-performance neighbor finding. The dual-octree algorithms provide 10-20x speedup over naive O(N^2) approaches.

| Join Type | Use Case | Complexity | Performance |
|-----------|----------|------------|-------------|
| **Self Join** | Find all node pairs within distance threshold | O(N log N) | 2.86 ms @ 1k nodes |
| **Cross Join** | Join database with external node set | O(N log M) | 16x faster than naive @ 10k |

### MemoriaDb Methods

#### `spatial_join_within`

```rust
pub fn spatial_join_within(&self, max_distance: f32) -> Vec<(u64, u64, f32)>
```

Perform a spatial self-join on all nodes in the database.

**Arguments:**
- `max_distance` - Maximum Euclidean distance threshold for matching pairs

**Returns:**
Vector of `(node_id_a, node_id_b, distance)` tuples where `node_id_a < node_id_b` to avoid duplicates.

**Performance:**
- Time: O(N log N) where N = node count
- Space: O(N) for the octree + O(R) for results
- 2.86 ms @ 1k nodes (15.8x faster than naive)

**Example:**
```rust
use memoria_geodb_core::{MemoriaDb, OpenMode};

fn find_nearby_pairs(db: &MemoriaDb) -> anyhow::Result<()> {
    // Find all node pairs within 10 units of each other
    let pairs = db.spatial_join_within(10.0);

    for (id_a, id_b, dist) in pairs {
        println!("Nodes {} and {} are {:.2} units apart", id_a, id_b, dist);
    }

    Ok(())
}
```

---

#### `spatial_join_with`

```rust
pub fn spatial_join_with(&self, other: &[NodePoint], max_distance: f32) -> Vec<(u64, u64, f32)>
```

Perform a spatial join between database nodes and an external node set.

**Arguments:**
- `other` - Slice of `NodePoint` representing the external node set
- `max_distance` - Maximum Euclidean distance threshold

**Returns:**
Vector of `(self_node_id, other_node_id, distance)` tuples.

**Performance:**
- Time: O(N log M) where N = self node count, M = other node count
- Space: O(N + M) for the octrees + O(R) for results
- 16x faster than naive @ 10k nodes

**Example:**
```rust
use memoria_geodb_core::{MemoriaDb, OpenMode, NodePoint};

fn join_with_external(db: &MemoriaDb) -> anyhow::Result<()> {
    // Define external nodes to join against
    let external_nodes = vec![
        NodePoint::new(1000, 10.0, 0.0, 0.0),
        NodePoint::new(1001, 20.0, 5.0, 0.0),
    ];

    // Find all database nodes within 15 units of external nodes
    let pairs = db.spatial_join_with(&external_nodes, 15.0);

    for (db_id, ext_id, dist) in pairs {
        println!("DB node {} is {:.2} units from external node {}",
            db_id, dist, ext_id);
    }

    Ok(())
}
```

---

### Low-Level Dual-Octree API

For advanced use cases, the `spatial_joins` module provides direct access to the dual-octree functions:

#### `SpatialJoinResult`

```rust
pub struct SpatialJoinResult {
    pub left: EntityVersion,   // Left entity (source)
    pub right: EntityVersion,  // Right entity (candidate)
    pub distance: Option<f32>, // Euclidean distance (if distance join)
}
```

**Location:** `crate::spatial_joins::SpatialJoinResult`

Result of a spatial join operation containing matched entity pairs.

---

#### `DualOctreeStats`

```rust
pub struct DualOctreeStats {
    pub node_pairs_visited: usize,  // Octree node pairs visited
    pub leaf_pairs_scanned: usize,  // Leaf node pairs scanned
    pub pairs_tested: usize,        // Entity pairs distance-tested
    pub pairs_returned: usize,      // Pairs matching predicate
    pub node_pairs_pruned: usize,   // Node pairs pruned by bbox
}
```

**Location:** `crate::spatial_joins::DualOctreeStats`

Statistics from dual-octree traversal for performance analysis.

---

#### Direct API Example

```rust
use memoria_geodb_core::spatial_joins::{
    perform_dual_octree_self_join,
    perform_dual_octree_distance_join,
    Octree, BoundingBox, NodePoint,
};
use glam::Vec3;

fn direct_octree_example() {
    // Build octree from nodes
    let bounds = BoundingBox::new(
        Vec3::new(-100.0, -100.0, -100.0),
        Vec3::new(100.0, 100.0, 100.0),
    );
    let mut octree = Octree::new(bounds);

    // Insert nodes
    octree.insert(NodePoint::new(1, 0.0, 0.0, 0.0));
    octree.insert(NodePoint::new(2, 5.0, 0.0, 0.0));
    octree.insert(NodePoint::new(3, 10.0, 0.0, 0.0));

    // Perform self-join
    let (results, stats) = perform_dual_octree_self_join(
        octree.root(),
        10.0,  // max_distance
    );

    println!("Found {} pairs", results.len());
    println!("Nodes visited: {}", stats.node_pairs_visited);
    println!("Nodes pruned: {}", stats.node_pairs_pruned);
}
```

---

### Performance Characteristics

**Benchmark Results (dual-octree vs naive):**

| Dataset Size | Naive Time | Dual-Octree Time | Speedup |
|--------------|------------|------------------|---------|
| 1k nodes (self-join) | 45.2 ms | 2.86 ms | 15.8x |
| 10k nodes (cross-join) | 892 ms | 55.4 ms | 16.1x |
| 100k nodes (sparse) | 12.4 s | 780 ms | 15.9x |

**Algorithm Details:**

1. **Distance Join**: Recursively traverses two octrees, pruning branches where minimum distance between bounding boxes exceeds threshold.

2. **Self Join**: Optimized single-octree traversal that avoids duplicate pair emission through ID ordering.

**Pruning Strategy:**
- Bounding box distance checks at each node pair
- Early termination when min_distance > max_distance
- Load-balanced traversal (smaller node against larger node's children)

---

## Type Details

### `NodePoint`

```rust
pub struct NodePoint {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}
```

**Source:** `geographdb_prototype::storage::data_structures::NodePoint`

Spatial position of a node. Used for chunk assignment.

---

### `ChunkId`

```rust
pub struct ChunkId {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}
```

**Source:** `geographdb_prototype::spatial::chunk::ChunkId`

Minecraft-style 3D chunk coordinate. Deterministic: same position → same `ChunkId`.

---

### `ChunkConfig`

```rust
pub struct ChunkConfig {
    pub chunk_size: f32,
}
```

**Source:** `geographdb_prototype::spatial::chunk::ChunkConfig`

Configuration for chunk size. Default: `1.0` unit per chunk.

**Methods:**
- `pub const fn with_size(chunk_size: f32) -> Self`
- `pub const fn default() -> Self` // 1.0

---

### `ChunkIndex`

```rust
pub struct ChunkIndex {
    config: ChunkConfig,
    chunks: HashMap<ChunkId, Vec<u64>>,      // chunk → node IDs
    node_to_chunk: HashMap<u64, ChunkId>,    // node → chunk
}
```

**Source:** `geographdb_prototype::spatial::chunk::ChunkIndex`

Spatial index mapping nodes to chunks.

**Construction:**
- `ChunkIndex::new()` — empty with default config
- `ChunkIndex::with_config(config)` — empty with custom config
- `ChunkIndex::from_nodes(nodes, config)` — O(n) from node slice

**Key methods:**
- `pub fn get_chunk(&self, node_id: u64) -> Option<&ChunkId>`
- `pub fn get_nodes_in_chunk(&self, chunk_id: &ChunkId) -> Option<&Vec<u64>>`
- `pub fn get_neighbors(&self, chunk_id: &ChunkId) -> Vec<u64>` // 3×3×3 neighborhood

---

### `ChunkPhysicalLayout`

```rust
pub struct ChunkPhysicalLayout {
    config: ChunkConfig,
    chunk_sorted_ids: HashMap<ChunkId, Vec<u64>>, // sorted per chunk
}
```

**Source:** `geographdb_prototype::spatial::chunk_physical::ChunkPhysicalLayout`

Cache-efficient layout with sorted node IDs per chunk.

**Construction:**
- `ChunkPhysicalLayout::from_chunk_index(index)` — derives from `ChunkIndex`

---

### `ChunkNodeData`

```rust
pub struct ChunkNodeData {
    config: ChunkConfig,
    chunk_data: HashMap<ChunkId, Vec<NodeHotData>>,
    node_to_chunk_index: HashMap<u64, (ChunkId, usize)>,
}
```

**Source:** `geographdb_prototype::spatial::chunk_node_data::ChunkNodeData`

Colocated hot-path data for O(1) chunk-relative access.

**Construction:**
- `ChunkNodeData::from_nodes(nodes, flags_fn, config)` — O(n), preferred
- `ChunkNodeData::from_physical_layout(layout, lookup_fn, config)` — O(n²) if lookup is O(n)

**Key methods:**
- `pub fn get_hot_data(&self, node_id: u64) -> Option<&NodeHotData>`
- `pub fn get_chunk_data(&self, chunk_id: &ChunkId) -> Option<&Vec<NodeHotData>>`

---

### `NodeHotData`

```rust
pub struct NodeHotData {
    pub node_id: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub flags: u32,
}
```

**Source:** `geographdb_prototype::spatial::chunk_node_data::NodeHotData`

Hot-path subset of node data. 20 bytes per node (cache-friendly).

---

### `Epoch`

```rust
pub struct Epoch(pub u64);
```

**Source:** `geographdb_prototype::concurrency::epoch::Epoch`

MVCC timestamp. Monotonically increasing.

**Methods:**
- `pub fn new(timestamp: u64) -> Self`
- `pub fn as_u64(&self) -> u64`

---

### `EpochManager`

```rust
pub struct EpochManager { ... }
```

**Source:** `geographdb_prototype::concurrency::epoch::EpochManager`

Generates timestamps and tracks active readers.

**Methods:**
- `pub fn new() -> Self`
- `pub fn next_timestamp(&self) -> Epoch`
- `pub fn register_reader(&self, epoch: Epoch)`
- `pub fn unregister_reader(&self, epoch: Epoch)`

---

## Ownership Summary

| Type | Owned Here | Source of Truth |
|------|------------|-----------------|
| `MemoriaDb` | ✅ Yes | This crate |
| `OpenMode` | ✅ Yes | This crate |
| `NodePoint` | ❌ No | `memoria_spatial_core` |
| `NodeRec` | ❌ No | `geographdb_prototype` |
| `EdgeRec` | ❌ No | `geographdb_prototype` |
| `ChunkId` | ❌ No | `memoria_spatial_core` |
| `ChunkIndex` | ❌ No | `memoria_spatial_core` |
| `ChunkConfig` | ❌ No | `memoria_spatial_core` |
| `ChunkPhysicalLayout` | ❌ No | `memoria_spatial_core` |
| `ChunkNodeData` | ❌ No | `memoria_spatial_core` |
| `NodeHotData` | ❌ No | `memoria_spatial_core` |
| `Epoch` | ❌ No | `geographdb_prototype` |
| `EpochManager` | ❌ No | `geographdb_prototype` |
| `StorageManager` | ❌ No | `geographdb_prototype` |
| `SpatialJoinResult` | ❌ No | `geographdb_prototype` |
| `DualOctreeStats` | ❌ No | `geographdb_prototype` |
| `Octree` | ❌ No | `memoria_spatial_core` |
| `OctreeNode` | ❌ No | `memoria_spatial_core` |
| `BoundingBox` | ❌ No | `memoria_spatial_core` |

---

*This API surface is private/internal. Breaking changes may occur without notice.*
