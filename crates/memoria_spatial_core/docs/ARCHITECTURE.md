# Architecture

## Overview

`memoria_spatial_core` provides spatial locality primitives extracted from GeoMetriDB.
It is designed as a minimal, focused crate for Memoria's spatial indexing needs.

## Origin

This crate was extracted from the `geometric_db_concept` project (GeoMetriDB) to:
- Provide Memoria with a stable spatial substrate
- Avoid dragging in the full database implementation
- Maintain a clear internal-only boundary

## Layer Structure

```
┌─────────────────────────────────────────────────────────────┐
│                     Memoria Consumer                         │
│                   (your application code)                    │
└─────────────────────────────────────────────────────────────┘
                              │
                              ▼
┌─────────────────────────────────────────────────────────────┐
│  NodeHotData  │  ChunkPhysicalLayout  │  ChunkNodeData     │
│  (24 bytes)   │  (sorted IDs)         │  (contiguous data) │
├─────────────────────────────────────────────────────────────┤
│                    ChunkIndex                               │
│         (HashMap<ChunkId, Vec<NodeId>>)                     │
├─────────────────────────────────────────────────────────────┤
│                   NodePoint                                 │
│              (id + x/y/z coordinates)                       │
└─────────────────────────────────────────────────────────────┘
```

## Data Flow

### Building Spatial Index

```
NodePoint[] ──► ChunkIndex::from_nodes() ──► ChunkIndex
                                                  │
                                                  ▼
                                    ChunkPhysicalLayout::from_chunk_index()
                                                  │
                                                  ▼
                                    ChunkNodeData::from_nodes() or ::from_physical_layout()
```

### Query Flow

```
Query coordinates ──► chunk_for_point() ──► ChunkId
                                                  │
                    ┌─────────────────────────────┼─────────────────────────────┐
                    ▼                             ▼                             ▼
            chunk_index.get_          physical.get_              node_data.get_
            nodes_in_chunk()          chunk_slice()              chunk_data()
```

## Module Responsibilities

### `chunk`

**Purpose**: Core spatial partitioning

**Key Types**:
- `ChunkId`: 3D integer grid identifier
- `ChunkIndex`: Node-to-chunk mapping (HashMap-based)
- `ChunkConfig`: Partitioning parameters

**Invariants**:
- Chunk assignment is deterministic and O(1)
- Negative coordinates use floor semantics
- Each node belongs to exactly one chunk

### `chunk_physical`

**Purpose**: Cache-efficient chunk-local access

**Key Types**:
- `ChunkPhysicalLayout`: Sorted node ID slices per chunk

**Invariants**:
- Node IDs within each chunk are sorted
- Slices are contiguous for cache prefetching
- Derived from ChunkIndex (can be rebuilt)

### `chunk_node_data`

**Purpose**: Hot-path node data colocation

**Key Types**:
- `NodeHotData`: Compact 24-byte node record
- `ChunkNodeData`: Chunk-grouped hot data

**Invariants**:
- NodeHotData is 24 bytes (cache-line friendly)
- Data is contiguous within each chunk
- Can be built from nodes or from physical layout

## Memory Layout

### ChunkIndex

```
ChunkIndex {
    chunks: HashMap<ChunkId, Vec<u64>>,      // ~24 bytes/entry + Vec overhead
    node_to_chunk: HashMap<u64, ChunkId>,    // ~16 bytes/entry
}
```

**Total**: ~96 bytes/node (including HashMap overhead)

### ChunkPhysicalLayout

```
ChunkPhysicalLayout {
    chunk_nodes: HashMap<ChunkId, Vec<u64>>, // 8 bytes/node + HashMap overhead
}
```

**Total**: ~32 bytes/node

### ChunkNodeData

```
ChunkNodeData {
    chunk_data: HashMap<ChunkId, Vec<NodeHotData>>,
}

NodeHotData {
    id: u64,      // 8 bytes
    x: f32,       // 4 bytes
    y: f32,       // 4 bytes
    z: f32,       // 4 bytes
    flags: u32,   // 4 bytes
}                 // = 24 bytes total
```

**Total**: ~24-30 bytes/node

## Concurrency Model

This crate provides **no built-in concurrency control**:

- Structures are `Send` and `Sync` (if contents are)
- No internal locking
- No transaction support
- No MVCC

**Memoria must add its own synchronization** if concurrent access is needed.

## Persistence Model

**No persistence**: All structures are in-memory only.

To persist, Memoria must:
1. Save source data (NodePoint list) to storage
2. Rebuild spatial structures on load

**Reopen cost** (post-optimization):
- 10K nodes: ~0.83 ms
- 100K nodes: ~7.7 ms
- 1M nodes: ~87 ms (chunk index) + ~15 ms (node data)

## Dependencies

Minimal external dependencies:
- `glam`: 3D vector types
- `bytemuck`: Zero-copy struct casting
- `serde`: Serialization support
- `parking_lot`: Synchronization primitives (for HashMap)

No database, no storage, no networking.

## Integration with GeoMetriDB

This crate is a **subset** of the original GeoMetriDB spatial module:

| Component | In This Crate | In GeoMetriDB |
|-----------|--------------|---------------|
| Chunking | ✅ | ✅ |
| Physical Layout | ✅ | ✅ |
| Node Data Colocation | ✅ | ✅ |
| Octree | ❌ | ✅ |
| Storage Backend | ❌ | ✅ |
| MVCC | ❌ | ✅ |
| WAL | ❌ | ✅ |

GeoMetriDB can consume this crate via path dependency if desired, or maintain
its own copy of the code.

## Design Decisions

### Why Extract?

1. **Stability**: Memoria gets a stable API without GeoMetriDB churn
2. **Minimal Surface**: Only spatial primitives, no database baggage
3. **Internal Boundary**: Clear `publish = false` separation

### Why These Types?

- `NodePoint`: Minimal input for spatial indexing
- `ChunkIndex`: O(1) lookup, flexible updates
- `ChunkPhysicalLayout`: Cache-efficient iteration
- `ChunkNodeData`: Hot-path data locality

### Why No Persistence?

Persistence belongs at the Memoria level. This crate provides the in-memory
structures; Memoria decides how to serialize and store.

## Future Considerations

Potential additions (if Memoria needs them):
- SIMD-optimized chunk operations
- Lazy chunk materialization
- Compressed chunk storage
- Spatial query predicates (range, radius)

These would be added only with proven need and benchmark evidence.
