# GeoMetriDB Architecture

## Overview

GeoMetriDB is a 3D-native graph database with a layered architecture. This document describes the actual implementation as of the storage hardening phase.

## Layer Diagram

```
┌─────────────────────────────────────────────────────────────┐
│                    Application Layer                         │
│  (CLI, examples, tests, user code)                          │
└─────────────────────────┬───────────────────────────────────┘
                          │
┌─────────────────────────▼───────────────────────────────────┐
│                    GeoGraph API                              │
│  - Ergonomic public interface                               │
│  - High-level operations (insert_node, query, etc.)         │
│  - Uses Store public methods only                           │
└─────────────────────────┬───────────────────────────────────┘
                          │
┌─────────────────────────▼───────────────────────────────────┐
│                       Store                                  │
│  - Main database handle                                     │
│  - Owns storage_manager, octree, storage_new components     │
│  - Exposes public interface (no internal bypass)            │
│  - Thread-safe for read operations                          │
└─────────────────────────┬───────────────────────────────────┘
                          │
┌─────────────────────────▼───────────────────────────────────┐
│                   Storage Manager                            │
│  - Node/edge storage (memory-mapped files)                  │
│  - WAL (Write-Ahead Logging)                                │
│  - MVCC coordination                                        │
│  - Octree spatial index                                     │
└─────────────────────────┬───────────────────────────────────┘
                          │
┌─────────────────────────▼───────────────────────────────────┐
│                  storage_new                                 │
│  - KV Cache Store (transformer inference)                   │
│  - Blob Store (content-addressed, dedup)                    │
│  - Property Store (node properties)                         │
│  - Symbol Store (code entities)                             │
│  - Block Allocator                                          │
│  - CFG Telemetry                                            │
└─────────────────────────────────────────────────────────────┘
```

## Layer Responsibilities

### storage_new Layer

**Status:** Logically hardened, tested, benchmarked.

This is the newest storage layer, providing specialized storage for different data types:

| Component | Purpose | Concurrency |
|-----------|---------|-------------|
| `KvCacheStore` | Transformer KV cache with prefix sharing | Read: concurrent via RwLock, Write: exclusive |
| `BlobStore` | Content-addressed blob storage with GC | Read: concurrent, Write: exclusive |
| `PropertyStore` | Node property storage | Read: concurrent, Write: exclusive |
| `SymbolStore` | Code symbol storage | Read: concurrent, Write: exclusive |
| `BlockAllocator` | Page/block allocation | Exclusive |
| `CfgTelemetry` | Control flow graph metrics | Atomic operations |

**Key Design Decisions:**
- Internal `RwLock` for metadata enables concurrent reads
- Write operations remain `&mut self` by design
- No concurrent read+write support at this level

### Store Layer

**Status:** Stable, properly layered after cleanup.

The Store is the main database handle that:
- Owns all storage components
- Provides public API for node/edge operations
- Manages the octree spatial index
- Coordinates with LSTS MVCC

**Recent Changes:**
- Added `node_count()` and `edge_count()` public methods
- No longer allows API layer to bypass to internals
- Exposes `storage_new` components via `Arc`

### GeoGraph API Layer

**Status:** Unblocked, using proper Store interface.

The high-level API that applications consume:
- `GeoGraph::open()` - Database construction
- `insert_node()`, `insert_edge()` - Data modification
- `query()` - Fluent query interface
- `kv_cache_store()` - Access to KV cache for transformer workloads

**Recent Changes:**
- Removed unnecessary `Arc::get_mut()` for property operations
- Now uses Store methods directly for counts
- Properly exposes concurrent-safe storage access

### Spatial Indexing Layer

**Components:**
- **Octree** (`src/spatial/octree.rs`) - Hierarchical spatial subdivision for range queries
- **Chunk Partitioning** (`src/spatial/chunk.rs`) - Fixed-size cubic partitions (Minecraft-style)

**Octree:**
- Variable-depth hierarchical subdivision
- Efficient for sparse, non-uniform data
- 80-95% pruning for spatial queries

**Chunk Partitioning:**
- Fixed-size cubic chunks (default: 64 units)
- Integer chunk coordinates: `(cx, cy, cz)`
- Deterministic assignment: `chunk = floor(position / chunk_size)`
- O(1) chunk lookup
- 26 neighbors accessible via `ChunkId::neighbors()`
- `ChunkIndex` for fast node-to-chunk and chunk-to-nodes queries

**Chunk-Aware Physical Layout:**
- `ChunkPhysicalLayout` provides cache-efficient chunk-local access
- Groups node IDs by chunk in contiguous, sorted vectors
- Derived from ChunkIndex (no storage format change)
- Enables SIMD/AVX2-friendly sequential iteration
- ~8 bytes/node overhead for physical layout index
- Rebuilt on DB open (fast: ~200ms for 1M nodes)

**Chunk-Aware Node Data Colocation:**
- `ChunkNodeData` provides physically contiguous node data (not just IDs)
- Stores `NodeHotData` (24 bytes: id, position, flags) per node
- 67% smaller than full `NodeRec` (72 bytes)
- Enables true data locality for chunk-local traversal
- Derived from storage on load/rebuild
- ~24-30 bytes/node overhead

**Use Cases:**
- Octree: Range queries, k-NN, general spatial indexing
- Chunks: Locality-aware organization, region queries, Memoria workloads
- Physical Layout: Contiguous ID access for scatter-gather
- Node Data Colocation: Contiguous data access for SIMD-friendly inference

### Application Layer

CLI binaries and examples that use GeoGraph:
- `geographdb` - Main CLI
- `geographdb_optimized` - Memory-optimized variant
- Example programs (swarm simulations, etc.)

All properly use the public GeoGraph API.

## Data Flow Examples

### Node Insertion

```
Application
    │
    ▼
GeoGraph::insert_node()
    │
    ▼
Store::add_test_node()  (or storage_manager directly)
    │
    ├──► Storage Manager (node storage, WAL)
    │
    └──► LSTS MVCC (temporal slice update)
    │
    └──► Octree (spatial index update)
```

### Property Storage

```
Application
    │
    ▼
GeoGraph::insert_node() with properties
    │
    ▼
Store::store_node_properties()
    │
    ▼
PropertyStore::store_properties()
    │
    ├──► BlobStore (large values)
    │
    └──► NodeSideTable (small values, metadata)
```

### KV Cache Access (Transformer Inference)

```
Application
    │
    ▼
GeoGraph::kv_cache_store()
    │
    ▼
Arc<KvCacheStore> (cloned for thread sharing)
    │
    ▼
KvCacheStore::query_kv_for_sequence()  (concurrent-safe read)
    │
    ├──► RwLock read (block_metadata, sequence_map)
    │
    └──► Mmap read (payload data)
```

## Concurrency Model

### Read Operations

Most read operations are concurrent-safe:
- `Store::node_at()` - Returns reference (store must be borrowed)
- `Store::node_count()` / `edge_count()` - Atomic operations
- `GeoGraph::get_node_properties()` - Delegates to PropertyStore
- `KvCacheStore::get_block()` / `read_block_payload()` - Internal RwLock

### Write Operations

Writes require exclusive access:
- `Store::add_test_node()` - `&mut self`
- `Store::add_edge()` - `&mut self`
- `KvCacheStore::append_block()` - `&mut self`

### Thread Safety Summary

| Component | Read | Write | Notes |
|-----------|------|-------|-------|
| Store | Via `&self` | `&mut self` | Not Send/Sync by default |
| GeoGraph | Via `&self` | `&mut self` | Wrap in Arc for sharing |
| KvCacheStore | Concurrent via RwLock | `&mut self` | Can share Arc across threads |
| BlobStore | Concurrent | `&mut self` | Can share Arc across threads |

## API Layering Invariants

1. **No Bypass Rule:** The API layer (GeoGraph) must not access Store internals directly
2. **Public Interface Only:** All access goes through Store public methods
3. **Arc for Sharing:** Storage components exposed via Arc for thread-safe sharing
4. **Concurrent Reads:** Read operations designed for concurrent access where feasible
5. **Exclusive Writes:** Write operations maintain exclusive access semantics

## Files and Organization

```
src/
├── lib.rs                    # Store definition, public exports
├── api/
│   ├── mod.rs               # GeoGraph API
│   ├── query_builder.rs     # Fluent query interface
│   ├── ingestion.rs         # CSV import
│   └── types.rs             # Public types (Node, Edge, etc.)
├── spatial/
│   ├── mod.rs               # Spatial indexing exports
│   ├── octree.rs            # Octree spatial index
│   ├── chunk.rs             # Minecraft-style chunk partitioning
│   ├── chunk_physical.rs    # Chunk-aware physical layout (IDs)
│   └── chunk_node_data.rs   # Chunk-aware node data colocation
├── storage_new/
│   ├── mod.rs               # Module exports
│   ├── kv_store.rs          # KV cache implementation
│   ├── blob_store.rs        # Blob storage
│   ├── property_store.rs    # Property storage
│   ├── symbol_store.rs      # Symbol storage
│   ├── block_allocator.rs   # Block allocation
│   ├── cfg_telemetry.rs     # CFG metrics
│   ├── config.rs            # Configuration
│   └── hardening_tests.rs   # Comprehensive tests
├── storage/
│   └── manager.rs           # Storage manager (legacy)
├── graph_algorithms.rs      # Algorithm implementations
└── ...
```

## Current Status

- **storage_new:** Hardened, tested (110 tests), benchmarked
- **Store:** Properly layered, public interface clean
- **GeoGraph API:** Unblocked, using correct interfaces
- **Spatial:** Chunk partitioning implemented (40 tests total)
- **Integration:** 18 integration tests passing

## Next Layer Up

Above the GeoGraph API, consumers include:
- CLI binaries (properly using API)
- Example applications (properly using API)
- Cache layer (self-contained)
- Any external applications using the crate

The database layer is complete and ready for consumer use.
