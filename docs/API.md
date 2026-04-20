# GeoMetriDB API Reference

## Overview

This document describes the public API surface of GeoMetriDB as implemented. All claims are backed by code, tests, and benchmarks in the repository.

## Module Structure

```
geographdb_prototype
├── storage_new          # Storage layer (hardened)
├── Store               # Main database handle
├── GeoGraph            # High-level API
└── graph_algorithms    # Algorithm implementations
```

---

## storage_new Module

Low-level storage primitives. This module is logically hardened and tested.

### Public Types

#### `KvCacheStore`
Location: `storage_new::kv_store`

Paged KV cache for transformer inference workloads with prefix sharing and fork support.

**Concurrent Access Contract:**
- Read operations (`&self`): concurrent-safe via internal `RwLock`
- Write operations (`&mut self`): require exclusive access
- Concurrent read+write not supported by design

**Public Methods:**

```rust
/// Open or create a KV cache store
pub fn open<P: AsRef<Path>>(path: P, memory_budget: usize) -> Result<Self>

/// Append a block to a sequence
pub fn append_block(&mut self, sequence_id: u64, data: &[u8], meta: KvAppendMeta) -> Result<BlockId>

/// Read block payload data
pub fn read_block_payload(&self, block_id: BlockId) -> Result<Vec<u8>>

/// Get block table for a sequence and layer
pub fn get_block_table(&self, sequence_id: u64, layer_id: u16) -> Vec<BlockId>

/// Get a specific block (returns cloned record)
pub fn get_block(&self, block_id: BlockId) -> Option<KvBlockRec>

/// Query KV blocks for a sequence across layer range
pub fn query_kv_for_sequence(
    &self,
    sequence_id: u64,
    layer_range: RangeInclusive<u16>,
) -> Result<Vec<KvQueryResult>>

/// Pin a prefix (prevent eviction)
pub fn pin_prefix(&mut self, sequence_id: u64, layer_id: u16, upto_logical_block: u32) -> Result<()>

/// Fork a sequence from parent
pub fn fork_sequence(&mut self, parent_sequence_id: u64, split_at_block: u32) -> Result<u64>

/// Evict cold blocks
pub fn evict_cold(&mut self, target_bytes: usize) -> Result<usize>

/// Flush to disk
pub fn flush(&self) -> Result<()>
```

#### `BlobStore`
Location: `storage_new::blob_store`

Content-addressed blob storage with deduplication, compression, and reference counting.

**Public Methods:**

```rust
/// Open or create blob store
pub fn open<P: AsRef<Path>>(path: P) -> Result<Self>

/// Store data, returns blob ID
pub fn store(&self, data: &[u8], compress: bool) -> Result<u64>

/// Retrieve blob by ID
pub fn get(&self, blob_id: u64) -> Result<Vec<u8>>

/// Check if blob exists
pub fn contains(&self, blob_id: u64) -> bool

/// Retain reference to blob
pub fn retain(&self, blob_id: u64) -> Result<()>

/// Release reference to blob
pub fn release(&self, blob_id: u64) -> Result<()>

/// Garbage collect unreferenced blobs
pub fn gc_collect(&self, providers: &[&dyn BlobReferenceProvider]) -> Result<BlobGcReport>
```

#### `PropertyStore`
Location: `storage_new::property_store`

Node property storage with blob-backed values.

**Public Methods:**

```rust
/// Open property store
pub fn open<P: AsRef<Path>>(
    path: P,
    blob_store: Arc<BlobStore>,
    side_table: Arc<NodeSideTable>,
) -> Result<Self>

/// Store properties for a node
pub fn store_properties(
    &self,
    node_id: u64,
    properties: &HashMap<String, String>,
) -> Result<()>

/// Get properties for a node
pub fn get_properties(&self, node_id: u64) -> Result<HashMap<String, String>>

/// Check if node has properties
pub fn has_properties(&self, node_id: u64) -> bool
```

#### `SymbolStore`
Location: `storage_new::symbol_store`

Symbol table for code entities (functions, variables, types).

**Public Methods:**

```rust
/// Open symbol store
pub fn open<P: AsRef<Path>>(
    path: P,
    blob_store: Arc<BlobStore>,
    side_table: Arc<NodeSideTable>,
) -> Result<Self>

/// Insert a symbol
pub fn insert_symbol(
    &self,
    node_id: u64,
    name: &str,
    kind: SymbolKind,
    visibility: Visibility,
    file_path: &str,
    line: u32,
    column: u32,
    content: Option<&str>,
    docstring: Option<&str>,
    body: Option<&str>,
) -> Result<SymbolRec>

/// Get symbol by ID
pub fn get_symbol(&self, symbol_id: u64) -> Result<SymbolRec>

/// Find symbols by name hash
pub fn find_by_name_hash(&self, name_hash: u64) -> Vec<SymbolRec>

/// Find symbols by node ID
pub fn find_by_node(&self, node_id: u64) -> Vec<SymbolRec>
```

#### `StorageConfig`
Location: `storage_new::config`

Configuration for storage components.

```rust
pub struct StorageConfig {
    pub kv_memory_budget_bytes: usize,
    pub blob_memory_budget_bytes: usize,
    pub allocator_block_size: usize,
    pub blob_compression_level: i32,
    pub telemetry_enabled: bool,
}

impl StorageConfig {
    pub fn from_env() -> Result<Self>
    pub fn default() -> Self
    pub fn low_memory() -> Self
    pub fn high_performance() -> Self
    pub fn validate(&self) -> Result<()>
}
```

---

## Store API

The `Store` is the main database handle.

### Construction

```rust
/// Build store with default configuration
pub fn build_store(storage_config: Option<StorageConfig>) -> Result<Store>

/// Build optimized store (lower memory usage)
pub fn build_optimized_store(storage_config: Option<StorageConfig>) -> Result<Store>
```

### Node Operations

```rust
/// Get node at index
pub fn node_at(&self, idx: usize) -> &NodeRec

/// Add test node (not for production use)
pub fn add_test_node(&mut self, node: NodeRec) -> Result<u64>

/// Get node count
pub fn node_count(&self) -> usize

/// Store node properties
pub fn store_node_properties(
    &self,
    node_id: u64,
    properties: &HashMap<String, String>,
) -> Result<()>

/// Get node properties
pub fn get_node_properties(&self, node_id: u64) -> Result<HashMap<String, String>>
```

### Edge Operations

```rust
/// Add edge between nodes
pub fn add_edge(&mut self, src_id: u64, dst_id: u64, weight: f32) -> Result<()>

/// Get edge count
pub fn edge_count(&self) -> usize
```

### Spatial Queries

```rust
/// Query nodes within radius
pub fn near_query(&self, center: Vec3, radius: f32) -> Vec<u64>

/// Query nodes in bounding box
pub fn range_query(&self, min: Vec3, max: Vec3) -> Vec<u64>

/// Query spatiotemporal window
pub fn query_window(&self, epoch_range: (u64, u64)) -> Result<Vec<NodeVersion>>

/// Query temporal + spatial combined
pub fn query_nodes_temporal_spatial(
    &self,
    center: Vec3,
    radius: f32,
    start_epoch: u64,
    end_epoch: u64,
) -> Result<Vec<NodeRec>>
```

### Storage New Access

```rust
/// Access KV cache store (concurrent-safe reads)
pub fn kv_cache_store(&self) -> Option<&Arc<KvCacheStore>>

/// Access property store
pub fn property_store(&self) -> Option<&Arc<PropertyStore>>

/// Access blob store
pub fn blob_store(&self) -> Option<&Arc<BlobStore>>

/// Access symbol store
pub fn symbol_store(&self) -> Option<&Arc<SymbolStore>>
```

### Octree Management

```rust
/// Rebuild octree from LSTS slices
pub fn rebuild_octree_from_lsts(&mut self) -> Result<()>
```

---

## GeoGraph API

High-level ergonomic API for application developers.

### Construction

```rust
/// Open or create database at path
pub fn open(path: &str) -> Result<GeoGraph>
```

### Node Operations

```rust
/// Insert a new node with 3D coordinates and properties
pub fn insert_node(
    &mut self,
    x: f32,
    y: f32,
    z: f32,
    properties: HashMap<String, String>,
) -> Result<u64>

/// Get node properties
pub fn get_node_properties(&self, node_id: u64) -> Result<HashMap<String, String>>

/// Get node count
pub fn node_count(&self) -> usize
```

### Edge Operations

```rust
/// Insert edge between nodes
pub fn insert_edge(&mut self, src: u64, dst: u64, weight: f32) -> Result<()>

/// Get edge count
pub fn edge_count(&self) -> usize
```

### Queries

```rust
/// Start building a query
pub fn query(&self) -> QueryBuilder

/// Get temporal window
pub fn temporal_window(&self, start_epoch: u64, end_epoch: u64) -> Result<QueryResults>

/// Rebuild octree from LSTS
pub fn rebuild_octree_from_lsts(&mut self) -> Result<()>
```

### Storage Access

```rust
/// Access KV cache store
pub fn kv_cache_store(&self) -> Option<&Arc<KvCacheStore>>
```

---

## Graph Algorithms

### Pathfinding

#### `g3_a_star`
Geometric-Graph A* pathfinding balancing graph connectivity and spatial distance.

```rust
pub fn g3_a_star(
    store: &Store,
    start: u64,
    goal: u64,
    lambda: Lambda,      // Weight between edge cost and geometric cost
    heuristic_weight: f32,
) -> Option<Vec<u64>>
```

#### `vfbfs`
Voxel-Frontier BFS traversal.

```rust
pub fn vfbfs(store: &Store, start_idx: usize) -> Vec<u64>
```

### Other Algorithms

The following algorithm structures exist in `graph_algorithms.rs`:

- `BetweennessCentrality` - Centrality computation
- `ConnectedComponents` - Component detection
- `MultiTargetPathPlanner` - Multi-target path planning
- `KnnGraph` - k-Nearest Neighbor graph operations
- `ArticulationPoints` - Critical node detection

**Status Note:** Algorithm implementations vary in completeness. Refer to test coverage and source code for specific capabilities.

---

## Query Builder API

Fluent interface for spatiotemporal queries.

```rust
impl QueryBuilder {
    pub fn temporal_range(self, start_epoch: u64, end_epoch: u64) -> Self
    pub fn spatial_radius(self, center: [f32; 3], radius: f32) -> Self
    pub fn spatial_box(self, min: [f32; 3], max: [f32; 3]) -> Self
    pub fn execute(self) -> Result<QueryResults>
}
```

---

## Invariants and Guarantees

### Storage New

**KV Cache:**
- Concurrent reads are safe via `RwLock<HashMap<...>>`
- Writes require exclusive `&mut self` access
- `get_block` returns cloned data (not reference)

**Blob Store:**
- Content-addressed deduplication
- Reference counting for GC
- Tombstoned records stay in files (physical deletion deferred)

**Property Store:**
- Node properties stored via blob store
- Side table for small-value optimization

### API Layer

- `GeoGraph` API methods no longer bypass Store internals
- `node_count()` and `edge_count()` use Store public interface
- `kv_cache_store()` exposes concurrent-safe access

---

## Known Limitations

1. **KV Write Concurrency:** Write operations require `&mut self`; concurrent writes not supported
2. **Benchmark Environment:** Some benchmarks fail with mmap exhaustion under heavy concurrent allocation (tests pass reliably)
3. **GPU Acceleration:** ROCm support requires feature flag and hardware
4. **MVCC:** Partial implementation - some modes experimental

---

## Version

This API reference documents GeoMetriDB as of the storage hardening phase completion.
