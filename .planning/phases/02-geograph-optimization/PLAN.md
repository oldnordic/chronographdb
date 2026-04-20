# Phase 2: GeoGraph::open() Optimization
## TDD Implementation - Eliminate 80ms Cold Start

### Problem Statement
GeoGraph::open() takes ~80ms because 4 subsystems rebuild in-memory indices from disk records on every startup:

1. **NodeStore::load_existing()** - Rebuilds Octree from 1M nodes (~40ms)
2. **NodeSideTable::open_existing()** - Rebuilds HashMap from records (~15ms)
3. **BlobStore::open_existing()** - Rebuilds 2 HashMaps (~10ms)
4. **SymbolStore::open_existing()** - Rebuilds 3 HashMaps (~10ms)

### Objective
Reduce GeoGraph::open() from ~80ms to ~10ms by persisting indices alongside data.

### Success Criteria
1. All 4 subsystems have manifest-based fast loading
2. TDD tests pass for each subsystem
3. Integration test: GeoGraph::open() < 15ms for 1M nodes
4. Integrity validation: corrupted manifests trigger rebuild
5. No TODO comments, no stubs, all production code

### Architecture

```
Current Flow (SLOW - 80ms):
  GeoGraph::open()
    ├── StorageManager::open()              [5ms]
    ├── BlobStore::open_existing()          [10ms - rebuild hash_index]
    ├── NodeSideTable::open_existing()      [15ms - rebuild index]
    ├── SymbolStore::open_existing()        [10ms - rebuild 3 indices]
    └── NodeStore::load_existing()          [40ms - rebuild Octree from 1M nodes]

New Flow (FAST - ~10ms):
  GeoGraph::open()
    ├── StorageManager::open()              [5ms]
    ├── BlobStore::open_fast()              [1ms - load manifest]
    ├── NodeSideTable::open_fast()          [1ms - load manifest]
    ├── SymbolStore::open_fast()            [1ms - load manifest]
    └── NodeStore::load_fast()              [2ms - bulk_load octree]
```

### Implementation Order

1. **NodeStore first** (biggest impact - 40ms)
2. **NodeSideTable** (15ms)
3. **BlobStore** (10ms)
4. **SymbolStore** (10ms)
5. **Integration test** (verify total time)

### Manifest Formats

#### NodeStore Octree Manifest
```rust
#[derive(Serialize, Deserialize)]
pub struct OctreeManifest {
    pub version: u32,
    pub node_positions: Vec<NodePosition>,  // (id, x, y, z) for each node
    pub node_count: u64,
    pub checksum: u64,
}
```

#### NodeSideTable Manifest
```rust
#[derive(Serialize, Deserialize)]
pub struct SideTableManifest {
    pub version: u32,
    pub index_entries: Vec<(u64, usize)>,  // (node_id, offset) pairs
    pub record_count: u64,
    pub checksum: u64,
}
```

#### BlobStore Manifest
```rust
#[derive(Serialize, Deserialize)]
pub struct BlobStoreManifest {
    pub version: u32,
    pub hash_index: Vec<([u8; 32], u64)>,  // (hash, blob_id) pairs
    pub record_cache: Vec<(u64, BlobRec)>, // (blob_id, record) pairs
    pub header: BlobStoreHeader,
    pub checksum: u64,
}
```

#### SymbolStore Manifest
```rust
#[derive(Serialize, Deserialize)]
pub struct SymbolStoreManifest {
    pub version: u32,
    pub symbol_cache: Vec<(u64, usize)>,           // (symbol_id, offset)
    pub name_index: Vec<(u64, Vec<u64>)>,          // (name_hash, symbol_ids)
    pub node_index: Vec<(u64, Vec<u64>)>,          // (node_id, symbol_ids)
    pub record_count: u64,
    pub checksum: u64,
}
```

### Definition of Done

- [ ] All 4 subsystems have manifest-based loading
- [ ] All TDD tests pass
- [ ] Integration test shows <15ms GeoGraph::open()
- [ ] Integrity validation works (corrupt manifest = rebuild)
- [ ] No regressions in existing tests
- [ ] Code review ready (no TODOs, no stubs)
