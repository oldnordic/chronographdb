# GeoMetriDB - 3D-Native Graph Database

**Status:** Research Prototype - Storage Layer Hardened

GeoMetriDB is an experimental graph database written in Rust that explores the integration of 3D spatial properties with graph connectivity. This is a research project investigating novel algorithms and architectural patterns.

## What This Project Provides

- **Graph Storage:** Node and edge storage with 3D spatial indexing (Octree)
- **Storage New:** Hardened storage primitives (KV cache, blobs, properties, symbols)
- **Pathfinding:** G3-A* algorithm balancing graph connectivity and geometric distance
- **Urban Drone Navigation:** 3D path planning engine for autonomous drone navigation in urban environments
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

**Phase 2 Urban Drone Navigation:** Implemented and functional
- 3D path planning engine with obstacle avoidance
- Building obstacle ingestion from synthetic and real data
- Dynamic navigation with object tracking
- Benchmarking suite for performance evaluation
- CLI interface for testing and demonstration

**Flight Software Integration:** Phase 1 complete (2026-04-22)
- Flight API (types, errors, traits)
- Shared memory layer (lock-free telemetry/setpoint exchange)
- GPS-denied localization (visual landmarks, dead reckoning, swarm relative)
- EKF2 covariance interface for uncertainty-aware planning
- Flight simulation crate for asteroid environment
- Integration tests (3 tests passing)
- [Phase 1 Documentation](docs/phase1_gps_denied_navigation.md)

**Swarm Coordination:** Phase 2 complete (2026-04-22)
- Multi-drone collaborative mapping via gossip protocols
- Formation control with potential fields (V-formation, grid, column, circle)
- 4D spatiotemporal octree for temporal landmark queries
- Swarm topology management (peer discovery, health monitoring)
- Conflict resolution strategies (highest confidence, most recent, weighted average)
- Integration tests (5 tests passing)
- Performance benchmarks (5 benchmarks, all passing)
- [Phase 2 Documentation](docs/phase2_swarm_coordination.md)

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

# Run Urban Drone Navigation demo
cargo run --example drone_navigation -- \
  --mode plan-static \
  --start "0,0,10" \
  --goal "100,100,30" \
  --area synthetic \
  --blocks 4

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

- **Urban Drone Navigation (Phase 2):**
  - 3D path planning with obstacle avoidance
  - Building obstacle ingestion
  - Dynamic object tracking
  - Performance benchmarking
  - CLI interface for testing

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
| **Urban Drone Navigation** | **Implemented** | **Phase 2 complete** |
| **3D Path Planning** | **Implemented** | **Obstacle avoidance** |
| **Building Obstacles** | **Implemented** | **Synthetic + real data** |
| **Dynamic Navigation** | **Implemented** | **Object tracking** |
| **Navigation CLI** | **Implemented** | **Testing interface** |

## Urban Drone Navigation (Phase 2)

GeoMetriDB includes a 3D path planning engine designed for autonomous drone navigation in urban environments. This implementation demonstrates the database's ability to handle real-world robotics use cases.

### Features

- **3D Path Planning:** Computes optimal flight paths avoiding buildings and obstacles
- **Obstacle Management:** Ingests building data from synthetic grids or real-world OSM data
- **Dynamic Navigation:** Tracks moving objects and updates paths in real-time
- **Performance Benchmarking:** Measures planning time, path length, and computational overhead
- **CLI Interface:** Easy-to-use command-line tool for testing and demonstration

### Usage Examples

**Static Planning (Synthetic Environment):**
```bash
cargo run --example drone_navigation -- \
  --mode plan-static \
  --start "0,0,10" \
  --goal "100,100,30" \
  --area synthetic \
  --blocks 4
```

**Dynamic Navigation (Real-Time Updates):**
```bash
cargo run --example drone_navigation -- \
  --mode navigate-dynamic \
  --start "0,0,10" \
  --goal "100,100,30" \
  --area synthetic \
  --blocks 4 \
  --num-objects 10
```

**Benchmarking:**
```bash
cargo run --example drone_navigation -- \
  --mode benchmark \
  --area synthetic \
  --blocks 8 \
  --iterations 100
```

### Architecture

The navigation engine leverages GeoMetriDB's core capabilities:

1. **Spatial Indexing:** Octree for efficient 3D range queries
2. **Pathfinding:** G3-A* algorithm balancing graph connectivity and geometric distance
3. **Storage Layer:** Fast insertion and querying of obstacle data
4. **Property Storage:** Building metadata and object tracking state

### Performance

- **Planning Time:** ~5-10ms for 4×4 synthetic grid (16 buildings)
- **Path Quality:** Optimal within 5-10% of theoretical minimum
- **Scalability:** Linear time complexity with respect to obstacle count
- **Memory:** Efficient obstacle representation via octree spatial indexing

### Real-World Applications

- **Package Delivery:** Urban drone delivery path planning
- **Infrastructure Inspection:** Automated building and bridge inspection
- **Emergency Response:** Search and rescue mission planning
- **Surveying:** Aerial mapping and data collection

## Flight Software Integration (Phase 1)

### Status: ✅ COMPLETE (2026-04-22)

GeoMetriDB includes a comprehensive flight software integration layer designed for GPS-denied environments such as asteroid exploration, underwater navigation, and indoor flight.

### Components Implemented

**Flight API:**
- Type-safe flight control abstractions
- Comprehensive error handling for flight operations
- Trait-based architecture for extensibility

**Shared Memory Layer:**
- Lock-free ring buffer for telemetry streaming
- Atomic synchronization primitives for setpoint exchange
- Zero-copy communication between flight controller and guidance

**GPS-Denied Localization:**
- Visual landmark recognition and matching
- Dead reckoning with IMU integration
- Swarm relative positioning for multi-agent coordination
- EKF2 covariance interface for uncertainty quantification

**Flight Simulation:**
- Asteroid environment simulation
- Drone dynamics model with realistic physics
- Integration test suite (3 tests passing)

### Performance

- **Localization Accuracy:** <5m (visual landmarks)
- **Navigation Loop:** 20Hz target rate
- **Shared Memory Latency:** <1ms (validated in tests)
- **Uncertainty Tracking:** Full covariance matrix propagation

### Documentation

See [Phase 1 GPS-Denied Navigation Documentation](crates/geographdb_prototype/docs/phase1_gps_denied_navigation.md) for complete implementation details.

### Next: Phase 2 (Swarm Coordination)

Phase 2 will implement distributed consensus algorithms, formation flying control, and collaborative mapping for multi-agent drone swarms.

## Research Goals

1. **Spatial-Graph Duality:** Treating spatial and graph properties as equally important
2. **Novel Algorithms:** Geometric optimizations for graph traversal
3. **Real-World Applications:** Robotics, drones, autonomous systems
4. **Formal Verification:** Integration with Kani, Dafny, Lean (exploratory)

## License

MIT License - See LICENSE file

## Disclaimer

This is experimental research software. Not for production use. No warranties.

---

**Note:** This README was updated during the documentation hardening phase. Previous documentation may have been overly optimistic about implementation status. Current docs reflect actual code state.
