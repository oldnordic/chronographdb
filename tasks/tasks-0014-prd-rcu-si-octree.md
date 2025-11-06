## Relevant Files

- `src/concurrency/rcu_si.rs` - RCU-SI implementation with generation-based octree copies
- `src/concurrency/generation.rs` - Generation management with gen_id
- `src/concurrency/offpath.rs` - Off-path subtree building with copy-on-write
- `src/spatial/octree_rcu.rs` - Octree with RCU-SI generation-based copying
- `src/concurrency/atomic_swap.rs` - Atomic pointer swap with global epoch barrier
- `src/concurrency/reader_pin.rs` - Reader pinning with generation consistency
- `src/concurrency/quiescent.rs` - Quiescent state protocol for garbage collection
- `src/concurrency/epoch_barrier.rs` - Global epoch barrier for atomic swaps
- `src/storage/generation_store.rs` - Storage for generation-based octree copies
- `Cargo.toml` - Add verification dependencies (loom, lean, kani, dafny)
- `.github/workflows/rcu-si.yml` - CI pipeline for RCU-SI testing

### Notes

- What it is: Generation-based octree copies: writers build new subtrees off-path, then publish a single atomic pointer swap guarded by a global epoch barrier. Readers pin a generation and never block.
- Where to use it: Read-heavy zones, large static tiles, precomputed navigation meshes—when you want extreme read throughput and simple reader code.
- Core idea: Each subtree has a gen_id. A transaction creates a new subtree (copy-on-write) with gen_id'. Publish via atomic swap + epoch advance. GC old gen once all readers quiesce (epoch > max(reader_epoch)).
- Fine for moderate write rates; deltas are consolidated before publish.
- Why it helps: A simpler alternative to A+D for parts of the world that don't churn as much. Coexists with A+D: hot voxels use A+D; cold tiles use RCU-SI.
- Verification hooks: Loom (swap vs. read pinning), Lean (monotone generation visibility), Kani (epoch arithmetic), Dafny (quiescent state protocol).

## Tasks

- [ ] 1.0 Design and architecture
  - [ ] 1.1 Design generation-based octree copies with off-path subtree building
  - [ ] 1.2 Design generation management with gen_id and gen_id'
  - [ ] 1.3 Design off-path subtree building with copy-on-write semantics
  - [ ] 1.4 Design atomic pointer swap with global epoch barrier
  - [ ] 1.5 Design reader pinning with generation consistency
  - [ ] 1.6 Design quiescent state protocol for garbage collection

- [ ] 2.0 Implement RCU-SI core
  - [ ] 2.1 Implement generation format with unique identifiers for subtrees
  - [ ] 2.2 Implement off-path subtree building with copy-on-write
  - [ ] 2.3 Implement consolidation of deltas before publish
  - [ ] 2.4 Implement atomic pointer swap with global epoch barrier
  - [ ] 2.5 Implement reader pinning with generation consistency
  - [ ] 2.6 Implement quiescent state protocol for garbage collection

- [ ] 3.0 Implement spatial integration
  - [ ] 3.1 Implement octree with RCU-SI generation-based copying
  - [ ] 3.2 Implement spatial queries that work with generation-based octree
  - [ ] 3.3 Implement read-heavy zone support for large static tiles
  - [ ] 3.4 Implement precomputed navigation mesh support
  - [ ] 3.5 Implement extreme read throughput with simple reader code

- [ ] 4.0 Implement mode coexistence
  - [ ] 4.1 Implement coexistence with A+D: hot voxels use A+D; cold tiles use RCU-SI
  - [ ] 4.2 Implement placement policy for hot vs. cold tile classification
  - [ ] 4.3 Implement migration between modes: A+D subtree that cools → compact into LSTS slice
  - [ ] 4.4 Implement migration between modes: RCU-SI subtree that heats up → switch to A+D on next publish
  - [ ] 4.5 Implement mode selection based on workload patterns

- [ ] 5.0 Implement storage integration
  - [ ] 5.1 Implement generation store for generation-based octree copies
  - [ ] 5.2 Implement memory mapping for generation-based octree nodes
  - [ ] 5.3 Implement garbage collection for obsolete generations
  - [ ] 5.4 Implement WAL integration for generation durability
  - [ ] 5.5 Implement compaction for generation consolidation

- [ ] 6.0 Implement verification hooks
  - [ ] 6.1 Implement Loom tests for swap vs. read pinning
  - [ ] 6.2 Implement Lean proofs for monotone generation visibility
  - [ ] 6.3 Implement Kani proofs for epoch arithmetic
  - [ ] 6.4 Implement Dafny specs for quiescent state protocol
  - [ ] 6.5 Integrate verification with existing CI pipeline

- [ ] 7.0 Testing and validation
  - [ ] 7.1 Implement unit tests for generation management
  - [ ] 7.2 Implement unit tests for off-path subtree building
  - [ ] 7.3 Implement unit tests for atomic pointer swap
  - [ ] 7.4 Implement unit tests for reader pinning
  - [ ] 7.5 Implement unit tests for quiescent state protocol
  - [ ] 7.6 Implement integration tests with spatial algorithms
  - [ ] 7.7 Implement verification tests with Loom, Lean, Kani, and Dafny
  - [ ] 7.8 Implement performance benchmarks for read-heavy workloads
  - [ ] 7.9 Implement stress tests with concurrent readers/writers

- [ ] 8.0 Documentation
  - [ ] 8.1 Document RCU-SI architecture and design
  - [ ] 8.2 Document generation management with gen_id
  - [ ] 8.3 Document off-path subtree building with copy-on-write
  - [ ] 8.4 Document atomic pointer swap with global epoch barrier
  - [ ] 8.5 Document reader pinning with generation consistency
  - [ ] 8.6 Document quiescent state protocol for garbage collection
  - [ ] 8.7 Document mode coexistence with A+D-MVCC
  - [ ] 8.8 Document verification hooks and proofs
  - [ ] 8.9 Document performance characteristics and benchmarks