## Files Modified

- `src/mvcc/coordinator.rs` - MVCC Coordinator implementing unified timestamp service and cross-mode snapshot management
- `src/mvcc/placement.rs` - Mode placement policy implementation with data temperature tracking
- `src/mvcc/gc.rs` - Global garbage collection across all MVCC modes
- `src/concurrency/mod.rs` - Add coordinator module to main concurrency interface
- `src/lib.rs` - Update Store to use coordinator for unified MVCC access
- `Cargo.toml` - Add coordinator dependencies if needed
- `docs/XX-MVCC-Coordinator-Integration.md` - Documentation on unified MVCC mode access

### Notes

- Coordinator will centralize all timestamp coordination across the five MVCC modes
- Placement policies will route queries to optimal MVCC modes: Hot → A+D, Cold → RCU, Historical → LSTS, Distributed → sCRDT
- Global garbage collection will ensure safe cleanup across mode boundaries
- Cross-mode transactions will maintain snapshot isolation across multiple MVCC modes
- Backward compatibility with individual MVCC modes must be preserved
- Performance impact must be minimal (under 5% overhead)
- Thread safety across mode boundaries must be guaranteed
- Integration with existing algorithms (G3-A*, VFBFS, OAKN) with coordinator access

## Tasks

- [ ] 1.0 Design unified coordinator architecture
  - [ ] 1.1 Design unified epoch management for all MVCC modes
  - [ ] 1.2 Design cross-mode snapshot coordination
  - [ ] 1.3 Design placement policy engine for mode selection
  - [ ] 1.4 Design global garbage collection coordination
  - [ ] 1.5 Define unified transaction API for mode-agnostic applications

- [ ] 2.0 Implement centralized epoch management
  - [ ] 2.1 Implement unified timestamp generation with atomic operations
  - [ ] 2.2 Create centralized epoch registry for all modes
  - [ ] 2.3 Implement min-active-epoch calculation across all modes
  - [ ] 2.4 Add epoch lifecycle management for coordinated modes
  - [ ] 2.5 Verify atomic timestamping with concurrent multi-mode access patterns

- [ ] 3.0 Implement cross-mode snapshot system
  - [ ] 3.1 Create unified snapshot interface for all MVCC modes
  - [ ] 3.2 Implement global snapshot isolation with consistent visibility rules
  - [ ] 3.3 Add transaction builders that span multiple modes
  - [ ] 3.4 Implement snapshot consistency across mode boundaries
  - [ ] 3.5 Verify that cross-mode snapshots provide correct isolation

- [ ] 4.0 Implement placement policy engine
  - [ ] 4.1 Implement data temperature tracking for hot/cold classification
  - [ ] 4.2 Create query-based mode selection for optimal performance
  - [ ] 4.3 Implement automatic switching based on access patterns
  - [ ] 4.4 Add adaptive learning for historical access pattern optimization
  - [ ] 4.5 Optimize for 95%+ accuracy in mode selection based on query characteristics

- [ ] 5.0 Implement global garbage collection
  - [ ] 5.1 Create garbage collection coordination across all modes
  - [ ] 5.2 Implement safe version cleanup without blocking individual modes
  - [ ] 5.3 Add epoch-based cleanup scheduling with coordinated timing
  - [ ] 5.4 Verify that garbage collection respects global epoch constraints
  - [ ] 5.5 Optimize cleanup performance to minimize coordinator overhead

- [ ] 6.0 Integration with existing systems
  - [ ] 6.1 Update Store struct to use coordinator for MVCC operations
  - [ ] 6.2 Integrate coordinator with existing algorithms (G3-A*, VFBFS, OAKN)
  - [ ] 6.3 Maintain backward compatibility with mode-specific access
  - [ ] 6.4 Update StorageManager to work with coordinator
  - [ ] 6.5 Ensure all existing tests still pass with coordinator integration

- [ ] 7.0 Performance optimization and validation
  - [ ] 7.1 Benchmark coordinator overhead against individual mode access
  - [ ] 7.2 Optimize for < 5% performance overhead
  - [ ] 7.3 Verify concurrent performance with cross-mode transactions
  - [ ] 7.4 Measure mode selection effectiveness and accuracy
  - [ ] 7.5 Validate that no performance regression occurs in individual modes

- [ ] 8.0 Documentation and testing
  - [ ] 8.1 Create coordinator usage documentation
  - [ ] 8.2 Add integration tests for cross-mode operations
  - [ ] 8.3 Document placement policy decision trees
  - [ ] 8.4 Create performance benchmarking guide
  - [ ] 8.5 Update main README with coordinator features and performance characteristics