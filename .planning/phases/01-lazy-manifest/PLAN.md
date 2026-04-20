# Phase 1: Lazy Chunk Manifest Loading
## TDD Implementation - No Stubs, No Placeholders, Only Real Code

### Objective
Eliminate the O(N) cold-start penalty by persisting the chunk index manifest to disk.
Current: 82ms cold start for 1M nodes
Target: ~1ms cold start (load 27KB manifest instead of scanning 140MB)

### Success Criteria
1. Test passes: `test_manifest_lazy_loading()` - verifies manifest is created and loaded
2. Test passes: `test_cold_start_performance()` - verifies < 5ms cold start
3. Test passes: `test_manifest_integrity()` - verifies checksum validation
4. No TODO comments in code
5. No stub functions - all code is production-ready

### Files to Modify
1. `crates/geometridb_swarm_infrastructure/src/voxel_block/persistent_store.rs` - Core implementation
2. `crates/geometridb_swarm_infrastructure/src/swarm/mod.rs` - Shutdown integration
3. `crates/geometridb_swarm_infrastructure/tests/manifest_tdd.rs` - NEW: TDD tests

### Architecture
```
Current Flow (SLOW):
  Cold Start -> Open StorageManager -> Scan all 1M nodes -> Build HashMap -> Ready
                     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
                           82ms penalty

New Flow (FAST):
  Cold Start -> Load manifest.bin (27KB) -> Ready
                    ^^^^^^^^^^^^^^^^^^
                         ~1ms
                     
  Write Path: Update nodes -> Update in-memory index -> Shutdown -> Persist manifest
```

### Manifest Format (bincode)
```rust
pub struct ChunkManifest {
    pub version: u32,                    // Format version
    pub chunks: HashMap<ChunkId, Vec<u64>>,  // Chunk -> Node IDs
    pub node_count: u64,                 // For validation
    pub checksum: u64,                   // Integrity check
}
```

### TDD Approach
1. RED: Write test that expects lazy loading to work
2. GREEN: Implement minimal code to make test pass
3. REFACTOR: Optimize while keeping tests green
