## Relevant Files

- `src/property/store.rs` - Columnar property store implementation
- `src/property/schema.rs` - Schema management for dynamic property types
- `src/property/serialization.rs` - Serialization/deserialization of complex properties
- `src/property/index.rs` - Property indexing for accelerated query performance
- `src/property/types.rs` - Type system for property values (int, float, string, arrays, objects)
- `src/property/access.rs` - Zero-copy access patterns for property data
- `src/property/allocation.rs` - Allocation optimization for property access
- `src/property/verification.rs` - Formal verification for property store safety
- `src/storage/node_store.rs` - Node store integration with property references
- `src/storage/edge_store.rs` - Edge store integration with property references
- `src/node/mod.rs` - NodeRec extension with property pointers
- `src/edge/mod.rs` - EdgeRec extension with property pointers
- `Cargo.toml` - Add Kani verification and smallvec dependencies
- `.github/workflows/property.yml` - CI pipeline for property store testing

### Notes

- Property store should support variable-length property storage with flexible schema
- Columnar format in `props.col` file for efficient access patterns
- Support for multiple data types (integers, floats, strings, booleans, arrays, nested objects)
- Zero-copy access to property data when possible
- Integration with existing NodeRec and EdgeRec structures
- Minimize heap allocations during property access operations (90% reduction target)
- Kani verification for memory safety in property operations
- Zero-copy access for 95%+ of property read operations
- Bounds-check elimination for performance-critical paths

## Tasks

- [ ] 1.0 Design and architecture
  - [ ] 1.1 Design columnar property store with fixed-size index and variable-length values
  - [ ] 1.2 Design dynamic schema system with arbitrary property names and types
  - [ ] 1.3 Design type system supporting primitives, arrays, and nested objects
  - [ ] 1.4 Design zero-copy access patterns from memory-mapped files
  - [ ] 1.5 Design allocation optimization with SmallVec and pre-allocated pools

- [ ] 2.0 Implement property storage format
  - [ ] 2.1 Implement fixed-size property index in header with metadata (type, offset, length)
  - [ ] 2.2 Implement variable-length property values stored sequentially
  - [ ] 2.3 Implement support for nullable values and missing properties
  - [ ] 2.4 Implement dictionary encoding for repeated string values
  - [ ] 2.5 Implement zero-copy slice access from memory-mapped files

- [ ] 3.0 Implement dynamic schema and type system
  - [ ] 3.1 Implement support for primitive types (int, float, double, bool, string)
  - [ ] 3.2 Implement support for arrays of primitives
  - [ ] 3.3 Implement support for nested objects using the same format
  - [ ] 3.4 Implement type information stored efficiently with values
  - [ ] 3.5 Implement schema introspection APIs to discover available properties

- [ ] 4.0 Implement NodeRec and EdgeRec integration
  - [ ] 4.1 Extend NodeRec to include property_ptr and property_count
  - [ ] 4.2 Extend EdgeRec to include property_ptr and property_count
  - [ ] 4.3 Implement variable-length property blocks referenced by offset
  - [ ] 4.4 Implement Cow (Copy-On-Write) patterns for efficient property modification
  - [ ] 4.5 Implement integration with existing storage serialization

- [ ] 5.0 Implement allocation optimization
  - [ ] 5.1 Implement SmallVec for small property collections to avoid heap allocations
  - [ ] 5.2 Implement pre-allocated property buffers for common operations
  - [ ] 5.3 Implement object pools for frequently accessed property structures
  - [ ] 5.4 Implement bounds-check optimization for performance-sensitive operations
  - [ ] 5.5 Implement zero-copy access patterns for frequently-accessed properties

- [ ] 6.0 Implement property indexing
  - [ ] 6.1 Implement basic property indexing to accelerate query performance
  - [ ] 6.2 Implement secondary indexes for common property-based filters
  - [ ] 6.3 Implement index maintenance during property updates
  - [ ] 6.4 Implement index selection for optimal query performance
  - [ ] 6.5 Implement index statistics for query optimization

- [ ] 7.0 Implement serialization and deserialization
  - [ ] 7.1 Implement efficient serialization of complex property values
  - [ ] 7.2 Implement deserialization with type safety and validation
  - [ ] 7.3 Implement serialization format (FlatBuffers, Cap'n Proto, or custom)
  - [ ] 7.4 Implement serialization compatibility with existing file structure
  - [ ] 7.5 Implement schema evolution support as property types change

- [ ] 8.0 Implement formal verification
  - [ ] 8.1 Implement Kani harnesses for property store safety verification
  - [ ] 8.2 Implement bounds checks and memory safety in property operations
  - [ ] 8.3 Implement correctness proofs for property serialization/deserialization
  - [ ] 8.4 Implement verification of atomicity for property updates with graph structure changes
  - [ ] 8.5 Implement verification integration with existing CI pipeline

- [ ] 9.0 Integration with existing system
  - [ ] 9.1 Integrate property store with existing storage manager
  - [ ] 9.2 Integrate property APIs with existing node and edge operations
  - [ ] 9.3 Integrate property queries with existing spatial queries
  - [ ] 9.4 Maintain backward compatibility with property-less nodes/edges
  - [ ] 9.5 Implement migration path from current simple structure

- [ ] 10.0 Performance optimization
  - [ ] 10.1 Optimize property read/write operations to take < 100µs average
  - [ ] 10.2 Optimize storage overhead for property system to < 20% of total size
  - [ ] 10.3 Optimize zero-copy property access for 95%+ of read operations
  - [ ] 10.4 Optimize heap allocations reduction by 90% during property access
  - [ ] 10.5 Optimize bounds-check elimination for performance-critical paths

- [ ] 11.0 Testing and validation
  - [ ] 11.1 Implement unit tests for property storage operations
  - [ ] 11.2 Implement unit tests for dynamic schema and type system
  - [ ] 11.3 Implement unit tests for property indexing and query performance
  - [ ] 11.4 Implement Kani verification for all property store operations
  - [ ] 11.5 Implement performance benchmarks showing optimization goals met