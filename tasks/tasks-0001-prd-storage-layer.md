## Relevant Files

- `src/main.rs` - Entry point; must be refactored to initialize from persisted storage instead of synthetic data.
- `src/storage/mod.rs` - Module root re-exporting storage components.
- `src/storage/data_structures.rs` - Zero-copy structs (`NodeRec`, `EdgeRec`, `WalEntry`, `OctreeNode`) shared by stores.
- `src/storage/manager.rs` - Memory-mapped file coordinator; handles WAL replay, resizing, checkpoints, compaction.
- `src/storage/node_store.rs` - Node CRUD logic; append, lookup, spatial index maintenance.
- `src/storage/edge_store.rs` - Edge CSR writer/reader; updates node edge metadata.
- `src/storage/wal.rs` - Write-Ahead Log API surface (append, iterate, replay) to be implemented.
- `src/storage/octree_index.rs` - Persisted octree/R*-tree index builder and query helpers (new file).
- `tests/storage_integration_tests.rs` - End-to-end coverage: CRUD, crash recovery, spatial queries.
- `Cargo.toml` - Add storage dependencies (`zerocopy`, `byteorder`, `parking_lot`, etc.) and feature flags.

### Notes

- Unit tests should typically be placed alongside the code files they are testing (e.g., `MyComponent.tsx` and `MyComponent.test.tsx` in the same directory).
- Use `cargo test --release` to run tests.
- Storage layer must remain append-friendly, crash-safe, and Morton-preserving per PRD.

### Achievements

- Added binary `manifest.meta` tracking logical lengths, `next_node_id`, and clean shutdown state so clean exits skip redundant WAL replay.
- Node and edge stores now write directly into mmap-backed files, rebuild spatial indices on startup, and maintain CSR adjacency metadata.
- `build_store` respects `GEODB_BASE_PATH`/`GEODB_RESET` for isolated datasets, enabling tests to run against fresh storage images.
- Tombstones for nodes and edges are tracked via flags, WAL entries, and compaction rewrites CSR shards to purge deleted records.

## Tasks

- [x] 1.0 Define On-Disk Data Structures
  - [x] 1.1 Define `NodeRec` for on-disk storage, ensuring `zerocopy` compatibility (e.g., using `bytemuck::Pod`).
  - [x] 1.2 Define `EdgeRec` for on-disk storage, ensuring `zerocopy` compatibility.
  - [x] 1.3 Define `OctreeNode` or similar structure for on-disk octree index, ensuring `zerocopy` compatibility.
  - [x] 1.4 Define `WalEntry` struct for WAL records.
- [ ] 2.0 Implement Memory-Mapped File Management
  - [x] 2.1 Create a `StorageManager` struct to encapsulate file paths and `memmap2` instances.
  - [x] 2.2 Implement `StorageManager::open` to open existing files or create new ones with initial capacity, discover existing logical lengths, and seed next IDs.
  - [x] 2.3 Implement `StorageManager::sync_all` to flush changes to disk.
  - [x] 2.4 Implement `StorageManager::resize` helpers that grow files safely and remap without data loss.
  - [x] 2.5 Track logical lengths, free space, and high-water marks for each mapped file.
  - [x] 2.6 Rework WAL replay to populate files incrementally, update in-memory cursors, and guard against overreads.
  - [x] 2.7 Persist manifest/checkpoint metadata so clean shutdowns skip redundant WAL replays.
- [ ] 3.0 Implement Node Storage and Indexing
  - [x] 3.1 Modify `NodeRec` to include `morton_code` for sorting.
  - [x] 3.2 Implement `NodeStore::append` to write `NodeRec` directly into `nodes.dat`, resizing as needed and returning durable offsets.
  - [x] 3.3 Implement `NodeStore::read_by_id` for `O(1)` lookup backed by persisted data (no synthetic defaults).
  - [x] 3.4 Implement `NodeStore::read_by_morton_range` for spatial queries (Morton-sorted scans or index assists).
  - [x] 3.5 Adapt `rstar` or implement a basic Octree to index `NodeRec`s based on spatial position, storing offsets into `nodes.dat`.
  - [x] 3.6 Rebuild in-memory spatial indices on startup from `nodes.dat`/octree.
  - [x] 3.7 Support tombstones and copy-on-write updates flagged for compaction.
- [ ] 4.0 Implement Edge Storage and Adjacency
  - [x] 4.1 Design `edges.csr` format: store edges grouped by source node, potentially sharded by voxel/Morton range.
  - [x] 4.2 Implement `EdgeStore::append` to add edges to `edges.csr`, updating node edge offsets atomically.
  - [x] 4.3 Implement `EdgeStore::read_adjacency` to retrieve all edges for a given node ID efficiently (zero-copy slice).
  - [x] 4.4 Handle edge tombstones and rebuild CSR shards during compaction.
- [ ] 5.0 Implement Durability and Recovery
  - [x] 5.1 Implement `WAL::append` to write `WalEntry` records (e.g., NodeCreate, EdgeCreate) to `store.wal`.
  - [x] 5.2 Implement `WAL::replay` for crash recovery, reconstructing the in-memory state or applying changes to data files.
  - [x] 5.3 Implement `CheckpointManager::create_checkpoint` to snapshot the current state of data files.
  - [x] 5.4 Implement a basic background compaction mechanism to merge append-only deltas and reclaim space.
  - [ ] 5.5 Validate WAL + checkpoint correctness with crash-simulation tests.
  - [x] 5.6 Record manifest metadata (active segments, last durable WAL offset) for quick restarts.
- [ ] 6.0 Integrate Storage Layer with Existing Algorithms
  - [x] 6.1 Refactor `Store` struct to use `StorageManager` and new `NodeStore`, `EdgeStore` components.
  - [x] 6.2 Update `build_store` to initialize the new storage layer, load existing data, and seed indices.
  - [x] 6.3 Modify `node_at` and `edges_for` to read from the new storage layer with robust error handling.
  - [x] 6.4 Adapt `near_query`, `knn_query`, `oank_k_hops`, `g3_a_star`, and `ssrs_3d` to interact with the new storage layer.
  - [ ] 6.5 Remove synthetic graph bootstrapping once persisted data path passes tests.
  - [ ] 6.6 Add instrumentation/logging for storage performance (cache hits, IO stats).
- [ ] 7.0 Develop Testing and Benchmarking Infrastructure
  - [ ] 7.1 Write unit tests for `StorageManager` (file creation, resizing, syncing).
  - [ ] 7.2 Write unit tests for `NodeStore` (append, read by ID, read by Morton range).
  - [ ] 7.3 Write unit tests for `EdgeStore` (append, read adjacency).
  - [ ] 7.4 Write unit tests for `WAL` (append, replay, crash simulation).
  - [x] 7.5 Update existing algorithm tests to use the new storage layer.
  - [ ] 7.6 Implement benchmarks for storage layer operations (read/write throughput, latency).
  - [ ] 7.7 Add integration test for crash → replay → compaction workflow covering spatial queries.
