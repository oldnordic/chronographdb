# GeoGraphDB — Property Store PRD (v1)

## 1. Introduction/Overview

The GeoGraphDB system currently lacks a dedicated property store as specified in the architecture document. The current implementation only supports basic geometric coordinates and graph connections. This PRD outlines the implementation of a columnar property store (`props.col`) that allows nodes and edges to carry flexible, arbitrary properties while maintaining the memory-mapped and high-performance characteristics of the storage engine. Based on research findings, this implementation will incorporate zero-copy access patterns, allocation optimization, and formal verification.

## 2. Goals

✅ Implement a columnar property store for flexible node and edge properties  
✅ Support dynamic schema with arbitrary property names and types  
✅ Maintain memory-mapped file performance characteristics  
✅ Provide efficient serialization/deserialization of complex property values  
✅ Integrate with existing NodeRec and EdgeRec structures  
✅ Enable zero-copy access patterns for property data  
✅ Support multiple data types (strings, numbers, arrays, embedded objects)  
✅ Optimize allocation patterns for property access  
✅ Implement formal verification for property store safety

## 3. User Stories

| Story |
|-------|
| As a GeoGraphDB node, I need to store application-specific properties (like name, category, metadata) so applications can query based on semantic attributes. |
| As a GeoGraphDB edge, I need to carry semantic weights and properties so graph algorithms can consider them in calculations. |
| As a GeoGraphDB query, I need to filter nodes based on property values so I can perform semantic queries combined with spatial ones. |
| As a GeoGraphDB system, I need efficient property serialization so I/O performance remains high. |
| As a GeoGraphDB application, I need to add new properties without schema migration so development is flexible. |
| As a GeoGraphDB system, I need zero-copy access to properties for optimal performance. |
| As a GeoGraphDB developer, I need formal verification of property store operations for safety. |
| As a GeoGraphDB system, I need minimal allocation overhead during property access. |

## 4. Functional Requirements

1. The system must support variable-length property storage for nodes and edges with flexible schema.
2. The system must implement a columnar format in `props.col` file for efficient access patterns.
3. The system must support multiple data types (integers, floats, strings, booleans, arrays, nested objects).
4. The system must provide APIs to get/set properties for nodes and edges by ID.
5. The system must maintain property references in NodeRec and EdgeRec structures (offset and length).
6. The system must support zero-copy access to property data when possible.
7. The system must implement property indexing to accelerate query performance.
8. The system must provide schema introspection APIs to discover available properties.
9. The system must minimize heap allocations during property access operations.
10. The system must provide SmallVec for small property collections to avoid allocations.
11. The system must implement bounds-check optimization for property access.
12. The system must include Kani verification for memory safety in property operations.
13. The system must use cow (Copy-On-Write) patterns for property modification to minimize copying.

## 5. Non-Goals (Out of Scope)

❌ Full SQL-like query engine over properties  
❌ Secondary indexes beyond basic property access  
❌ Distributed property store across multiple machines  
❌ Complex transaction management across properties  
❌ Advanced data validation beyond type checking

## 6. Design Considerations

The property store will use a hybrid approach combining the benefits of columnar storage with flexible schema:

**Property Storage Format**:
- Fixed-size property index in header with metadata (type, offset, length)
- Variable-length property values stored sequentially
- Support for nullable values and missing properties
- Dictionary encoding for repeated string values
- Zero-copy slice access from memory-mapped files

**Node/Edge Integration**:
- Extend NodeRec to include property_ptr and property_count
- Extend EdgeRec to include property_ptr and property_count
- Variable-length property blocks referenced by offset
- Use Cow (Copy-On-Write) for efficient property modification

**Type System**:
- Support for primitive types (int, float, double, bool, string)
- Support for arrays of primitives
- Support for nested objects using the same format
- Type information stored efficiently with values

**Allocation Optimization**:
- Use SmallVec for small property collections to avoid heap allocations
- Pre-allocate property buffers for common operations
- Implement object pools for frequently accessed property structures
- Use zero-copy access from memory-mapped files

**Formal Verification**:
- Include Kani harnesses for property store safety verification
- Verify bounds checks and memory safety in property operations
- Prove correctness of property serialization/deserialization
- Verify atomicity of property updates with graph structure changes

## 7. Technical Considerations

- Memory layout optimizations for cache performance
- Serialization format (consider FlatBuffers, Cap'n Proto, or custom format)
- Integration with existing WAL and durability mechanisms
- Zero-copy access patterns for frequently-accessed properties
- Migration path from current simple structure
- Type safety and validation mechanisms
- Memory mapping considerations for variable-length data
- Allocation optimization with SmallVec and pre-allocated pools
- Bounds-check elimination for performance-critical property access
- Formal verification with Kani for memory safety
- Copy-on-write patterns for efficient property modification

## 8. Success Metrics

- ✅ Property read/write operations take < 100µs average
- ✅ Support for 1M+ nodes with properties in < 2GB RAM
- ✅ Zero-copy property access available for primitive types
- ✅ Storage overhead for property system < 20% of total size
- ✅ All existing graph algorithms continue to work with property-enhanced nodes
- ✅ Support for at least 100 different property types per node
- ✅ Property queries integrate seamlessly with spatial queries
- ✅ 90% reduction in heap allocations during property access operations
- ✅ Kani verification passes for all property store operations
- ✅ Zero-copy access for 95%+ of property read operations
- ✅ Bounds-check elimination for performance-critical paths

## 9. Open Questions

- What serialization format provides best balance of performance and flexibility?
- How to handle schema evolution as property types change?
- What is the optimal balance between columnar and row-based access patterns?
- How to handle very large properties (e.g. binary data, long strings)?
- What indexing strategy provides best query performance for property-based filters?
- How to ensure atomicity of property updates with graph structure changes?
- How to optimize allocation patterns for property access?
- How to integrate formal verification with property store operations?