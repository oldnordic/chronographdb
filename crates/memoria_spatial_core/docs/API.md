# API Reference

Public API surface of `memoria_spatial_core`.

## Core Types

### `NodePoint`

Minimal node position representation.

```rust
pub struct NodePoint {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}
```

**Methods**:
- `NodePoint::new(id: u64, x: f32, y: f32, z: f32) -> Self`

**Usage**: Input to chunk assignment and spatial queries.

---

### `ChunkId`

3D chunk identifier (integer grid coordinates).

```rust
pub struct ChunkId {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}
```

**Methods**:
- `ChunkId::new(x: i32, y: i32, z: i32) -> Self`
- `bounds(&self, chunk_size: f32) -> ChunkBounds` — World-space bounding box
- `center(&self, chunk_size: f32) -> Vec3` — World-space center point
- `neighbors(&self) -> [ChunkId; 26]` — 3×3×3 neighborhood (excludes self)
- `contains(&self, x: f32, y: f32, z: f32, chunk_size: f32) -> bool`

**Semantics**: Chunks use floor division for negative coordinates (Minecraft-style).

---

### `ChunkConfig`

Chunk partitioning configuration.

```rust
pub struct ChunkConfig {
    pub chunk_size: f32,
}
```

**Constants**:
- `DEFAULT_CHUNK_SIZE: f32 = 64.0`
- `MAX_NEIGHBOR_CHUNKS: usize = 26`

**Methods**:
- `ChunkConfig::with_size(chunk_size: f32) -> Self`
- `ChunkConfig::default() -> Self` — Uses DEFAULT_CHUNK_SIZE

---

### `ChunkIndex`

Spatial index mapping nodes to chunks.

```rust
pub struct ChunkIndex { /* opaque */ }
```

**Constructors**:
- `ChunkIndex::new() -> Self` — Empty index with default config
- `ChunkIndex::with_config(config: ChunkConfig) -> Self`
- `ChunkIndex::from_nodes(nodes: &[NodePoint], config: ChunkConfig) -> Self`

**Methods**:
- `insert(&mut self, node: &NodePoint) -> ChunkId` — Add/update node
- `remove(&mut self, node_id: u64)` — Remove node
- `get_chunk_for_node(&self, node_id: u64) -> Option<ChunkId>`
- `get_nodes_in_chunk(&self, chunk_id: ChunkId) -> &[u64]`
- `get_nodes_in_chunk_with_neighbors(&self, chunk_id: ChunkId) -> Vec<u64>`
- `statistics(&self) -> ChunkStatistics`
- `memory_usage_bytes(&self) -> usize`
- `len(&self) -> usize` — Total nodes indexed

---

### `ChunkPhysicalLayout`

Cache-efficient physical layout for chunk-local access.

```rust
pub struct ChunkPhysicalLayout { /* opaque */ }
```

**Constructors**:
- `ChunkPhysicalLayout::new() -> Self`
- `ChunkPhysicalLayout::with_config(config: ChunkConfig) -> Self`
- `ChunkPhysicalLayout::from_nodes(nodes: &[NodePoint], config: ChunkConfig) -> Self`
- `ChunkPhysicalLayout::from_chunk_index(index: &ChunkIndex) -> Self`

**Methods**:
- `get_chunk_slice(&self, chunk_id: ChunkId) -> &[u64]` — Sorted node IDs
- `get_chunk_with_neighbors(&self, chunk_id: ChunkId) -> Vec<u64>`
- `chunk_count(&self) -> usize`
- `node_count(&self) -> usize`
- `chunk_is_empty(&self, chunk_id: ChunkId) -> bool`
- `statistics(&self) -> ChunkPhysicalStats`
- `memory_usage_bytes(&self) -> usize`

---

### `ChunkNodeData`

Node data colocation (hot-path storage).

```rust
pub struct ChunkNodeData { /* opaque */ }
```

**Constructors**:
- `ChunkNodeData::new() -> Self`
- `ChunkNodeData::with_config(config: ChunkConfig) -> Self`
- `ChunkNodeData::from_nodes<F>(nodes: &[NodePoint], flags_fn: F, config: ChunkConfig) -> Self`
  where `F: Fn(u64) -> u32`

**Methods**:
- `get_chunk_data(&self, chunk_id: ChunkId) -> &[NodeHotData]`
- `get_node_data(&self, chunk_id: ChunkId, node_id: u64) -> Option<&NodeHotData>`
- `statistics(&self) -> ChunkNodeDataStats`
- `memory_usage_bytes(&self) -> usize`

---

### `NodeHotData`

Compact node record for cache-friendly access.

```rust
#[repr(C)]
pub struct NodeHotData {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub flags: u32,
}
```

**Size**: 24 bytes (vs 72 bytes for full NodeRec).

**Methods**:
- `NodeHotData::new(id: u64, x: f32, y: f32, z: f32, flags: u32) -> Self`
- `NodeHotData::from_node_point(node: &NodePoint, flags: u32) -> Self`
- `distance_squared(&self, other: &NodeHotData) -> f32`

---

## Utility Functions

### `chunk_for_point`

```rust
pub fn chunk_for_point(x: f32, y: f32, z: f32, chunk_size: f32) -> ChunkId
```

Computes chunk ID from world coordinates.

### `chunk_for_node`

```rust
pub fn chunk_for_node(node: &NodePoint, chunk_size: f32) -> ChunkId
```

Computes chunk ID for a node.

---

## Statistics Types

### `ChunkStatistics`

```rust
pub struct ChunkStatistics {
    pub chunk_count: usize,
    pub total_nodes: usize,
    pub avg_nodes_per_chunk: f64,
    pub max_nodes_in_chunk: usize,
    pub min_nodes_in_chunk: usize,
}
```

### `ChunkPhysicalStats`

```rust
pub struct ChunkPhysicalStats {
    pub chunk_count: usize,
    pub total_nodes: usize,
    pub avg_nodes_per_chunk: f64,
}
```

### `ChunkNodeDataStats`

```rust
pub struct ChunkNodeDataStats {
    pub chunk_count: usize,
    pub total_nodes: usize,
    pub avg_nodes_per_chunk: f64,
    pub memory_bytes: usize,
}
```

---

## Re-exports

The following are re-exported at crate root for convenience:

```rust
pub use chunk::{chunk_for_node, chunk_for_point, ChunkBounds, ChunkConfig, ChunkId, ChunkIndex, /* ... */};
pub use chunk_node_data::{ChunkNodeData, NodeHotData, /* ... */};
pub use chunk_physical::{ChunkPhysicalLayout, /* ... */};
```

---

## Version

```rust
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
```

Current version: `0.1.0`
