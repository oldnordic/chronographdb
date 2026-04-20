# Invariants

Critical behavioral guarantees and constraints.

## Chunk Assignment

### Invariant: Deterministic Assignment

For any given `(x, y, z)` coordinates and `chunk_size`, `chunk_for_point()`
returns the **same** `ChunkId` every time.

```rust
let c1 = chunk_for_point(x, y, z, 64.0);
let c2 = chunk_for_point(x, y, z, 64.0);
assert_eq!(c1, c2); // Always true
```

**Rationale**: Enables consistent spatial indexing across sessions.

### Invariant: Floor Semantics for Negative Coordinates

Negative coordinates use floor division, not truncation:

```rust
chunk_for_point(-1.0, 0.0, 0.0, 64.0) == ChunkId::new(-1, 0, 0)
// NOT ChunkId::new(0, 0, 0)
```

**Rationale**: Minecraft-style chunking; no seam at origin.

### Invariant: Exclusive Upper Bound

A chunk with bounds `[min, max)` contains points where:
- `x >= min.x && x < max.x`
- `y >= min.y && y < max.y`
- `z >= min.z && z < max.z`

**Rationale**: Prevents point from belonging to multiple chunks.

---

## ChunkIndex

### Invariant: One Chunk Per Node

Each node ID appears in **exactly one** chunk's node list.

```rust
// After insertion:
let chunk = index.get_chunk_for_node(node_id).unwrap();
let nodes = index.get_nodes_in_chunk(chunk);
assert!(nodes.contains(&node_id));

// After move (re-insert at new position):
let new_chunk = index.insert(&NodePoint::new(node_id, new_x, new_y, new_z));
// node_id is removed from old_chunk, added to new_chunk
```

**Rationale**: Maintains spatial consistency.

### Invariant: Node-to-Chunk Map Consistency

`node_to_chunk` and `chunks` are kept in sync:

```rust
if let Some(chunk) = index.get_chunk_for_node(id) {
    assert!(index.get_nodes_in_chunk(chunk).contains(&id));
}
```

**Rationale**: Enables O(1) node→chunk lookup.

---

## ChunkPhysicalLayout

### Invariant: Sorted Node IDs

Within each chunk, node IDs are sorted in ascending order:

```rust
let slice = physical.get_chunk_slice(chunk_id);
assert!(slice.windows(2).all(|w| w[0] < w[1]));
```

**Rationale**: Enables binary search, cache prefetching, SIMD potential.

### Invariant: Derived (Reproducible)

`ChunkPhysicalLayout` can be rebuilt from `ChunkIndex`:

```rust
let physical1 = ChunkPhysicalLayout::from_chunk_index(&index);
let physical2 = ChunkPhysicalLayout::from_chunk_index(&index);
// physical1 and physical2 are equivalent
```

**Rationale**: No loss of information; safe to rebuild.

---

## ChunkNodeData

### Invariant: NodeHotData Size

`NodeHotData` is exactly 24 bytes:

```rust
assert_eq!(std::mem::size_of::<NodeHotData>(), 24);
```

**Layout**:
- `id: u64` — 8 bytes (offset 0)
- `x: f32` — 4 bytes (offset 8)
- `y: f32` — 4 bytes (offset 12)
- `z: f32` — 4 bytes (offset 16)
- `flags: u32` — 4 bytes (offset 20)

**Rationale**: Fits in 1.5 cache lines; amenable to SIMD loads.

### Invariant: Sorted by ID Within Chunk

Node data within each chunk is sorted by `NodeHotData.id`:

```rust
let data = node_data.get_chunk_data(chunk_id);
assert!(data.windows(2).all(|w| w[0].id < w[1].id));
```

**Rationale**: Matches `ChunkPhysicalLayout` ordering; enables join operations.

---

## Memory Safety

### Invariant: No Unsafe in Public API

All public APIs are safe Rust. Internal unsafe (if any) is encapsulated.

### Invariant: POD Types

`NodeHotData` implements `bytemuck::Pod` and `Zeroable`:

```rust
unsafe impl Pod for NodeHotData {}
unsafe impl Zeroable for NodeHotData {}
```

**Rationale**: Enables zero-copy serialization, memory-mapped access.

---

## Concurrency (Lack Thereof)

### Invariant: No Internal Synchronization

`ChunkIndex`, `ChunkPhysicalLayout`, and `ChunkNodeData` have **no internal
locking**:

```rust
// This is NOT thread-safe:
let index = ChunkIndex::new();
thread::spawn(|| index.insert(&node)); // Undefined behavior!
```

**Memoria must provide external synchronization.**

### Invariant: Send + Sync

Types are `Send` and `Sync` when contents are:

```rust
impl Send for ChunkIndex where ChunkId: Send, Vec<u64>: Send {}
impl Sync for ChunkIndex where ChunkId: Sync, Vec<u64>: Sync {}
```

**Rationale**: Can be shared across threads if properly synchronized.

---

## Performance Bounds

### Invariant: Chunk Assignment is O(1)

```rust
// Time complexity does not depend on node count
let chunk = chunk_for_point(x, y, z, size); // Always O(1)
```

### Invariant: Node Lookup is O(1) Average

```rust
// HashMap-based lookup
let chunk = index.get_chunk_for_node(id); // O(1) avg, O(n) worst
```

### Invariant: Chunk Data Access is O(1)

```rust
// Direct slice access
let nodes = physical.get_chunk_slice(chunk_id); // O(1)
let data = node_data.get_chunk_data(chunk_id);   // O(1)
```

---

## Rebuild Assumptions

### Invariant: Reopen Rebuilds From Source

Spatial structures are **derived**, not persisted:

```rust
// After process restart:
let nodes = load_from_disk(); // Memoria's responsibility
let index = ChunkIndex::from_nodes(&nodes, config); // Rebuild
```

**No persistence guarantees** are provided by this crate.

### Invariant: Rebuild is Deterministic

Rebuilding from the same source data produces equivalent structures:

```rust
let index1 = ChunkIndex::from_nodes(&nodes, config);
let index2 = ChunkIndex::from_nodes(&nodes, config);
// index1 and index2 are functionally equivalent
```

---

## What is NOT Guaranteed

### No Persistence

- Structures are in-memory only
- No durability guarantees
- Memoria must handle save/load

### No Concurrency

- No internal locking
- No atomic operations
- Memoria must synchronize

### No Transaction Support

- No rollback capability
- No MVCC
- Each operation takes effect immediately

### No Geographic Correctness

- Cartesian 3D only
- No lat/lon handling
- No ellipsoid math

---

## Version Stability

These invariants apply to version `0.1.0` of this crate. Breaking changes
to these invariants would require a minor version bump at minimum.
