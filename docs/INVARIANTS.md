# GeoMetriDB Invariants

Engineering invariants and durable truths about GeoMetriDB. These are statements of fact backed by code, tests, and design decisions.

## Storage New Invariants

### KV Cache Store

1. **Concurrent Read Safety**
   - Read operations (`get_block`, `read_block_payload`, `query_kv_for_sequence`) are safe to call concurrently from multiple threads
   - Implemented via `RwLock<HashMap<...>>` on internal metadata structures
   - Payload access uses `Arc<Mutex<MmapMut>>` for thread safety

2. **Write Exclusivity**
   - Write operations (`append_block`, `fork_sequence`, `evict_cold`) require `&mut self`
   - No concurrent write support by design
   - Attempting concurrent writes through `Arc` will fail at compile time

3. **Read-Write Concurrency Limitation**
   - Concurrent read+write is NOT supported
   - A writer must have exclusive access
   - Readers can proceed concurrently only when no writer holds the lock

4. **Clone Semantics**
   - `get_block` returns `Option<KvBlockRec>` (cloned), not a reference
   - This is intentional for thread safety
   - Overhead: ~64 bytes per clone

5. **Persistence Guarantee**
   - `flush()` persists index and payload data to disk
   - Data is recoverable after reopen if `flush()` was called
   - Unflushed data may be lost on crash

### Blob Store

1. **Content Addressing**
   - Blobs are addressed by content hash
   - Same content → same blob ID (deduplication)
   
2. **Reference Counting**
   - Blobs start with ref_count = 0 (unreferenced)
   - `retain()` increments, `release()` decrements
   - GC reclaims unreferenced blobs

3. **Tombstoning**
   - Deleted blobs are tombstoned, not immediately removed from files
   - Physical compaction is deferred
   - `size == 0 && compressed_size == 0` indicates tombstoned record

4. **Deduplication**
   - Concurrent stores of identical content result in single blob
   - Race condition handled: first store wins, others get existing ID

### Property Store

1. **Storage Model**
   - Large values → BlobStore
   - Small values + metadata → NodeSideTable
   
2. **Node ID Validity**
   - Node ID 0 is invalid for property storage
   - Property operations on node 0 will fail

3. **Atomicity**
   - Property storage is not atomic across multiple properties
   - Partial failure possible (some properties stored, others not)

## API Layer Invariants

### Store API

1. **No Internal Bypass**
   - API layer (GeoGraph) must not access `storage_manager` directly
   - All access through Store public methods
   - Enforced by code review, not by compiler

2. **Method Stability**
   - `node_count()` and `edge_count()` are stable (repeatable reads)
   - No side effects from calling these methods

3. **Thread Safety**
   - `&self` methods are safe for concurrent read
   - `&mut self` methods require exclusive access

### GeoGraph API

1. **Property Storage Path**
   - Properties stored via `store_node_properties()` which takes `&self`
   - Thread-safe for concurrent property storage
   - No need for `Arc::get_mut()` (removed in recent cleanup)

2. **KV Cache Access**
   - `kv_cache_store()` returns `Option<&Arc<KvCacheStore>>`
   - Caller can clone the Arc for thread sharing
   - Concurrent reads safe, writes require exclusive Arc access

## Concurrency Invariants

1. **Read-Read Concurrent**
   - Multiple readers can proceed simultaneously
   - Applies to: storage_new read methods, Store count methods, GeoGraph queries

2. **Read-Write Exclusive**
   - Readers block writers (RwLock behavior)
   - Writers block readers
   - Applies to: all metadata modifications

3. **Write-Write Exclusive**
   - Only one writer at a time
   - Enforced by `&mut self` or lock acquisition

## Persistence Invariants

1. **WAL Durability**
   - WAL entries flushed before node/edge data
   - Crash recovery replays WAL
   - Data consistency maintained across crashes

2. **Index Consistency**
   - Octree is in-memory only (rebuilt on open)
   - LSTS slices provide temporal query capability
   - Storage manager provides node/edge records

3. **Reopen Consistency**
   - Data written and flushed is recoverable
   - Octree rebuilt from storage on open
   - LSTS rebuilt if present

## GC Invariants

1. **Blob GC**
   - Only unreferenced blobs (ref_count = 0) are reclaimed
   - Pinned/shared blobs are never reclaimed
   - GC is incremental (not stop-the-world)

2. **KV Eviction**
   - Only unpinned, unshared blocks can be evicted
   - `evict_cold()` respects pinning
   - Eviction is manual (not automatic)

## Testing Invariants

1. **Storage Tests**
   - 110 tests covering storage_new
   - All pass reliably
   - Concurrent access patterns tested

2. **Integration Tests**
   - 18 tests covering API → Store → storage_new integration
   - All pass reliably
   - Property round-trip, KV operations, concurrent access covered

3. **Benchmarks**
   - Compilation verified
   - Some benchmarks fail in resource-constrained environments (mmap exhaustion)
   - Tests always pass (benchmarks are stress tests, not correctness tests)

## Known Violations / Workarounds

1. **perf::auto_tuner Test**
   - Test assumes CPU count ≥ 2
   - Fails in single-CPU environments
   - Not related to storage work

2. **Benchmark Memory Pressure**
   - Heavy concurrent allocation in benchmarks can exhaust mmap regions
   - Does not affect production/test behavior
   - Mitigation: Run benchmarks individually if needed

## Version

These invariants describe GeoMetriDB as of the storage hardening phase completion. Future changes may update specific invariants; this document should be maintained accordingly.
