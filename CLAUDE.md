# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

GeoMetriDB is a **3D-native graph database research prototype** that treats spatial layout and graph connectivity as co-primary properties. It combines graph storage with octree-based spatial indexing and the G3-A* pathfinding algorithm.

**Status:** Research prototype - Storage layer hardened (110 storage tests + 18 integration tests passing)

## Workspace Structure

This is a Cargo workspace with 5 crates:

```
geometric_db_concept/
├── crates/
│   ├── geographdb_prototype/     # Main database implementation
│   ├── memoria_spatial_core/     # Spatial types (chunk, octree, Morton encoding)
│   ├── memoria_geodb_core/       # Memoria-specific wrapper around GeoMetriDB storage
│   ├── geometridb_swarm_infrastructure/  # P2P/swarm infrastructure
│   └── geographdb_ffi/           # FFI bindings
```

**Primary crate:** `crates/geographdb_prototype` - Contains the Store, GeoGraph API, and storage_new layer

## Architecture Layers

```
Application → GeoGraph API → Store → Storage Manager → storage_new
```

- **storage_new:** Hardened storage primitives (KV cache, blob store, property store, symbol store)
- **Store:** Main database handle, owns storage components, provides public interface
- **GeoGraph API:** High-level API (`GeoGraph::open()`, `insert_node()`, `query()`)
- **Spatial indexing:** Octree (variable-depth) and chunk partitioning (fixed-size 64³ cubes)

**Key invariant:** API layer must use Store public methods only - no bypass to internals

## Common Commands

### Building

```bash
# Standard build
cargo build --release

# With ROCm GPU acceleration (requires ROCm 5.0+)
cargo build --release --features rocm-acceleration

# Check only (fast)
cargo check

# Clean build from scratch
cargo clean
```

### Testing

```bash
# All tests
cargo test

# Storage layer tests (110 tests)
cargo test --lib storage_new

# Integration tests (18 tests)
cargo test --test storage_new_integration

# API tests
cargo test --lib api

# Single test with output
cargo test test_name -- --nocapture

# Release mode tests (faster, better backtraces)
cargo test --release

# Isolated target directory (avoid cache conflicts)
CARGO_TARGET_DIR=target_test cargo test --lib storage_new
```

### Benchmarking

```bash
# All benchmarks
cargo bench

# Specific benchmark
cargo bench --bench storage_new_benchmarks
cargo bench --bench kv_contention_benchmarks

# Single benchmark
cargo bench --bench storage_new_benchmarks "kv_append/1024"
```

### Running

```bash
# Main CLI
cargo run --bin geographdb

# Optimized binary (lower memory)
cargo run --bin geographdb_optimized

# Import CSV data
cargo run --bin geographdb -- import --nodes data/nodes.csv --db-path ./data/my_db
```

## Key Source Locations

**Entry points:**
- `crates/geographdb_prototype/src/lib.rs` - Main library, Store struct
- `crates/geographdb_prototype/src/api/mod.rs` - GeoGraph public API

**Storage layer:**
- `crates/geographdb_prototype/src/storage_new/` - Hardened storage primitives
  - `kv_store.rs` - KV cache for transformer inference
  - `blob_store.rs` - Content-addressed blob storage with GC
  - `property_store.rs` - Node property storage
  - `symbol_store.rs` - Code symbol storage

**Spatial indexing:**
- `crates/geographdb_prototype/src/spatial/octree.rs` - Octree spatial index
- `crates/memoria_spatial_core/src/` - Canonical spatial types (chunk, Morton encoding)

**Pathfinding:**
- `crates/geographdb_prototype/src/graph_algorithms.rs` - G3-A* implementation

**Tests:**
- `crates/geographdb_prototype/src/storage_new/hardening_tests.rs` - 110 storage tests
- `crates/geographdb_prototype/tests/storage_new_integration.rs` - 18 integration tests

## Concurrency Model

**Read operations:** Most are concurrent-safe via internal `RwLock`
- `KvCacheStore::get_block()` - Concurrent reads
- `KvCacheStore::read_block_payload()` - Concurrent reads
- `Store::node_count()` / `edge_count()` - Atomic operations

**Write operations:** Require exclusive access (`&mut self`)
- `Store::add_test_node()` - `&mut self`
- `KvCacheStore::append_block()` - `&mut self`

**Thread sharing:** Storage components exposed via `Arc<T>` for sharing across threads

## Code Conventions

**Naming:**
- Files: `snake_case.rs`
- Functions: `snake_case`
- Types: `PascalCase`
- Constants: `SCREAMING_SNAKE_CASE`

**Error handling:**
- Primary pattern: `anyhow::Result<T>`
- Use `.context()` for adding error context
- `?` operator for error propagation

**Re-exports:** Every module's `mod.rs` re-exports public types

**Lock ordering (debug builds):**
```
TxManager (0) -> WAL (1) -> Manifest (2) -> MVCC (3) -> Stores (4) -> Spatial (5)
```

## Storage New Layer

The storage_new layer provides specialized storage:

| Component | Purpose | Concurrency |
|-----------|---------|-------------|
| `KvCacheStore` | Transformer KV cache with prefix sharing | Read: concurrent via RwLock, Write: exclusive |
| `BlobStore` | Content-addressed blob storage with GC | Read: concurrent, Write: exclusive |
| `PropertyStore` | Node property storage | Read: concurrent, Write: exclusive |
| `SymbolStore` | Code symbol storage | Read: concurrent, Write: exclusive |

**Configuration:**
```rust
use geographdb_prototype::storage_new::StorageConfig;

let config = StorageConfig::high_performance();
let store = build_store(Some(config))?;
```

## API Usage

```rust
use geographdb_prototype::GeoGraph;
use std::collections::HashMap;

// Open database
let mut graph = GeoGraph::open("./data/my_db")?;

// Insert node
let node_id = graph.insert_node(1.0, 2.0, 3.0, HashMap::new())?;

// Get properties
let props = graph.get_node_properties(node_id)?;

// Spatial query
let results = graph.query()
    .spatial_radius([0.0, 0.0, 0.0], 100.0)
    .execute()?;
```

## Documentation

- `MANUAL.md` - Operator/developer manual
- `docs/ARCHITECTURE.md` - System architecture
- `docs/API.md` - API reference
- `docs/INVARIANTS.md` - Engineering invariants
- `docs/ALGORITHMS.md` - Algorithm inventory

## Hardware Requirements

**Minimum:**
- x86_64 CPU with AVX2
- 4GB RAM
- Linux

**For GPU:**
- AMD GPU with ROCm support
- ROCm 5.0+
- 16GB RAM recommended

## Current Limits

- MVCC: Partial implementation
- Concurrent writes: Not supported (by design)
- Distributed: Single-node only
- GPU: ROCm only (no CUDA)
- Query language: Rust API only (no SQL-like language)

## Version

This documents GeoMetriDB as of 2026-04-20. Storage layer hardened, API stable, 128 total tests passing.
