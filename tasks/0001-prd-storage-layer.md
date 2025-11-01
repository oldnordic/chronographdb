# GeoGraphDB — Storage Layer PRD (v1)

## 1. Problem / Goal

Traditional graph databases treat *graph topology* as primary and *spatial locality* as a secondary index. GeoGraphDB reverses this assumption: **3D spatial structure and graph adjacency are co-primary**, enabling algorithms like **G3-A***, **VFBFS**, **OAKN**, **D3-kNN**, and **SSRS-3D** to operate cache-hot and IO-efficient.

**Primary Goal:**  
Design a **memory-mapped, append-friendly, crash-safe storage engine** whose **on-disk layout preserves 3D spatial locality & graph adjacency**, using Morton (Z-order) encoding + octree/r*-tree indexing.

---

## 2. Core Functionality (CRUD)

### Nodes
| Operation | Behavior |
|-----------|-----------|
| Create | Append record to `nodes.dat` (mmap), compute Morton key, update index + WAL |
| Read | By ID (offset lookup), by Morton range, by octree cell, by spatial radius |
| Update | Append new version (copy-on-write), tombstone old, compact later |
| Delete | Append tombstone entry, reclaim during compaction |

### Edges
| Operation | Behavior |
|-----------|-----------|
| Create | Append to `edges.csr` shard (CSR per voxel/leaf) |
| Read | CSR gives adjacency slice in a single contiguous read |
| Update/Delete | Tombstone + shard rebuild during compaction |

### Durability
- Write-Ahead Log `store.wal` (append-only)
- Checkpoints + compaction
- Crash recovery by WAL replay

---

## 3. Engine-Facing User Stories

| Story |
|-------|
| As the GeoGraphDB engine, I need **O(1)** lookup of a node by ID so graph traversals never stall. |
| As the engine, I need to fetch **all nodes within radius R** using octree/r*-tree + Morton scan. |
| As the engine, I need **k-hop traversal constrained to a voxel frontier** for VFBFS. |
| As the engine, I need **k-NN search** using spatial index + semantic filter. |
| As the engine, I must **recover after crash** with no data loss beyond last committed txn. |

---

## 4. Scope & Boundaries

### In Scope (MVP)
✅ Memory-mapped files (`nodes.dat`, `edges.csr`, `octree.idx`, `store.wal`)  
✅ Morton encoding (Z-order curve)  
✅ Octree or r*-tree spatial index  
✅ WAL + basic checkpoints  
✅ Append-only writes, background compaction  
✅ CSR adjacency format (voxel-sharded)

### Out of Scope (later phases)
❌ Full MVCC & snapshot isolation  
❌ Smart caching layer (ARC / telemetry)  
❌ Property column store (`props.col`)  
❌ Distributed replication / clustering  
❌ GPU offloading  

---

## 5. Technical Considerations

### Rust Crates
| Purpose | Crate |
|---------|-------|
| mmap storage | `memmap2` |
| spatial index | `rstar` (R*-tree) |
| zero-copy structs | `zerocopy`, `bytemuck` |
| endian-safe IO | `byteorder` |
| lightweight locks | `parking_lot` |
| async IO (optional) | `rio` / `tokio-uring` |
| schema-less fast blobs | `FlatBuffers` / `Cap'n Proto` (optional later) |

### Linux Syscalls & Flags
| Usage | API |
|-------|-----|
| direct IO, avoid page cache | `O_DIRECT` |
| durable commit | `fdatasync()` |
| readahead hinting | `posix_fadvise(SEQUENTIAL|WILLNEED)` |
| preload pages | `readahead(2)` |

### Proven Design Inspirations
- RocksDB LSM pattern (WAL → memtable → SSTable → compaction)  
- Morton/Z-order used in GPU tiling + DB block locality  
- CSR adjacency (cache-efficient graph traversal)

---

## 6. Success Metrics

### Correctness
- Zero corruption after `kill -9` during mixed writes
- WAL replay restores DB to consistent state
- Index cross-checks: octree/r*-tree ↔ on-disk offsets remain valid

### Performance Targets (Single Node, NVMe)
| Operation | Target |
|-----------|--------|
| Spatial k-NN / NEAR | P95 < 1–2 ms @ 1M nodes |
| k-hop traversal | ≥ 3× faster than naïve BFS |
| Sequential write throughput | ~ device limit (GB/s) |
| Compaction impact | p99 write latency < 50 ms |

### Resource Efficiency
- Index overhead ≤ 20% of dataset
- Lower CPU% when using batched IO / readahead hints

---

## 7. Proposed File Layout

 /data/
nodes.dat # Morton-sorted node records
edges.csr # CSR adjacency, voxel-sharded
octree.idx # spatial index
store.wal # write-ahead log
checkpoints/
0001.chk
0002.chk 
---

## 8. MVP Acceptance Checklist

- [ ] mmap read/write interface implemented
- [ ] WAL append + replay working
- [ ] Morton key generator + validator
- [ ] r*-tree or octree index build + query
- [ ] CSR adjacency reader (zero-copy)
- [ ] CRUD unit tests + crash simulation tests
- [ ] `cargo test --release` passes with no unsafe UB
- [ ] Benchmarks for: NEAR, k-NN, k-hop, append

---

## 9. Next Steps (Post-MVP)

1. Add MVCC snapshot reads  
2. Add property column store w/ compression  
3. Implement page heat telemetry + ARC cache  
4. Integrate GPU offload path (optional)  
5. Clustered replication protocol  

---

**End of Document**