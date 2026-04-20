# Memoria Spatial Core — Manual

## Overview

This manual describes how to use the `memoria_spatial_core` internal crate
within Memoria.

## Setup

### 1. Path Dependency

Add to your `Cargo.toml`:

```toml
[dependencies]
memoria_spatial_core = { path = "path/to/crates/memoria_spatial_core" }
```

### 2. Import

```rust
use memoria_spatial_core::{
    NodePoint, ChunkId, ChunkIndex, ChunkConfig,
    ChunkPhysicalLayout, ChunkNodeData, NodeHotData,
};
```

## Basic Usage

### Creating a Chunk Index

```rust
// Create nodes with positions
let nodes = vec![
    NodePoint::new(1, 10.0, 20.0, 30.0),
    NodePoint::new(2, 15.0, 25.0, 35.0),
    // ...
];

// Build chunk index (groups nodes by chunk)
let config = ChunkConfig::default(); // 64-unit chunks
let chunk_index = ChunkIndex::from_nodes(&nodes, config);
```

### Chunk Assignment

```rust
// Get chunk for a specific node
let chunk_id = chunk_index.get_chunk_for_node(node_id);

// Or compute directly from coordinates
let chunk_id = memoria_spatial_core::chunk_for_point(x, y, z, 64.0);
```

### Querying Nodes in a Chunk

```rust
// Get all nodes in a specific chunk
let node_ids = chunk_index.get_nodes_in_chunk(chunk_id);

// Get nodes in chunk + neighbors (3×3×3 region)
let with_neighbors = chunk_index.get_nodes_in_chunk_with_neighbors(chunk_id);
```

### Building Physical Layout

```rust
// Create cache-efficient physical layout from chunk index
let physical = ChunkPhysicalLayout::from_chunk_index(&chunk_index);

// Get sorted slice of node IDs for a chunk
let node_ids = physical.get_chunk_slice(chunk_id);
```

### Building Node Data Colocation

```rust
// Build contiguous node data storage
let node_data = ChunkNodeData::from_nodes(&nodes, |_| 0, config);

// Access hot data for a chunk
let hot_data = node_data.get_chunk_data(chunk_id);
```

## Performance Characteristics

| Operation | Typical Latency | Scaling |
|-----------|-----------------|---------|
| Chunk assignment | 20 ns | O(1) |
| Node→chunk lookup | 50 ns | O(1) |
| Single chunk query | 30 ns | O(1) |
| 3×3×3 neighborhood | 20 µs @ 1M nodes | O(1) |
| Chunk index build | 87 ms @ 1M nodes | O(n) |
| Physical layout build | 0.4 ms @ 1M nodes | O(n) |
| Node data build | 15 ms @ 1M nodes | O(n) |
| Full reopen | 7.7 ms @ 100K nodes | O(n) |

## Memory Usage

| Structure | Overhead | Notes |
|-----------|----------|-------|
| ChunkIndex | ~96 bytes/node | Includes HashMaps |
| ChunkPhysicalLayout | ~8 bytes/node | Sorted ID slices |
| ChunkNodeData | ~24 bytes/node | NodeHotData records |

## Testing

```bash
# Run unit tests
cargo test -p memoria_spatial_core

# Run with release optimizations
cargo test -p memoria_spatial_core --release
```

## Limitations

- **In-memory only**: All structures are in-memory; no persistence
- **Rebuild required**: Must rebuild from source data on load
- **Single-writer**: No built-in concurrency control
- **Chunk size fixed**: Set at creation time (default 64 units)

## When to Use

Use this crate when Memoria needs:
- Fast spatial locality queries
- Cache-efficient chunk-local iteration
- Memory-efficient hot-path node storage
- O(1) chunk assignment from 3D coordinates

Do not use for:
- Persistent storage (use a real database)
- Concurrent write-heavy workloads (add your own sync)
- Geographic/lat-lon coordinates (designed for Cartesian 3D)

## See Also

- `docs/API.md` — Complete API reference
- `docs/INVARIANTS.md` — Critical behavioral guarantees
- `docs/BENCHMARKS.md` — Detailed performance data
