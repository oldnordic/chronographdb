# Architecture

Real architecture of `memoria_geodb_core`.

---

## Core Principle: Thin Wrapper

This crate is intentionally a **thin Memoria-facing wrapper** around `geographdb_prototype`. It does not fork or duplicate the storage engine.

```
┌─────────────────────────────────────────┐
│           Memoria (HopGraph)            │
│     - HOT/WARM/COLD tier management     │
│     - Context flow orchestration        │
│     - Cache management                  │
└─────────────────────────────────────────┘
                    │
                    ▼ depends on (path)
┌─────────────────────────────────────────┐
│     memoria_geodb_core (this crate)     │
│                                         │
│   MemoriaDb ──────── wraps ───────┐     │
│   OpenMode                        │     │
│   build_chunk_index()             │     │
│   build_physical_layout()         │     │
│   build_node_data()               │     │
│                                   │     │
│   All other types ── re-export ───┘     │
│   (NodePoint, ChunkIndex, etc.)         │
└─────────────────────────────────────────┘
                    │
                    ▼ re-exports from
┌─────────────────────────────────────────┐
│       geographdb_prototype              │
│                                         │
│   Store ─────────── build_store()       │
│   StorageManager ── persistence         │
│   spatial module ── chunking            │
│   concurrency ───── MVCC                │
│                                         │
│   Single source of truth for:           │
│   - Storage format                      │
│   - WAL/recovery                        │
│   - MVCC semantics                      │
│   - Chunk algorithms                    │
└─────────────────────────────────────────┘
```

---

## Data Flow

### 1. Database Creation/Open

```
Memoria calls:
    MemoriaDb::create(path)
        ↓
    geographdb_prototype::build_store(None)
        ↓
    Creates:
        - StorageManager with WAL
        - NodeStore, EdgeStore
        - Octree spatial index
        - 648 bootstrap nodes
        ↓
    Returns MemoriaDb { inner: Store, path }
```

### 2. Reopen After Restart

```
Memoria calls:
    MemoriaDb::open(path, OpenMode::OpenExisting)
        ↓
    geographdb_prototype::build_store(None)
        ↓
    StorageManager::open()
        - Reads manifest
        - Replays WAL if needed
        - Loads existing node/edge stores
        - Returns Store with persisted data
        ↓
    Returns MemoriaDb { inner: Store, path }
```

**Important:** Reopen is O(n) where n = node count due to `node_store.load_existing()`.

### 3. Chunk Index Build (Derived)

```
Memoria calls:
    db.build_chunk_index(config)
        ↓
    get_all_node_points()  [currently returns empty]
        ↓
    ChunkIndex::from_nodes(&nodes, config)
        ↓
    For each node:
        - Compute chunk_for_node()
        - Insert into HashMap
    O(n) total
```

**Derived structure:** Not persisted. Rebuilt on each open.

### 4. Physical Layout Build (Derived)

```
Memoria calls:
    db.build_physical_layout(&chunk_index)
        ↓
    ChunkPhysicalLayout::from_chunk_index(index)
        ↓
    For each chunk:
        - Sort node IDs
        - Store in HashMap
    O(n log n) total (sorting per chunk)
```

**Derived structure:** Not persisted. Rebuilt on each open.

### 5. Node Data Colocation Build (Derived)

```
Memoria calls:
    db.build_node_data(nodes, flags_fn, config)
        ↓
    ChunkNodeData::from_nodes(nodes, flags_fn, config)
        ↓
    Single pass over nodes:
        - Compute chunk
        - Build NodeHotData
        - Push to chunk's Vec
    O(n) total
```

**Derived structure:** Not persisted. Rebuilt on each open.

---

## Persisted vs Derived

| Structure | Persisted | Derived | Build Complexity |
|-----------|-----------|---------|------------------|
| Node records | ✅ Yes | — | O(1) read |
| Edge records | ✅ Yes | — | O(1) read |
| WAL entries | ✅ Yes (transient) | — | O(n) replay |
| Octree | ✅ Yes | — | O(n log n) rebuild |
| **ChunkIndex** | ❌ No | ✅ Yes | O(n) |
| **ChunkPhysicalLayout** | ❌ No | ✅ Yes | O(n log n) |
| **ChunkNodeData** | ❌ No | ✅ Yes | O(n) |

**Implication:** Memoria must rebuild spatial structures after reopen.

---

## Control Flow: Memoria Integration

Expected Memoria usage pattern:

```rust
// 1. Startup: Open or create database
let db = MemoriaDb::open(path, OpenMode::OpenOrCreate)?;

// 2. Build spatial index (required for chunk-aware operations)
let chunk_index = db.build_chunk_index(ChunkConfig::default());

// 3. Build physical layout (optional, for cache efficiency)
let physical_layout = db.build_physical_layout(&chunk_index);

// 4. Build node data colocation (optional, for hot-path access)
let node_data = db.build_node_data(&nodes, |_| 0, ChunkConfig::default());

// 5. Use structures for locality-aware retrieval
//    (Memoria implements this part)
```

---

## Module Structure

```
crates/memoria_geodb_core/
├── src/
│   └── lib.rs          # All code (thin wrapper)
├── Cargo.toml          # publish = false
└── docs/
    ├── API.md          # This file
    ├── ARCHITECTURE.md # Data/control flow
    ├── INVARIANTS.md   # Engineering constraints
    └── BENCHMARKS.md   # Performance evidence
```

**No submodules:** All implementation is in `lib.rs`. Re-exports provide access to underlying modules.

---

## Dependency Graph

```
memoria_geodb_core
    ├── geographdb_prototype (path dependency)
    │       ├── memmap2
    │       ├── parking_lot
    │       ├── bytemuck
    │       ├── glam
    │       ├── anyhow
    │       ├── serde
    │       ├── crc32fast
    │       ├── zstd
    │       └── crossbeam
    ├── anyhow (workspace)
    └── tracing (workspace)
```

**No circular dependencies.** This crate sits at the leaf of the dependency tree.

---

## Error Handling

All fallible operations return `anyhow::Result`:

- `MemoriaDb::create()` — fails if path exists
- `MemoriaDb::open()` — fails if mode requirements not met
- `sync()`, `checkpoint()` — currently always Ok(())

**Error propagation:** Errors from `geographdb_prototype` are wrapped transparently.

---

## Thread Safety

| Type | Send | Sync | Notes |
|------|------|------|-------|
| `MemoriaDb` | ✅ | ❓ | Contains `Store` (unsure if Sync) |
| `ChunkIndex` | ✅ | ❌ | Uses `RefCell` internally |
| `ChunkPhysicalLayout` | ✅ | ✅ | Immutable after construction |
| `ChunkNodeData` | ✅ | ✅ | Immutable after construction |

**Current status:** Thread safety not explicitly verified. Assume single-threaded access unless confirmed otherwise.

---

## Future Evolution

Possible extensions (not committed):

1. **Persisted chunk index:** Store `ChunkIndex` to disk to avoid rebuild
2. **Lazy spatial structures:** Build on first access, not at open
3. **Async API:** Non-blocking open for large databases
4. **Incremental update:** Update spatial structures on node addition

**Current constraint:** Spatial structures are eagerly rebuilt on open.

---

*Architecture is intentionally minimal. Complexity belongs in `geographdb_prototype` or Memoria, not here.*
