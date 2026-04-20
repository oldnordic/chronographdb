# GeoMetriDB Manual

Practical operator and developer manual for GeoMetriDB.

## What GeoMetriDB Provides

GeoMetriDB is a 3D-native graph database that treats spatial layout and graph connectivity as co-primary properties. It provides:

- **Graph Storage:** Node and edge storage with properties
- **Spatial Indexing:** Octree-based 3D spatial queries
- **Storage New:** Specialized storage (KV cache, blobs, properties, symbols)
- **Pathfinding:** G3-A* algorithm balancing graph and spatial costs
- **MVCC:** Epoch-based snapshot isolation (partial implementation)

**Status:** Research prototype. Storage layer hardened; API layer stable.

## Building

### Prerequisites

- Rust 1.70+
- Cargo
- Linux (tested on Arch Linux)
- For GPU: ROCm 5.0+ (optional)

### Build Commands

```bash
# Standard build
cargo build --release

# With ROCm GPU acceleration
cargo build --release --features rocm-acceleration

# Check only (fast)
cargo check

# Run tests
cargo test

# Run storage tests only
cargo test --lib storage_new
```

## Opening a Database

### Using GeoGraph API (Recommended)

```rust
use geographdb_prototype::GeoGraph;
use std::collections::HashMap;

// Open or create database
let mut graph = GeoGraph::open("./data/my_db")?;

// Get counts
println!("Nodes: {}", graph.node_count());
println!("Edges: {}", graph.edge_count());
```

### Using Store Directly

```rust
use geographdb_prototype::{build_store, Store};

// Build with default configuration
let store = build_store(None)?;

// Or with custom config
use geographdb_prototype::storage_new::StorageConfig;
let config = StorageConfig::high_performance();
let store = build_store(Some(config))?;
```

## Basic Operations

### Inserting Nodes

```rust
use geographdb_prototype::GeoGraph;
use std::collections::HashMap;

let mut graph = GeoGraph::open("./data/my_db")?;

// Simple node
let node_id = graph.insert_node(1.0, 2.0, 3.0, HashMap::new())?;

// Node with properties
let mut props = HashMap::new();
props.insert("name".to_string(), "Node A".to_string());
props.insert("type".to_string(), "sensor".to_string());

let node_id = graph.insert_node(10.0, 20.0, 30.0, props)?;
```

### Retrieving Properties

```rust
let props = graph.get_node_properties(node_id)?;
for (key, value) in props {
    println!("{}: {}", key, value);
}
```

### Inserting Edges

```rust
// Create edge between nodes
graph.insert_edge(node_a_id, node_b_id, 1.0)?;

// Edge with weight
graph.insert_edge(node_a_id, node_c_id, 5.0)?;
```

## Pathfinding

### G3-A* Pathfinding

```rust
use geographdb_prototype::{g3_a_star, Lambda};

// Balanced path (equal weight to graph and geometry)
let path = g3_a_star(
    &store,
    start_node_id,
    goal_node_id,
    Lambda { edge: 0.5, geo: 0.5 },
    1.0  // Optimal search
);

if let Some(node_ids) = path {
    for node_id in node_ids {
        println!("Node: {}", node_id);
    }
}
```

### Lambda Tuning

```rust
// Prioritize spatial locality
let spatial_path = g3_a_star(
    &store,
    start,
    goal,
    Lambda { edge: 0.1, geo: 0.9 },
    1.0
);

// Prioritize graph efficiency
let graph_path = g3_a_star(
    &store,
    start,
    goal,
    Lambda { edge: 0.9, geo: 0.1 },
    1.0
);
```

## Querying

### Spatial Queries

```rust
// Query builder for complex queries
let results = graph.query()
    .spatial_radius([0.0, 0.0, 0.0], 100.0)  // Center, radius
    .execute()?;

for node in results.nodes {
    println!("Node {} at ({}, {}, {})", 
        node.id, node.x, node.y, node.z);
}
```

### Temporal Queries

```rust
// Query nodes active in temporal window
let results = graph.temporal_window(0, 1000)?;
```

### Combined Spatiotemporal

```rust
let results = graph.query()
    .spatial_radius([0.0, 0.0, 0.0], 100.0)
    .temporal_range(0, 1000)
    .execute()?;
```

## Storage New Usage

### Accessing KV Cache Store

For transformer inference workloads:

```rust
use std::sync::Arc;
use std::thread;

// Get KV cache store
if let Some(kv_store) = graph.kv_cache_store() {
    // Clone Arc for thread sharing
    let kv: Arc<_> = kv_store.clone();
    
    // Concurrent reads from multiple threads
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let kv = Arc::clone(&kv);
            thread::spawn(move || {
                let table = kv.get_block_table(1, 0);
                for &block_id in &table {
                    let payload = kv.read_block_payload(block_id).unwrap();
                    // Process payload
                }
            })
        })
        .collect();
    
    for h in handles {
        h.join().unwrap();
    }
}
```

**Note:** Writes require exclusive `&mut self` access.

### Configuration

```rust
use geographdb_prototype::storage_new::StorageConfig;

// From environment variables
let config = StorageConfig::from_env()?;

// Presets
let low_mem = StorageConfig::low_memory();
let high_perf = StorageConfig::high_performance();

// Manual configuration
let config = StorageConfig {
    kv_memory_budget_bytes: 100 * 1024 * 1024,  // 100MB
    blob_memory_budget_bytes: 50 * 1024 * 1024, // 50MB
    allocator_block_size: 4 * 1024,              // 4KB
    blob_compression_level: 3,
    telemetry_enabled: true,
};
config.validate()?;
```

## CLI Usage

### Import CSV Data

```bash
# Import nodes
cargo run --bin geographdb -- import \
    --nodes data/nodes.csv \
    --db-path ./data/my_db

# Import nodes and edges
cargo run --bin geographdb -- import \
    --nodes data/nodes.csv \
    --edges data/edges.csv \
    --db-path ./data/my_db
```

### Rebuild Octree

```bash
cargo run --bin geographdb -- rebuild-octree --db-path ./data/my_db
```

### Run Benchmarks

```bash
# Standard benchmark
cargo run --bin geographdb -- benchmark

# Optimized (lower memory)
GEODB_OPTIMIZED_BENCHMARK=1 cargo run --bin geographdb -- benchmark
```

## Testing

### Running Tests

```bash
# All tests
cargo test

# Storage tests only
cargo test --lib storage_new

# Integration tests
cargo test --test storage_new_integration

# API tests
cargo test --lib api
```

### Expected Results

- Storage tests: 110 passing
- Integration tests: 18 passing
- API tests: 2 passing

### Test Isolation

Use isolated target directory to avoid conflicts:

```bash
CARGO_TARGET_DIR=target_storage_verify cargo test --lib storage_new
```

## Benchmarking

### Available Benchmarks

```bash
# Storage benchmarks
cargo bench --bench storage_new_benchmarks

# KV contention benchmarks
cargo bench --bench kv_contention_benchmarks

# Specific benchmark
cargo bench --bench storage_new_benchmarks "kv_append/1024"
```

### Interpreting Results

```
kv_read_contention/single_thread_baseline
    time:   [9.20 µs 9.21 µs 9.23 µs]

kv_read_contention/concurrent_same_sequence_4_threads
    time:   [126.94 µs 127.33 µs 127.78 µs]
```

The 13.8x slowdown (127/9.2) shows RwLock contention when multiple threads read the same sequence.

## Troubleshooting

### "Cannot allocate memory" in Benchmarks

**Symptom:** Benchmarks fail with "Cannot allocate memory (os error 12)"

**Cause:** Mmap region exhaustion under heavy concurrent allocation

**Fix:**
- Run benchmarks individually
- Reduce sample size: `--sample-size 10`
- This is a benchmark environment issue; tests pass reliably

### Test Timeouts

**Symptom:** Tests timeout or run slowly

**Fix:**
- Use release mode: `cargo test --release`
- Run specific test: `cargo test test_name`
- Use isolated target dir

### GPU Not Available

**Symptom:** ROCm initialization fails

**Expected:** GPU support requires:
- AMD GPU with ROCm support
- ROCm 5.0+ installed
- `--features rocm-acceleration` build flag

**Fallback:** CPU implementation is always available

### Property Storage Failures

**Symptom:** `store_node_properties` fails

**Check:**
- Node ID is not 0 (ID 0 is invalid)
- Property store is initialized
- Blob store has space

## Development Guidelines

### Adding Nodes

Use `insert_node` for application code. `add_test_node` is for testing only.

### Thread Safety

- `GeoGraph` is not `Send`/`Sync` by default
- Wrap in `Arc<Mutex<GeoGraph>>` for sharing
- Better: Clone `Arc<KvCacheStore>` for concurrent reads

### Error Handling

GeoMetriDB uses `anyhow` for errors:

```rust
use anyhow::Result;

fn my_function() -> Result<()> {
    let graph = GeoGraph::open("./data/db")?;
    let node_id = graph.insert_node(1.0, 2.0, 3.0, HashMap::new())?;
    Ok(())
}
```

### Documentation

Refer to:
- `docs/API.md` - API reference
- `docs/ARCHITECTURE.md` - System architecture
- `docs/INVARIANTS.md` - Engineering invariants
- `docs/ALGORITHMS.md` - Algorithm inventory
- `docs/BENCHMARKS.md` - Benchmark documentation

## Current Limits

1. **MVCC:** Partial implementation
2. **Distributed:** Single-node only
3. **Query Language:** No SQL-like query language (Rust API only)
4. **Concurrent Writes:** Not supported by design
5. **GPU:** ROCm only (no CUDA)

## Version

This manual documents GeoMetriDB as of the storage hardening phase completion.
