# Memoria GeoDB Core — Manual

**Internal usage guide for Memoria integration.**

---

## 1. Purpose

This crate provides Memoria with a private, focused API over GeoMetriDB storage. It handles:

- Database creation and reopen (persistence)
- Spatial chunking for HOT/WARM/COLD region management
- Physical layout optimization for cache efficiency
- Node data colocation for fast hot-path access

---

## 2. Adding the Dependency

In your `Cargo.toml`:

```toml
[dependencies]
memoria_geodb_core = { path = "../crates/memoria_geodb_core" }
```

No crates.io version exists. Path dependency only.

---

## 3. Expected Create/Open Flow

```rust
use memoria_geodb_core::{MemoriaDb, OpenMode};
use anyhow::Result;

fn initialize_storage(path: &str) -> Result<MemoriaDb> {
    // Option 1: Create new (fails if exists)
    let db = MemoriaDb::create(path)?;
    
    // Option 2: Open existing (fails if not found)
    let db = MemoriaDb::open(path, OpenMode::OpenExisting)?;
    
    // Option 3: Open or create
    let db = MemoriaDb::open(path, OpenMode::OpenOrCreate)?;
    
    Ok(db)
}
```

**Important:** `build_store()` creates bootstrap data (648 nodes). A "new" database will have 648 nodes immediately after creation.

---

## 4. Expected Reopen Flow

After process restart:

```rust
use memoria_geodb_core::{MemoriaDb, OpenMode};

fn reopen_database(path: &str) -> anyhow::Result<MemoriaDb> {
    let db = MemoriaDb::open(path, OpenMode::OpenExisting)?;
    
    // Verify expected state
    println!("Nodes: {}, Edges: {}", db.node_count(), db.edge_count());
    
    Ok(db)
}
```

**Performance:**
- 10K nodes: ~0.8ms
- 100K nodes: ~7.7ms
- 1M nodes: ~77ms (projected from linear scaling)

---

## 5. Chunk Index Build Flow

Build spatial partitioning from node data:

```rust
use memoria_geodb_core::{MemoriaDb, ChunkConfig};

fn build_spatial_index(db: &MemoriaDb) {
    // Build chunk index with default 1.0 unit chunks
    let config = ChunkConfig::default();
    let chunk_index = db.build_chunk_index(config);
    
    // chunk_index is now ready for spatial queries
}
```

**When to build:**
- After reopen (derived structure, not persisted)
- After significant node additions
- On demand for spatial queries

**Performance:**
- 10K nodes: ~0.84ms
- 100K nodes: ~7.6ms
- 1M nodes: ~87ms

---

## 6. Physical Layout Build Flow

Create cache-efficient sorted node ID layout:

```rust
fn build_optimized_layout(db: &MemoriaDb) {
    let chunk_index = db.build_chunk_index(ChunkConfig::default());
    
    // Build physical layout (sorted IDs per chunk)
    let physical_layout = db.build_physical_layout(&chunk_index);
    
    // physical_layout enables cache-friendly iteration
}
```

**What this provides:**
- Node IDs sorted within each chunk
- Improves cache locality during chunk-scoped iteration
- Used as input to node data colocation

---

## 7. Node Data Colocation Build Flow

Build contiguous hot-data storage:

```rust
use memoria_geodb_core::{MemoriaDb, ChunkConfig, NodePoint};

fn build_hot_data(db: &MemoriaDb, nodes: &[NodePoint]) {
    let config = ChunkConfig::default();
    
    // Build colocated node data
    let node_data = db.build_node_data(
        nodes,
        |node_id| 0, // flags function - returns flags for each node
        config,
    );
    
    // node_data provides O(1) chunk-relative access
}
```

**What this provides:**
- Hot-path node data in contiguous memory
- Chunk-relative indexing
- Fast access without hash lookups

**Important:** Use `from_nodes()` (via `build_node_data()`) not `from_physical_layout()` to avoid O(n²) construction.

---

## 8. Complete Memoria Integration Sequence

Expected usage order for Memoria:

```rust
use memoria_geodb_core::{MemoriaDb, OpenMode, ChunkConfig, NodePoint};

struct MemoriaContext {
    db: MemoriaDb,
    chunk_index: ChunkIndex,
    physical_layout: ChunkPhysicalLayout,
    node_data: ChunkNodeData,
}

impl MemoriaContext {
    fn initialize(path: &str) -> anyhow::Result<Self> {
        // 1. Open/create database
        let db = MemoriaDb::open(path, OpenMode::OpenOrCreate)?;
        
        // 2. Build chunk index from nodes
        let chunk_index = db.build_chunk_index(ChunkConfig::default());
        
        // 3. Build physical layout
        let physical_layout = db.build_physical_layout(&chunk_index);
        
        // 4. Build node data colocation
        let nodes = vec![]; // Get from your source
        let node_data = db.build_node_data(&nodes, |_| 0, ChunkConfig::default());
        
        Ok(Self {
            db,
            chunk_index,
            physical_layout,
            node_data,
        })
    }
}
```

---

## 9. Known Limitations

1. **Bootstrap data**: New databases have 648 nodes from `build_store()`
2. **No iteration**: `MemoriaDb` cannot iterate nodes directly (would need `Store` access)
3. **Stub sync/checkpoint**: `sync()` and `checkpoint()` are currently no-ops
4. **Derived structures**: Chunk index, physical layout, node data are rebuilt on each open
5. **Single-threaded**: No concurrent access guarantees documented

---

## 10. Troubleshooting

### "Database directory already exists"
Use `OpenMode::OpenExisting` or `OpenMode::OpenOrCreate`, not `MemoriaDb::create()`.

### "Database not found"
Use `OpenMode::CreateNew` or `OpenMode::OpenOrCreate`, or create with `MemoriaDb::create()` first.

### Unexpected node count (648)
This is expected. `build_store()` creates 648 bootstrap nodes.

### Slow reopen
Ensure you're using `build_node_data()` (O(n)) not `from_physical_layout()` with linear search (O(n²)).

---

## See Also

- `docs/API.md` — Complete API reference
- `docs/INVARIANTS.md` — Critical engineering constraints
- `docs/BENCHMARKS.md` — Performance evidence
