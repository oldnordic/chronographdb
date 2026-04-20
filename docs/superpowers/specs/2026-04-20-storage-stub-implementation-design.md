# Storage Stub Implementation Design

**Date:** 2026-04-20
**Author:** Claude Code
**Status:** Design Approved - Pending Implementation

## Executive Summary

This document describes the implementation of 5 critical stub operations across 6 phases in the GeoMetriDB storage layer. Each phase is independently implementable and testable, building incrementally toward a complete persistence and deletion system.

**Operations to implement:**
1. `tombstone_edge()` - Mark edge as deleted (lazy deletion)
2. `sync_all()` - Flush all memory-mapped segments to disk
3. `persist_manifest()` - Write manifest metadata atomically
4. `checkpoint()` - Full WAL-based checkpoint
5. `delete_edge()` - Immediate edge removal from adjacency list
6. `compact_edges()` - Global cleanup of tombstoned edges

**Implementation strategy:** One operation per phase, fully tested before proceeding.

## Architecture

### Layered Persistence Architecture

```
Application Layer (EdgeStore, Store)
    ↓
StorageBackend Trait (interface)
    ↓
StorageManager / LazyStorageManager (implementation)
    ↓
Memory-Mapped Files (nodes, edges, WAL, manifest)
    ↓
Disk Storage (fsync, flush)
```

### Design Principles

1. **Incremental correctness** - Each phase is independently testable and complete
2. **WAL-first** - All mutations go through WAL before touching main storage
3. **MVCC-aware** - Tombstone flags work with existing temporal versioning
4. **Crash recovery** - Checkpointing enables safe recovery from WAL replay
5. **Performance** - Lazy operations defer work, compaction batches cleanup

### Implementation Phases

| Phase | Operation | Type | Dependencies |
|-------|-----------|------|--------------|
| 1 | `tombstone_edge()` | Mutation | None |
| 2 | `sync_all()` | Flush | None |
| 3 | `persist_manifest()` | Flush | None |
| 4 | `checkpoint()` | Flush + WAL | sync_all, persist_manifest |
| 5 | `delete_edge()` | Mutation | tombstone_edge |
| 6 | `compact_edges()` | Maintenance | tombstone_edge |

## Phase 1: `tombstone_edge()` Implementation

### Signature
```rust
pub fn tombstone_edge(&self, src: u64, dst: u64) -> Result<()>
```

### Implementation Details

1. **Find the edge** in src node's adjacency list:
   - Get src node's `edge_off` and `edge_len`
   - Iterate edges from `edge_off` to `edge_off + edge_len`
   - Match edge where `edge_rec.dst == dst`

2. **Mark as tombstoned:**
   - Set `edge_rec.flags |= EDGE_FLAG_TOMBSTONE`
   - Write back to storage via `write_edge_at()`

3. **Error handling:**
   - Return error if src node doesn't exist
   - Return error if edge not found
   - Return error if edge already tombstoned (or Ok for idempotency)

### New Helper Required

```rust
pub fn write_edge_at(&self, index: u32, record: &EdgeRec) -> Result<()> {
    let edge_size = size_of::<EdgeRec>() as u64;
    let mut edges_lock = self.edges.write();
    let mmap = edges_lock.ensure_mapped()?;
    let offset = SEGMENT_HEADER_LEN + index as u64 * edge_size;

    if offset + edge_size as usize > mmap.len() {
        bail!("Edge index {} out of bounds", index);
    }

    mmap[offset..offset + edge_size as usize].copy_from_slice(bytemuck::bytes_of(record));
    Ok(())
}
```

### Key Considerations

- **No WAL entry** - Called after `EdgeStore::tombstone()` writes WAL entry
- **Read-modify-write** - Need to add `write_edge_at()` helper
- **Idempotent** - Calling twice should return Ok (already tombstoned)
- **Thread-safe** - Uses existing RwLock on edges segment

### Testing Requirements

- Tombstone edge, verify flag is set
- Tombstone non-existent edge → error
- Tombstone already-tombstoned edge → Ok (idempotent)
- Read adjacency excludes tombstoned edges
- Thread-safety test (concurrent tombstones)

## Phase 2: `sync_all()` Implementation

### Signature
```rust
pub fn sync_all(&self) -> Result<()>
```

### Implementation Details

1. **Flush all memory-mapped segments:**
   - Nodes mmap: `mmap.flush()`
   - Edges mmap: `mmap.flush()`
   - Octree mmap: `mmap.flush()`
   - WAL mmap: `mmap.flush()`

2. **Use platform-specific fsync:**
   - Linux: `libc::fsync(fd)` via `nix::fs::fsync`
   - Fallback: `mmap.flush()` + `file.sync_all()`

3. **Error handling:**
   - Continue flushing all segments even if one fails
   - Return error if any segment fails
   - Return aggregated error with all failures

### Pseudo-code

```rust
let mut errors = Vec::new();

// Flush nodes
if let Err(e) = self.nodes.read().flush() {
    errors.push(format!("nodes: {}", e));
}

// Flush edges
if let Err(e) = self.edges.read().flush() {
    errors.push(format!("edges: {}", e));
}

// Flush octree
if let Err(e) = self.octree.write().flush() {
    errors.push(format!("octree: {}", e));
}

// Flush WAL
if let Err(e) = self.wal.write().flush() {
    errors.push(format!("wal: {}", e));
}

if !errors.is_empty() {
    bail!("sync_all failed: {}", errors.join(", "));
}

Ok(())
```

### Key Considerations

- **Not a WAL checkpoint** - Just flushes current mmap state to disk
- **Crash consistency** - Ensures all flushed data survives crash
- **Performance** - May be slow on large databases, use sparingly
- **Thread-safe** - Uses existing RwLock on each segment

### Testing Requirements

- Sync all segments, verify file flush
- Sync with corrupt segment → error handling
- Concurrent sync calls (thread safety)
- Crash simulation + verify data survives

## Phase 3: `persist_manifest()` Implementation

### Signature
```rust
pub fn persist_manifest(&self, clean: bool) -> Result<()>
```

### Implementation Details

1. **Get current manifest state:**
   - Acquire manifest lock (already `self.manifest.lock()`)
   - Clone current manifest struct

2. **Serialize manifest:**
   - Use `bincode::serialize()` or manual byte layout
   - Include: next_node_id, next_edge_id, checkpoint_lsn, last_committed_tx

3. **Write to manifest file:**
   - Path: `{base_path}/manifest.bin`
   - Write atomic: write to temp file, then rename
   - Fsync after write

4. **Optional cleanup (if `clean == true`):**
   - Truncate WAL to checkpoint position
   - Reclaim space from tombstoned records

### Manifest Structure

```rust
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Manifest {
    pub magic: u32,           // 0x47444D4D ("GDMM")
    pub version: u32,          // Manifest format version
    pub next_node_id: u64,
    pub next_edge_id: u64,
    pub checkpoint_lsn: u64,
    pub last_committed_tx: u64,
}
```

### Pseudo-code

```rust
let manifest = self.manifest.lock().clone();

// Serialize
let bytes = bincode::serialize(&manifest)?;

// Atomic write
let temp_path = format!("{}.tmp", self.manifest_path);
let mut file = File::create(&temp_path)?;
file.write_all(&bytes)?;
file.sync_all()?;

// Atomic rename
std::fs::rename(&temp_path, &self.manifest_path)?;

// Optional cleanup
if clean {
    self.truncate_wal(manifest.checkpoint_lsn)?;
}

Ok(())
```

### Key Considerations

- **Atomic update** - Prevents partial manifest writes
- **Crash recovery** - Recovery reads manifest to determine last consistent state
- **Versioning** - Include version field for future compatibility
- **Thread-safe** - Uses existing manifest lock

### Testing Requirements

- Persist manifest, verify file created
- Reload manifest, verify data integrity
- Atomic update test (crash during write)
- Clean vs. persist mode

## Phase 4: `checkpoint()` Implementation

### Signature
```rust
pub fn checkpoint(&self) -> Result<u64>
```

### Implementation Details

1. **Flush WAL entries:**
   - Get current WAL LSN (last written entry)
   - Ensure all WAL entries are persisted

2. **Flush all storage:**
   - Call `self.sync_all()` to flush mmaps to disk

3. **Update manifest:**
   - Set `manifest.checkpoint_lsn = current_wal_lsn`
   - Call `self.persist_manifest(false)` to save

4. **Return checkpoint LSN** (caller may want to know what was checkpointed)

### WAL Checkpointing Strategy

- **Fuzzy checkpoint** - Don't truncate WAL, just record LSN
- **Future enhancement** - Clean checkpoint can truncate WAL (via `persist_manifest(true)`)

### Error Handling

- If `sync_all()` fails, don't update manifest
- If `persist_manifest()` fails, checkpoint failed but data is flushed
- Return error on any failure

### Pseudo-code

```rust
// Get current WAL position
let current_lsn = self.get_current_wal_lsn();

// Flush all storage
self.sync_all()
    .context("failed to sync storage during checkpoint")?;

// Update and persist manifest
{
    let mut manifest = self.manifest.lock();
    manifest.checkpoint_lsn = current_lsn;
}
self.persist_manifest(false)
    .context("failed to persist manifest during checkpoint")?;

Ok(current_lsn)
```

### Key Considerations

- **Crash recovery** - On restart, replay WAL from `checkpoint_lsn` onwards
- **Not a full snapshot** - Doesn't copy data, just ensures consistency point
- **Performance** - May take time on large databases
- **Atomicity** - Either all succeed or none (transactional)

### Testing Requirements

- Full checkpoint cycle
- Crash before checkpoint → WAL replay
- Crash after checkpoint → recovery from checkpoint
- Checkpoint LSN tracking

## Phase 5: `delete_edge()` Implementation

### Signature
```rust
pub fn delete_edge(&self, src: u64, dst: u64) -> Result<()>
```

### Implementation Details

1. **Find edge index:**
   - Get src node's adjacency list (`edge_off`, `edge_len`)
   - Iterate to find edge where `edge_rec.dst == dst`
   - Record the edge index

2. **Remove from adjacency list:**
   - Shift all subsequent edges left by one position
   - Update src node's `edge_len -= 1`
   - Write back modified src node

3. **Mark edge slot as free (optional):**
   - Write zeroed EdgeRec to the freed slot
   - Or leave it (will be overwritten by future appends)

### Pseudo-code

```rust
// Get src node
let src_node = self.get_node_record(src)?;

// Find edge index
let edge_index = self.find_edge_index(&src_node, dst)?;

// Remove from adjacency list by shifting
self.remove_edge_from_list(src, edge_index)?;

// Update node edge_len
let mut src_node = self.get_node_record(src)?;
src_node.edge_len -= 1;
self.write_node_at(&src_node)?;

Ok(())
```

### Helper: Find Edge Index

```rust
fn find_edge_index(&self, node: &NodeRec, dst: u64) -> Result<u32> {
    for i in 0..node.edge_len {
        let edge_idx = node.edge_off + i;
        let edge = self.read_edge_raw(edge_idx)?;
        if edge.dst == dst {
            return Ok(edge_idx);
        }
    }
    bail!("Edge from {} to {} not found", node.id, dst);
}
```

### Helper: Remove Edge from List

```rust
fn remove_edge_from_list(&self, src: u64, edge_index: u32) -> Result<()> {
    let src_node = self.get_node_record(src)?;
    let last_index = src_node.edge_off + src_node.edge_len - 1;

    // Shift all edges after edge_index left by one
    for i in edge_index..last_index {
        let next_edge = self.read_edge_raw(i + 1)?;
        self.write_edge_at(i, &next_edge)?;
    }

    Ok(())
}
```

### Error Handling

- Return error if src node doesn't exist
- Return error if edge not found
- Return error if src/dst nodes are tombstoned

### Comparison with `tombstone_edge()`

| Aspect | `tombstone_edge()` | `delete_edge()` |
|--------|-------------------|-----------------|
| Cost | O(1) - single write | O(N) - shift + update |
| Space | Keeps edge record | Reclaims space (eventually) |
| Immediate | No (filtered at read) | Yes (removed from list) |
| Use case | High-frequency deletion | Low-frequency cleanup |

### Key Considerations

- **Expensive operation** - O(N) where N = number of edges from src
- **Fragmentation** - Leaves gaps in edge storage (compaction needed)
- **Not WAL-logged** - Caller (EdgeStore) must write WAL entry first
- **Alternative** - Use `tombstone_edge()` for lazy deletion

### Testing Requirements

- Delete edge, verify removed from adjacency
- Delete non-existent edge → error
- Compare tombstone vs. delete performance
- Thread-safety test

## Phase 6: `compact_edges()` Implementation

### Signature
```rust
pub fn compact_edges(&self) -> Result<CompactionStats>
```

### Implementation Details

1. **Scan all edges:**
   - Iterate entire edge storage
   - Separate into two buckets: live and tombstoned

2. **Rewrite edge storage:**
   - Create temporary edge file
   - Write only live edges sequentially
   - Update all node `edge_off` offsets

3. **Atomic swap:**
   - Rename old edges file to backup
   - Rename new file to edges file
   - Remap memory-mapped region

4. **Update manifest:**
   - Increment manifest format version (optional)
   - Call `persist_manifest(false)`

5. **Return compaction statistics:**
   - Number of edges removed
   - Space reclaimed (bytes)

### Node Offset Update Problem

**Challenge:** Moving edges changes indices, need to update all node `edge_off` pointers

**Solution:** Maintain mapping table: old_index → new_index

### Pseudo-code

```rust
let mut live_edges = Vec::new();
let mut index_map = HashMap::new();

// First pass: collect live edges and build index map
for (idx, edge) in self.enumerate_all_edges()? {
    if edge.flags & EDGE_FLAG_TOMBSTONE == 0 {
        index_map.insert(idx, live_edges.len() as u32);
        live_edges.push(edge);
    }
}

// Second pass: update node offsets
for node_id in self.all_node_ids()? {
    let mut node = self.get_node_record(node_id)?;
    if node.edge_len > 0 {
        let old_off = node.edge_off;
        if let Some(&new_off) = index_map.get(&old_off) {
            node.edge_off = new_off;
            self.write_node_at(&node)?;
        }
    }
}

// Rewrite edges file to temporary location
let temp_path = format!("{}.compacting", self.edges_path);
self.write_edges_to_file(&temp_path, &live_edges)?;

// Atomic swap
let backup_path = format!("{}.backup", self.edges_path);
std::fs::rename(self.edges_path, &backup_path)?;
std::fs::rename(&temp_path, self.edges_path)?;

// Remap edges segment
self.remap_edges()?;

// Cleanup backup
std::fs::remove_file(&backup_path)?;

Ok(CompactionStats {
    edges_removed: original_count - live_edges.len(),
    space_reclaimed: space_before - space_after,
})
```

### Key Considerations

- **Very expensive** - O(Nodes + Edges), full table scan
- **Requires exclusive access** - No concurrent operations during compaction
- **Crash safety** - Keep backup until compaction confirmed
- **Background operation** - Should run during low-traffic periods

### Testing Requirements

- Compact empty database (no-op)
- Compact with tombstoned edges
- Verify node offsets updated correctly
- Verify space reclaimed
- Concurrent reads during compaction (should fail or queue)

## Testing Strategy Summary

Each phase will have comprehensive tests before moving to the next:

### Phase 1 Tests
- Tombstone edge, verify flag is set
- Tombstone non-existent edge → error
- Tombstone already-tombstoned edge → Ok (idempotent)
- Read adjacency excludes tombstoned edges
- Thread-safety test (concurrent tombstones)

### Phase 2 Tests
- Sync all segments, verify file flush
- Sync with corrupt segment → error handling
- Concurrent sync calls (thread safety)
- Crash simulation + verify data survives

### Phase 3 Tests
- Persist manifest, verify file created
- Reload manifest, verify data integrity
- Atomic update test (crash during write)
- Clean vs. persist mode

### Phase 4 Tests
- Full checkpoint cycle
- Crash before checkpoint → WAL replay
- Crash after checkpoint → recovery from checkpoint
- Checkpoint LSN tracking

### Phase 5 Tests
- Delete edge, verify removed from adjacency
- Delete non-existent edge → error
- Compare tombstone vs. delete performance
- Thread-safety test

### Phase 6 Tests
- Compact empty database (no-op)
- Compact with tombstoned edges
- Verify node offsets updated correctly
- Verify space reclaimed
- Concurrent reads during compaction (should fail or queue)

## Risk Assessment

### Technical Risks

1. **Edge offset corruption (Phase 6)** - Updating all node offsets during compaction
   - **Mitigation:** Maintain index map, update transactionally
   - **Fallback:** Keep backup file until compaction verified

2. **WAL replay complexity (Phase 4)** - Checkpoint enables WAL replay
   - **Mitigation:** Start with fuzzy checkpoint, defer WAL truncation
   - **Fallback:** Document checkpoint LSN in recovery code

3. **Performance degradation (Phase 5)** - O(N) edge deletion
   - **Mitigation:** Document performance characteristics
   - **Fallback:** Recommend tombstone for high-frequency deletions

### Operational Risks

1. **Compaction downtime (Phase 6)** - Requires exclusive access
   - **Mitigation:** Run during low-traffic periods
   - **Monitoring:** Track compaction duration

2. **Data loss during migration (All phases)**
   - **Mitigation:** Atomic operations, backup files
   - **Testing:** Comprehensive crash simulation tests

## Success Criteria

Each phase is complete when:

1. **Implementation complete** - All code written and compiles
2. **Tests passing** - All phase-specific tests pass
3. **Documentation updated** - Code documented with examples
4. **Manual testing** - Verified manually with real data
5. **No regressions** - Existing tests still pass

## Next Steps

1. **Implement Phase 1** - `tombstone_edge()` + `write_edge_at()` helper
2. **Test Phase 1** - Comprehensive test coverage
3. **Review and approve** - Design review before proceeding
4. **Proceed to Phase 2** - `sync_all()` implementation
5. **Continue through Phase 6**

## Appendix: Data Structures

### EdgeRec Structure

```rust
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct EdgeRec {
    pub dst: u64,
    pub w: f32,
    pub flags: u32,          // EDGE_FLAG_TOMBSTONE = 0x1
    pub begin_ts: u64,
    pub end_ts: u64,
    pub tx_id: u64,
    pub visibility: u8,
    pub _padding: [u8; 7],
}
```

### NodeRec Structure (relevant fields)

```rust
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct NodeRec {
    pub id: u64,
    pub edge_off: u32,       // Starting edge index
    pub edge_len: u32,       // Number of edges
    pub flags: u32,          // NODE_FLAG_TOMBSTONE = 0x1
    // ... other fields
}
```

### Constants

```rust
pub const EDGE_FLAG_TOMBSTONE: u32 = 0x1;
pub const NODE_FLAG_TOMBSTONE: u32 = 0x1;
```
