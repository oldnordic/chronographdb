# Architecture

**Analysis Date:** 2026-02-25

## Pattern Overview

**Overall:** Layered 3D-native graph database with pluggable MVCC modes and GPU acceleration

**Key Characteristics:**
- Spatial-first design with Octree indexing for 3D coordinate data
- Five-mode MVCC system (Tuple, A+D, RCU-SI, LSTS, sCRDT) unified under a coordinator
- GPU acceleration via AMD ROCm/HIP with CPU fallback
- Write-Ahead Log (WAL) for crash recovery with ARIES-style redo/undo
- Three-tier caching system (L1 spatial, L2 property, L3 neighbor)
- Query planning with adaptive strategy selection

## Layers

**Storage Layer:**
- Purpose: Persistent storage, memory-mapped files, WAL management
- Location: `src/storage/`
- Contains: `manager.rs`, `node_store.rs`, `edge_store.rs`, `wal.rs`, `data_structures.rs`
- Depends on: `parking_lot`, `memmap2`, `bytemuck`, `crc32fast`
- Used by: All upper layers for data persistence

**Concurrency Layer:**
- Purpose: Transaction management, MVCC coordination, garbage collection
- Location: `src/concurrency/`
- Contains: `transaction_manager.rs`, `epoch.rs`, `snapshot.rs`, `garbage_collector.rs`, `recovery.rs`
- Depends on: Storage layer, `crossbeam`, `parking_lot`
- Used by: MVCC coordinator, acceleration modes

**Acceleration Layer:**
- Purpose: GPU/CPU compute backends, MVCC mode implementations
- Location: `src/acceleration/`
- Contains: `lsts_mvcc.rs`, `mvcc_coordinator.rs`, `rocm_backend.rs`, `compute_backend.rs`, `simd_backend.rs`
- Depends on: Storage, concurrency, HIP runtime (optional), Vulkan (optional)
- Used by: Core store, query engine

**Spatial Indexing Layer:**
- Purpose: 3D spatial queries and geometric operations
- Location: `src/spatial/`, `src/geometric/`
- Contains: `octree.rs`, bounding box queries, Morton encoding
- Depends on: `glam` (Vec3), `morton-encoding`
- Used by: Query engine, cache L1

**Query Engine Layer:**
- Purpose: High-level query operators (temporal, spatial joins)
- Location: `src/engine/`
- Contains: `temporal/mod.rs`, `spatial/mod.rs`
- Depends on: LSTS-MVCC, Octree, storage data structures
- Used by: Public API, query builder

**Cache Layer:**
- Purpose: Multi-level caching with prefetching
- Location: `src/cache/`
- Contains: `l1_spatial_cache.rs`, `l2_property_cache.rs`, `l3_neighbor_cache.rs`, `prefetcher.rs`
- Depends on: Spatial layer, storage manager
- Used by: Store, query hot paths

**Security Layer:**
- Purpose: Authentication, encryption, TLS
- Location: `src/auth/`, `src/encryption/`, `src/tls/`
- Contains: JWT auth, RBAC, AES-256-GCM encryption, certificate management
- Depends on: `tokio`, `rustls`, `argon2`, `jsonwebtoken`, `aes-gcm`
- Used by: Network services (future)

**API Layer:**
- Purpose: Public interface for external applications
- Location: `src/api/`
- Contains: `types.rs`, `query_builder.rs`, `ingestion.rs`
- Depends on: Store, query engine
- Used by: Applications

## Data Flow

**Query Execution:**

1. Application calls `GeoGraph` API methods
2. `QueryBuilder` constructs query with spatial/temporal predicates
3. `AdaptivePlanner` selects strategy (Octree/LSTS/GPU/SIMD) based on query characteristics
4. Query executes through chosen backend:
   - Spatial queries: Octree traversal in `src/spatial/octree.rs`
   - Temporal queries: LSTS slice scanning in `src/acceleration/lsts_mvcc.rs`
   - GPU queries: HIP kernel launch via `src/acceleration/rocm_backend.rs`
5. Results filtered by MVCC visibility (VERSION_COMMITTED)
6. Cache layers updated (L1/L2/L3)

**Transaction Commit:**

1. `TransactionManager` begins transaction (WAL BEGIN_TX entry)
2. Reads/writes accumulate in `DeltaBuffer`
3. Commit phase: write COMMIT_TX to WAL, fsync
4. Changes published to MVCC mode (A+D/LSTS/RCU/sCRDT)
5. Garbage collector reclaims old versions

**Crash Recovery:**

1. `StorageManager` opens database files
2. WAL replayed: redo committed transactions, undo incomplete
3. MVCC state reconstructed from version chains
4. Octree rebuilt from LSTS slices or storage fallback

**State Management:**
- MVCC modes maintain independent version chains
- LSTS uses epoch-based temporal slices
- Octree maintains spatial index rebuilt on recovery

## Key Abstractions

**ComputeBackend Trait:**
- Purpose: Unified interface for CPU/SIMD/GPU compute
- Examples: `src/acceleration/compute_backend.rs`
- Pattern: Trait object with dynamic dispatch, backend_from_env_or_default()

**MvccCoordinator:**
- Purpose: Unified timestamp and cross-mode snapshot management
- Examples: `src/acceleration/mvcc_coordinator.rs`
- Pattern: Central coordinator managing five MVCC modes with placement policy

**TemporalSlice (LSTS):**
- Purpose: Log-structured time-series data organization
- Examples: `src/acceleration/lsts_mvcc.rs`
- Pattern: Epoch-range bounded data containers with spatial indexes

**Octree:**
- Purpose: 3D spatial partitioning
- Examples: `src/spatial/octree.rs`
- Pattern: Recursive subdivision with bounding box queries

## Entry Points

**Store (lib.rs):**
- Location: `src/lib.rs`
- Triggers: Application instantiation
- Responsibilities: Root object composing storage, indexing, acceleration

**GeoGraph (api/mod.rs):**
- Location: `src/api/mod.rs`
- Triggers: External API calls
- Responsibilities: Public-facing database interface

**Binary:**
- Location: `src/bin/geographdb_optimized.rs`
- Triggers: CLI execution
- Responsibilities: Command-line tool

## Error Handling

**Strategy:** Result<T> propagation with anyhow::Context

**Patterns:**
- Transaction errors: `TransactionError` enum in `src/concurrency/transaction_manager.rs`
- GPU errors: `ComputeError` in `src/acceleration/compute_backend.rs`
- Recovery errors: ARIES-style undo/redo with poisoned state detection
- Anyhow used for application-level error chaining

## Cross-Cutting Concerns

**Logging:** tracing crate with structured logging
**Validation:** MVCC visibility checks (VERSION_COMMITTED flag)
**Authentication:** JWT-based auth with RBAC in `src/auth/`
**Encryption:** AES-256-GCM at-rest encryption in `src/encryption/`
**TLS:** rustls-based transport security in `src/tls/`
**Telemetry:** Metrics collection in `src/telemetry.rs`

---

*Architecture analysis: 2026-02-25*
