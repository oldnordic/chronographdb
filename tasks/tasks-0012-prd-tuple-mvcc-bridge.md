## Relevant Files

- `src/concurrency/tuple_mvcc.rs` - Tuple-MVCC implementation with row-level versioning
- `src/concurrency/visibility.rs` - Visibility checking with begin_ts/end_ts
- `src/storage/tuple_store.rs` - Tuple storage with columnar format
- `src/storage/index_bridge.rs` - Bridge between spatial index and tuple versions
- `src/concurrency/stable_id.rs` - Stable ID generation and management
- `src/storage/manager.rs` - Storage manager integration with Tuple-MVCC
- `src/concurrency/transaction.rs` - Transaction management with Tuple-MVCC
- `Cargo.toml` - Add verification dependencies (kani, loom, shuttle, dafny, lean)
- `.github/workflows/tuple-mvcc.yml` - CI pipeline for Tuple-MVCC testing

### Notes

- Row {id, begin_ts, end_ts, payload} lives in columnar store with MVCC
- Octree/R-tree holds (spatial_key → stable_id); during query, visibility = begin_ts ≤ snap_ts < end_ts
- Index updates happen as side-effect: insert new row version, then update index pointer
- Provides stable, proven baseline with Postgres-like behavior
- Perfect fallback path when other MVCC modes don't fit
- Verification hooks: Kani (bounds/overflow), Loom/Shuttle (index update interleavings), Dafny (tuple visibility), Lean (snapshot semantics equality)

## Tasks

- [ ] 1.0 Design and architecture
  - [ ] 1.1 Design row-level MVCC with begin_ts/end_ts for visibility control
  - [ ] 1.2 Design stable ID generation and management for persistent referencing
  - [ ] 1.3 Design non-versioned spatial index bridge to latest visible tuples
  - [ ] 1.4 Design index update as side-effect with transaction atomicity
  - [ ] 1.5 Design columnar tuple storage with efficient versioning

- [ ] 2.0 Implement Tuple-MVCC core
  - [ ] 2.1 Implement row format with {id, begin_ts, end_ts, payload}
  - [ ] 2.2 Implement stable ID generation with persistence across versions
  - [ ] 2.3 Implement visibility checking with `begin_ts ≤ snap_ts < end_ts`
  - [ ] 2.4 Implement tuple versioning with columnar storage
  - [ ] 2.5 Implement tombstone handling for deleted rows

- [ ] 3.0 Implement spatial index bridge
  - [ ] 3.1 Implement octree/R-tree to stable ID mapping
  - [ ] 3.2 Implement index update as side-effect of tuple versioning
  - [ ] 3.3 Implement atomic transaction for row version + index update
  - [ ] 3.4 Implement spatial query resolution to latest visible tuples
  - [ ] 3.5 Implement consistency checking between index and tuples

- [ ] 4.0 Implement storage integration
  - [ ] 4.1 Implement tuple store with columnar format
  - [ ] 4.2 Implement memory mapping for versioned tuples
  - [ ] 4.3 Implement garbage collection for obsolete tuple versions
  - [ ] 4.4 Implement WAL integration for tuple durability
  - [ ] 4.5 Implement compaction for tuple consolidation

- [ ] 5.0 Implement transaction management
  - [ ] 5.1 Implement transaction with Tuple-MVCC semantics
  - [ ] 5.2 Implement snapshot isolation with begin_ts/end_ts
  - [ ] 5.3 Implement read/write operations with tuple versioning
  - [ ] 5.4 Implement commit/abort with index update side-effects
  - [ ] 5.5 Implement conflict detection with timestamp ordering

- [ ] 6.0 Implement verification hooks
  - [ ] 6.1 Implement Kani proofs for bounds/overflow safety
  - [ ] 6.2 Implement Loom/Shuttle tests for index update interleavings
  - [ ] 6.3 Implement Dafny specs for tuple visibility semantics
  - [ ] 6.4 Implement Lean proofs for snapshot semantics equality
  - [ ] 6.5 Integrate verification with existing CI pipeline

- [ ] 7.0 Testing and validation
  - [ ] 7.1 Implement unit tests for tuple MVCC operations
  - [ ] 7.2 Implement unit tests for stable ID generation
  - [ ] 7.3 Implement unit tests for visibility checking
  - [ ] 7.4 Implement integration tests with spatial index
  - [ ] 7.5 Implement verification tests with Kani, Loom/Shuttle, Dafny, Lean
  - [ ] 7.6 Implement performance benchmarks for tuple operations
  - [ ] 7.7 Implement stress tests with concurrent readers/writers

- [ ] 8.0 Documentation
  - [ ] 8.1 Document Tuple-MVCC architecture and design
  - [ ] 8.2 Document stable ID generation and management
  - [ ] 8.3 Document spatial index bridge implementation
  - [ ] 8.4 Document verification hooks and proofs
  - [ ] 8.5 Document transaction semantics with Tuple-MVCC
  - [ ] 8.6 Document performance characteristics and benchmarks