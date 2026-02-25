# Codebase Structure

**Analysis Date:** 2026-02-25

## Directory Layout

```
geometric_db_concept/
├── src/                      # Main Rust source code
│   ├── acceleration/         # GPU/CPU compute backends & MVCC modes
│   ├── api/                  # Public API interface
│   ├── auth/                 # JWT authentication & RBAC
│   ├── cache/                # Three-tier caching system
│   ├── concurrency/          # Transaction management & MVCC primitives
│   ├── encryption/           # AES-256-GCM data-at-rest encryption
│   ├── engine/               # Query engine (temporal & spatial joins)
│   ├── ffi/                  # Foreign function interface bindings
│   ├── geometric/            # Geometric utilities & calculations
│   ├── mvcc/                 # MVCC coordinator (unified mode management)
│   ├── perf/                 # Performance monitoring & auto-tuning
│   ├── spatial/              # Octree spatial indexing
│   ├── storage/              # Persistent storage & WAL
│   ├── telemetry/            # Metrics collection & cluster telemetry
│   ├── test_utils/           # Test utilities (fault injection, oracle)
│   ├── tls/                  # TLS/SSL certificate management
│   ├── api/                  # Public API types and query builder
│   ├── bin/                  # Binary executables
│   ├── *.rs                  # Top-level modules (planner, logging, etc.)
├── tests/                    # Integration tests
├── benches/                  # Criterion benchmarks
├── examples/                 # Usage examples
├── kernels/hip/              # HIP GPU kernel source (.co files)
├── docs/                     # Documentation
├── research/                 # Research notes and external documentation
└── build.rs                  # Build script (ROCm detection)
```

## Directory Purposes

**acceleration/:**
- Purpose: GPU/CPU compute backends and all five MVCC mode implementations
- Contains: LSTS-MVCC, A+D-MVCC, RCU-SI, Tuple-MVCC, sCRDT-MVCC, ROCm backend, Vulkan backend, SIMD backend
- Key files: `lsts_mvcc.rs`, `mvcc_coordinator.rs`, `rocm_backend.rs`, `compute_backend.rs`, `simd_backend.rs`

**storage/:**
- Purpose: Persistent storage with memory-mapped files and crash recovery
- Contains: Storage manager, node/edge stores, WAL implementation, data structures
- Key files: `manager.rs`, `node_store.rs`, `edge_store.rs`, `wal.rs`, `data_structures.rs`

**concurrency/:**
- Purpose: Transaction lifecycle, epoch management, garbage collection
- Contains: Transaction manager, epoch-based reclamation, snapshots, ARIES recovery
- Key files: `transaction_manager.rs`, `epoch.rs`, `garbage_collector.rs`, `snapshot.rs`, `recovery.rs`

**spatial/:**
- Purpose: 3D spatial indexing with octree
- Contains: Octree implementation, bounding box queries
- Key files: `octree.rs` (exports BoundingBox, Octree)

**cache/:**
- Purpose: Three-tier caching (L1 spatial, L2 property, L3 neighbor)
- Contains: Cache implementations, eviction policies, prefetcher
- Key files: `l1_spatial_cache.rs`, `l2_property_cache.rs`, `l3_neighbor_cache.rs`, `prefetcher.rs`

**engine/:**
- Purpose: High-level query operators for temporal and spatial queries
- Contains: Temporal query engine, spatial join engine
- Key files: `temporal/mod.rs`, `spatial/mod.rs`

**api/:**
- Purpose: Public-facing API for external applications
- Contains: Types, query builder, CSV ingestion
- Key files: `types.rs`, `query_builder.rs`, `ingestion.rs`, `mod.rs` (GeoGraph entry point)

**auth/:
- Purpose: Authentication and authorization
- Contains: JWT tokens, Argon2 password hashing, RBAC, sessions
- Key files: `jwt.rs`, `password.rs`, `rbac.rs`, `user.rs`, `middleware.rs`, `session.rs`

**encryption/:**
- Purpose: Data-at-rest encryption with AES-256-GCM
- Contains: Cipher operations, envelope encryption, key management
- Key files: `cipher.rs`, `envelope.rs`, `key_manager.rs`, `kdf.rs`, `storage.rs`

**tls/:**
- Purpose: TLS/SSL for secure connections
- Contains: Certificate management, server/client configs, rotation
- Key files: `certificate.rs`, `server.rs`, `client.rs`, `rotation.rs`, `config.rs`

**mvcc/:**
- Purpose: Central coordination for all MVCC modes
- Contains: Coordinator for unified snapshots and mode placement
- Key files: `coordinator.rs`

**geometric/:**
- Purpose: Geometric utilities and calculations
- Contains: Kani formal verification proofs
- Key files: `kani_proofs.rs`

**perf/:**
- Purpose: Performance monitoring and auto-tuning
- Contains: Metrics collection, runtime performance tracking
- Key files: `mod.rs`, `runtime.rs`, `auto_tuner.rs`, `metrics.rs`

**telemetry/:**
- Purpose: System metrics and cluster telemetry
- Contains: Metrics sampling, cluster coordination
- Key files: `telemetry.rs`, `init.rs`, `cluster_telemetry.rs`

**test_utils/:**
- Purpose: Testing infrastructure
- Contains: Fault injection, test oracle
- Key files: `faults.rs`, `oracle.rs`, `mod.rs`

**bin/:**
- Purpose: Executable binaries
- Key files: `geographdb_optimized.rs`, `benchmark_report.rs`

## Key File Locations

**Entry Points:**
- `src/lib.rs`: Main library with Store struct, module declarations
- `src/api/mod.rs`: GeoGraph public API entry point
- `src/bin/geographdb_optimized.rs`: CLI binary

**Configuration:**
- `Cargo.toml`: Dependencies, features, benchmark definitions
- `build.rs`: ROCm detection at compile time

**Core Logic:**
- `src/lib.rs`: Store struct with storage, indexing, acceleration composition
- `src/storage/manager.rs`: StorageManager - central storage coordination
- `src/acceleration/mvcc_coordinator.rs`: Unified MVCC mode management
- `src/acceleration/lsts_mvcc.rs`: Log-structured temporal slices
- `src/concurrency/transaction_manager.rs`: Transaction lifecycle
- `src/spatial/octree.rs`: Spatial indexing

**Testing:**
- `tests/`: Integration tests organized by functionality
- `src/*/integration_tests.rs`: Module-specific integration tests
- `src/*/*_tests.rs`: Unit tests within modules

## Naming Conventions

**Files:**
- `mod.rs`: Module exports and public interface
- `*_tests.rs`: Unit tests for a module
- `integration_tests.rs`: Integration tests for a subsystem
- `kani_proofs.rs`: Kani formal verification proofs

**Directories:**
- Lowercase snake_case: `acceleration`, `concurrency`, `storage`
- Multi-word: `data_structures.rs`, `transaction_manager.rs`

**Types:**
- Traits: PascalCase (ComputeBackend, TemporalQueryEngine)
- Structs: PascalCase (StorageManager, LstsMvcc, Octree)
- Enums: PascalCase (MvccMode, QueryStrategy)

**Functions:**
- snake_case: `get_node`, `insert_edge`, `query_range`

## Where to Add New Code

**New MVCC Mode:**
- Primary code: `src/acceleration/{mode_name}_mvcc.rs`
- Register in: `src/acceleration/mvcc_coordinator.rs` (MvccMode enum)
- Tests: `tests/{mode_name}_transaction_api.rs`

**New Query Operator:**
- Implementation: `src/engine/spatial/` or `src/engine/temporal/`
- Tests: `tests/{operator}_properties.rs`

**New Storage Backend:**
- Implementation: `src/storage/{backend}.rs`
- Integration: `src/storage/manager.rs`

**New GPU Kernel:**
- Kernel source: `kernels/hip/{kernel_name}.co`
- FFI bindings: `src/acceleration/hip_bindings.rs` or `rocprim_safe.rs`
- Safe wrapper: `src/acceleration/gpu_runtime.rs`

**Utilities:**
- Shared helpers: `src/{module_name}/` as appropriate module

## Special Directories

**kernels/hip/:**
- Purpose: HIP GPU kernel source code (compiled .co files)
- Generated: Yes (from .hip or .cl sources via HIP compiler)
- Committed: Yes (binary .co files for ROCm distribution)

**research/:**
- Purpose: External research documentation and notes
- Generated: No (manually curated reference material)
- Committed: Yes

**benches/:**
- Purpose: Criterion benchmark harnesses
- Generated: No (hand-written benchmarks)
- Committed: Yes

**examples/:**
- Purpose: Usage examples and demos
- Generated: No
- Committed: Yes

**.planning/:**
- Purpose: GSD planning documents (this file)
- Generated: Yes (by GSD agents)
- Committed: Yes

---

*Structure analysis: 2026-02-25*
