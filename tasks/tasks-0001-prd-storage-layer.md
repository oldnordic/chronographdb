## Relevant Files

- `src/main.rs` - Main application logic, will be refactored to use the new storage layer.
- `src/storage/mod.rs` - New module to organize storage-related components.
- `src/storage/data_structures.rs` - New file for defining on-disk compatible `NodeRec`, `EdgeRec`, `WalEntry`, etc.
- `src/storage/manager.rs` - New file for `StorageManager` to handle memory-mapped files.
- `src/storage/node_store.rs` - New file for `NodeStore` implementation (CRUD for nodes).
- `src/storage/edge_store.rs` - New file for `EdgeStore` implementation (CRUD for edges in CSR format).
- `src/storage/wal.rs` - New file for Write-Ahead Log implementation.
- `src/storage/octree_index.rs` - New file for the on-disk Octree/R*-tree index.
- `Cargo.toml` - Project manifest, will be updated to add new dependencies (`zerocopy`, `bytemuck`, `byteorder`, `parking_lot`).
- `tests/storage_integration_tests.rs` - New file for integration tests of the storage layer.

### Notes

- Unit tests should typically be placed alongside the code files they are testing (e.g., `MyComponent.tsx` and `MyComponent.test.tsx` in the same directory).
- Use `cargo test --release` to run tests.

## Tasks

- [x] 1.0 Define On-Disk Data Structures
  - [x] 1.1 Define `NodeRec` for on-disk storage, ensuring `zerocopy` compatibility (e.g., using `bytemuck::Pod`).
  - [x] 1.2 Define `EdgeRec` for on-disk storage, ensuring `zerocopy` compatibility.
  - [x] 1.3 Define `OctreeNode` or similar structure for on-disk octree index, ensuring `zerocopy` compatibility.
  - [x] 1.4 Define `WalEntry` struct for WAL records.
- [x] 2.0 Implement Memory-Mapped File Management
  - [x] 2.1 Create a `StorageManager` struct to encapsulate file paths and `memmap2` instances.
  - [x] 2.2 Implement `StorageManager::open` to open existing files or create new ones with initial capacity.
  - [x] 2.3 Implement `StorageManager::sync_all` to flush changes to disk.
  - [x] 2.4 Implement `StorageManager::resize` for dynamic file resizing.
- [ ] 3.0 Implement Node Storage and Indexing
  - [x] 3.1 Modify `NodeRec` to include `morton_code` for sorting.
  - [x] 3.2 Implement `NodeStore::append` to write `NodeRec` to `nodes.dat` (append-only).
  - [x] 3.3 Implement `NodeStore::read_by_id` for `O(1)` lookup.
  - [x] 3.4 Implement `NodeStore::read_by_morton_range` for spatial queries.
  - [x] 3.5 Adapt `rstar` or implement a basic Octree to index `NodeRec`s based on their spatial position, storing offsets into `nodes.dat`.
- [ ] 4.0 Implement Edge Storage and Adjacency
  - [x] 4.1 Design `edges.csr` format: store edges grouped by source node, potentially sharded by voxel/Morton range.
  - [x] 4.2 Implement `EdgeStore::append` to add edges to `edges.csr`.
  - [ ] 4.3 Implement `EdgeStore::read_adjacency` to retrieve all edges for a given node ID efficiently (zero-copy slice).
- [ ] 5.0 Implement Durability and Recovery
  - [ ] 5.1 Implement `WAL::append` to write `WalEntry` records (e.g., NodeCreate, EdgeCreate) to `store.wal`.
  - [ ] 5.2 Implement `WAL::replay` for crash recovery, reconstructing the in-memory state or applying changes to data files.
  - [ ] 5.3 Implement `CheckpointManager::create_checkpoint` to snapshot the current state of data files.
  - [ ] 5.4 Implement a basic background compaction mechanism to merge append-only deltas and reclaim space.
- [ ] 6.0 Integrate Storage Layer with Existing Algorithms
  - [ ] 6.1 Refactor `Store` struct to use `StorageManager` and new `NodeStore`, `EdgeStore` components.
  - [ ] 6.2 Update `build_store` to initialize the new storage layer and load data from files (if they exist).
  - [ ] 6.3 Modify `node_at` and `edges_for` to read from the new storage layer.
  - [ ] 6.4 Adapt `near_query`, `knn_query`, `oank_k_hops`, `g3_a_star`, and `ssrs_3d` to interact with the new storage layer.
- [ ] 7.0 Develop Testing and Benchmarking Infrastructure
  - [ ] 7.1 Write unit tests for `StorageManager` (file creation, resizing, syncing).
  - [ ] 7.2 Write unit tests for `NodeStore` (append, read by ID, read by Morton range).
  - [ ] 7.3 Write unit tests for `EdgeStore` (append, read adjacency).
  - [ ] 7.4 Write unit tests for `WAL` (append, replay, crash simulation).
  - [ ] 7.5 Update existing algorithm tests to use the new storage layer.
  - [ ] 7.6 Implement benchmarks for storage layer operations (read/write throughput, latency).