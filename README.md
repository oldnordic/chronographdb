# GeoMetriDB - 3D-Native Graph Database

**Status:** Research Prototype - Storage Layer Hardened

GeoMetriDB is an experimental graph database written in Rust that explores the integration of 3D spatial properties with graph connectivity. This is a research project investigating novel algorithms and architectural patterns.

## What This Project Provides

- **Graph Storage:** Node and edge storage with 3D spatial indexing (Octree)
- **Storage New:** Hardened storage primitives (KV cache, blobs, properties, symbols)
- **Pathfinding:** G3-A* algorithm balancing graph connectivity and geometric distance
- **Concurrent Access:** Thread-safe reads on storage_new (writes require exclusive access)
- **MVCC:** Epoch-based snapshot isolation (partial implementation)

## Current Status

**Storage Layer:** Logically hardened, tested, benchmarked
- 110 storage tests passing
- 18 integration tests passing
- Concurrent KV read support verified
- BlobStore deadlock fixed
- GC logic corrected

**API Layer:** Stable, properly aligned
- GeoGraph API unblocked
- No bypass of Store internals
- Concurrent property access supported

**See:**
- [`MANUAL.md`](MANUAL.md) - Practical usage guide
- [`docs/API.md`](docs/API.md) - Complete API reference
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) - System architecture
- [`docs/INVARIANTS.md`](docs/INVARIANTS.md) - Engineering invariants
- [`CHANGELOG.md`](CHANGELOG.md) - Recent changes

## Quick Start

```bash
# Build
cargo build --release

# Run tests
cargo test --lib storage_new  # Storage tests (110)
cargo test --test storage_new_integration  # Integration tests (18)

# Run CLI
cargo run --bin geographdb

# Run benchmark
cargo bench --bench kv_contention_benchmarks
```

## Documentation

| Document | Purpose |
|----------|---------|
| [MANUAL.md](MANUAL.md) | Operator/developer manual |
| [docs/API.md](docs/API.md) | Public API reference |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | System architecture |
| [docs/INVARIANTS.md](docs/INVARIANTS.md) | Invariants and contracts |
| [docs/ALGORITHMS.md](docs/ALGORITHMS.md) | Algorithm inventory |
| [docs/BENCHMARKS.md](docs/BENCHMARKS.md) | Benchmark documentation |
| [CHANGELOG.md](CHANGELOG.md) | Change history |

## Architecture Overview

```
Application → GeoGraph API → Store → storage_new
                    ↓
              Storage Manager (WAL, MVCC, Octree)
```

- **storage_new:** Hardened storage (KV, blob, property, symbol)
- **Store:** Main database handle, proper public interface
- **GeoGraph API:** Ergonomic high-level API
- **Consumers:** CLI, examples, applications

## What's Working

- **storage_new:** All modules hardened and tested
  - KV cache with concurrent-safe reads
  - Blob store with deduplication and GC
  - Property store with blob-backed values
  - Symbol store for code entities
  
- **API:** Properly layered, no bypasses
  - `insert_node`, `insert_edge`, property storage
  - Pathfinding (G3-A*, VFBFS)
  - Spatial and temporal queries
  - Concurrent KV cache access

- **Tests:** 110 storage + 18 integration passing

## Current Limits

- **MVCC:** Partial implementation
- **Concurrent Writes:** Not supported (by design)
- **Distributed:** Single-node only
- **GPU:** ROCm only (optional feature)
- **Query Language:** Rust API only (no SQL-like language)

## Hardware Requirements

### Minimum
- x86_64 CPU with AVX2
- 4GB RAM
- Linux

### For GPU Acceleration
- AMD GPU with ROCm support
- ROCm 5.0+
- 16GB RAM recommended

## Development

This is a research project. See [MANUAL.md](MANUAL.md) for development guidelines.

### Build

```bash
# Standard build
cargo build --release

# With ROCm GPU acceleration
cargo build --release --features rocm-acceleration

# Run tests
cargo test
```

## Capability Matrix

| Capability | Status | Notes |
|------------|--------|-------|
| KV Cache Store | Implemented | Concurrent reads supported |
| Blob Store | Implemented | Deduplication, GC |
| Property Store | Implemented | Blob-backed values |
| Symbol Store | Implemented | Code entity storage |
| Concurrent KV Reads | Implemented | Via `RwLock` |
| Concurrent Writes | Deferred | Requires `&mut self` |
| G3-A* Pathfinding | Implemented | Graph + spatial cost |
| Octree Spatial Index | Implemented | 3D queries |
| MVCC | Partial | Epoch-based snapshots |
| GPU Acceleration | Experimental | ROCm feature flag |

## Research Goals

1. **Spatial-Graph Duality:** Treating spatial and graph properties as equally important
2. **Novel Algorithms:** Geometric optimizations for graph traversal
3. **Formal Verification:** Integration with Kani, Dafny, Lean (exploratory)

## License

MIT License - See LICENSE file

## Disclaimer

This is experimental research software. Not for production use. No warranties.

---

**Note:** This README was updated during the documentation hardening phase. Previous documentation may have been overly optimistic about implementation status. Current docs reflect actual code state.
