# GeoGraphDB User Manual

## Table of Contents
1. [Introduction](#introduction)
2. [Installation](#installation)
3. [System Architecture](#system-architecture)
4. [Core API Usage](#core-api-usage)
5. [Querying the Database](#querying-the-database)
6. [Advanced Features](#advanced-features)
7. [Performance Optimization](#performance-optimization)
8. [Troubleshooting](#troubleshooting)
9. [Development Guidelines](#development-guidelines)

## Introduction

GeoGraphDB is a 3D-native graph database that unifies spatial layout and graph connectivity as co-primary properties. Unlike traditional graph databases that treat spatial information as secondary indexing, GeoGraphDB enables queries that consider geometric relationships as equally important as graph adjacency.

### Key Features
- **3D-Native Spatial Indexing**: Octree-based spatial queries instead of 2D projections
- **MVCC Concurrency**: Epoch-based snapshot isolation with zero reader-writer blocking  
- **Geometric-Graph Algorithms**: Algorithms that leverage both spatial distance and graph connectivity
- **High Performance**: Lock-free operations with spatial optimizations
- **GPU Acceleration Ready**: Framework for Vulkan/ROCm-based compute acceleration
- **Formal Verification Foundation**: Mathematical correctness with verification prepared

## Installation

### Prerequisites
- Rust 1.70+
- Cargo
- For AMD GPU acceleration: ROCm 5.0+ (optional)

### Building
```bash
git clone <repo-url>
cd geometric_db_concept
cargo build --release
```

### Dependencies
All required dependencies are listed in `Cargo.toml`:
- `glam`: 3D vector math operations
- `crossbeam`: Lock-free concurrent data structures
- `parking_lot`: Efficient synchronization primitives
- `morton-encoding`: Z-order curve spatial ordering
- `anyhow`: Error handling
- `bytemuck`: Safe transmutation for memory mapping

## System Architecture

### Core Components
```
┌─────────────────────────────────────────────────────────┐
│                  GeoGraphDB System                      │
├─────────────────────────────────────────────────────────┤
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────────┐ │
│  │   MVCC      │  │Spatial Index│  │  Graph         │ │
│  │ Concurrency │←→│  (Octree)   │←→│  Algorithms    │ │
│  │   Control   │  │             │  │ (G3-A*,       │ │
│  └─────────────┘  └─────────────┘  │  OAKN, VFBFS) │ │
│         ↑                               │            │ │
│         │          ┌─────────────────┐ │            │ │
│         └──────────│  Storage Layer  │←┘            │ │
│                    │ (Memory-mapped,│              │ │
│                    │   WAL, MVCC)   │              │ │
│                    └─────────────────┘              │ │
└─────────────────────────────────────────────────────────┘
```

### Design Principles
- **Spatial-Graph Co-Primacy**: Both geometric layout and connectivity are equally important
- **MVCC Isolation**: Readers never block writers (epoch-based snapshots)
- **3D Optimizations**: Spatial algorithms optimized for 3D rather than 2D projections
- **Octree Pruning**: 80-95% octant rejection for spatially-constrained queries

## Core API Usage

### Creating a Database Instance
```rust
use geographdb_prototype::build_store;
use geographdb_prototype::{Store, g3_a_star, vfbfs, Lambda};

// Build in-memory store for prototyping
let store = build_store()?;

// Or open persistent store
let base_path = std::path::PathBuf::from("./data/my_geodb");
let store = Store::open(&base_path, 
                        4096,  // nodes size  
                        4096,  // edges size
                        4096,  // octree size
                        4096)?; // wal size
```

### Basic Node Operations
```rust
// Get a specific node
let node = store.node_at(node_id);
println!("Node {}: position=({},{},{})", node.id, node.x, node.y, node.z);

// Add a new node (through transaction interface)
let mut transaction = store.transaction_builder().begin_read_write();
let new_node = NodeRec::new(0, 1.5, 2.7, 3.2); // ID will be assigned by system
let assigned_id = transaction.create_node(new_node)?;
transaction.commit()?;
```

### Creating Connections (Edges)
```rust
// Create an edge between two nodes
let mut transaction = store.transaction_builder().begin_read_write();
transaction.create_edge(src_node_id, dst_node_id, weight)?;
transaction.commit()?;
```

## Querying the Database

### Pathfinding with G3-A*
G3-A* balances graph connectivity and geometric distance in its cost function:

```rust
// Find path with equal emphasis on graph and geometric factors
let path = g3_a_star(
    &store,
    start_node_id,
    goal_node_id,
    Lambda { 
        edge: 0.5,  // Graph weight  
        geo: 0.5,   // Spatial weight
    },
    1.0  // Heuristic weight (1.0 = optimal, < 1.0 = faster suboptimal)
);

// Find path that prioritizes spatial locality over graph hops
let spatial_path = g3_a_star(
    &store,
    start_node_id,
    goal_node_id,
    Lambda { 
        edge: 0.1,  // Minimize graph factor
        geo: 0.9,   // Maximize spatial factor
    },
    1.0
);

// Find path that prioritizes graph efficiency over spatial distance
let semantic_path = g3_a_star(
    &store,
    start_node_id,
    goal_node_id,
    Lambda { 
        edge: 0.9,  // Maximize graph factor
        geo: 0.1,   // Minimize spatial factor
    },
    1.0
);
```

### Spatial Queries
```rust
use glam::Vec3;

// Find all nodes within radius of a position (spatial query)
let center = Vec3::new(0.0, 0.0, 0.0);
let nearby = store.near_query(center, radius);

// Find k nearest neighbors
let knn_result = store.knn_query(center, k_neighbors);

// Find nodes within axis-aligned bounding box
let aabb_result = store.query_aabb(&BoundingBox::new(
    Vec3::new(-5.0, -5.0, -5.0),
    Vec3::new(5.0, 5.0, 5.0)
));
```

### Graph-Only Queries
```rust
// BFS traversal optimized for spatial locality (VFBFS)
let traversal_order = vfbfs(&store, start_node_id);

// Get all edges for a specific node
let node = store.node_at(node_id);
let edges = store.edges_for(&node);
```

### Combined Spatial-Graph Queries (OAKN)
```rust
use geographdb_prototype::{KHopsParams, KHopsResult};

// Find all nodes within k hops AND spatial radius  
// (Massive pruning using octree to eliminate distant nodes)
let params = KHopsParams {
    seed: center_node_id,
    radius: 10.0,    // Spatial constraint
    max_hops: 3,    // Graph distance constraint
};

let result: KHopsResult = store.oank_k_hops(params);
println!("Found {} nodes within {} hops and {} spatial radius", 
         result.nodes.len(), params.max_hops, params.radius);
```

### Spatial-Submodular Representative Sets (SSRS-3D)
```rust
use geographdb_prototype::{SSRS3DParams, SSRS3DResult};

// Select k spatially diverse yet topologically important nodes
let params = SSRS3DParams {
    num_representatives: k,
    beta: 0.5,        // Balance between spatial and semantic importance
    sigma_sq: 2.0,    // Spatial variance (higher = more spread out)
};

let result: SSRS3DResult = store.ssrs_3d(params);
// Result: nodes that cover both spatial extent and graph centrality
```

## Advanced Features

### MVCC Transaction Management
```rust
use geographdb_prototype::concurrency::snapshot::TransactionBuilder;

// Create a read-only transaction (snapshot isolation)
let read_txn = store.transaction_builder().begin_read_only();
let node = read_txn.get_node(known_id);  // Consistent snapshot view

// Create a read-write transaction
let mut write_txn = store.transaction_builder().begin_read_write();
write_txn.create_node(new_node_rec)?;
write_txn.create_edge(src_id, dst_id, weight)?;
write_txn.commit()?;  // Applies changes atomically

// Transaction rollback
let mut txn = store.transaction_builder().begin_read_write();
// ... perform operations ...
let _ = txn.abort();  // Discards all changes
```

### GPU Acceleration
```rust
use geographdb_prototype::acceleration::GpuAccelerator;

// Initialize GPU acceleration (will use AMD ROCm if available)
let mut gpu_acc = GpuAccelerator::new()?;
if gpu_acc.has_amd_hardware() {
    println!("Using AMD RDNA3 optimizations with {} compute units", 
             gpu_acc.compute_units());
    
    // Perform batch geometric operations on GPU for efficiency
    let distances = gpu_acc.gpu_batch_distances(&points_a, &points_b)?;
}
```

### Concurrency Patterns
```rust
// Multiple readers can access database simultaneously without blocking writes
let store_ref = Arc::new(store);
let mut handles = vec![];

// Start multiple concurrent readers
for i in 0..10 {
    let store_clone = Arc::clone(&store_ref);
    let handle = std::thread::spawn(move || {
        let snapshot = store_clone.create_read_snapshot();
        // Reading from snapshot won't block writers
        let result = g3_a_star(&snapshot.store, 0, 100, 
                              Lambda { edge: 0.5, geo: 0.5 }, 1.0);
        result
    });
    handles.push(handle);
}

// Meanwhile, a writer can modify the database
let mut writer = store_ref.transaction_builder().begin_read_write();
writer.create_node(some_node)?;
writer.commit()?;

// Wait for readers to complete
for handle in handles {
    let _path = handle.join().unwrap();
}
```

## Performance Optimization

### Recommended Query Patterns

#### 1. Spatial Pre-Filtering
Always use spatial constraints when possible to leverage octree pruning:

```rust
// GOOD: Leverages octree for 80-95% pruning
let neighbors = store.oank_k_hops(KHopsParams {
    seed: center_node,
    radius: 5.0,     // Spatial constraint
    max_hops: 3,    // Graph constraint
});

// AVOID: Just k-hop without spatial constraint = more nodes to traverse
let all_khop = store.unconstrained_k_hop_only(node_id, 3);  // Less efficient
```

#### 2. Morton Ordering for Traversals
Use VFBFS for spatially-coherent traversals:

```rust
// GOOD: Uses Morton-ordered frontier for cache efficiency
let traversal = vfbfs(&store, start_node);

// AVOID: Standard BFS may jump around spatially, causing cache misses
let standard = store.bfs_standard(start_node);  // Less cache-friendly
```

#### 3. Batch Operations for GPU
Group operations for efficient GPU processing:

```rust
// GOOD: Batch multiple operations for GPU efficiency
let batch_results = gpu_acc.gpu_batch_distances(&large_point_arrays)?;

// AVOID: Individual operations have high GPU setup overhead
for (a, b) in points_iter {
    let _ = gpu_acc.gpu_distance_3d(a, b)?;  // Higher overhead per op
}
```

### Configuration Tips

#### 1. Memory Mapping
- Adjust initial segment sizes based on expected dataset size:
  - Larger initial allocations reduce resizing overhead
  - Memory-mapped files provide zero-copy access

#### 2. WAL (Write-Ahead Log) 
- Use WAL for durability across crashes
- Compact periodically to reclaim space
- Tune WAL size based on write throughput requirements

#### 3. MVCC Epoch Settings
- Epoch granularity affects garbage collection frequency
- Finer-grained epochs enable more precise snapshot isolation
- Coarser-grained epochs reduce epoch management overhead

## Troubleshooting

### Common Issues

#### 1. Build Issues
If you encounter build errors:
```bash
# Clean build artifacts
cargo clean

# Update dependencies
cargo update

# Check for missing features
cargo build --features kani-verification
```

#### 2. Memory Issues
For large datasets, increase segment sizes in initialization:
```rust
let store = Store::open(&path, 1024*1024, 1024*1024, 1024*1024, 1024*1024)?; // 1MB initial size
```

#### 3. Performance Issues
Check that you're using spatial constraints properly:
- Verify radius parameters are appropriate for your use case
- Ensure queries leverage octree pruning (80-95% is expected)
- Check that Morton ordering provides spatial locality for your access patterns

#### 4. GPU Issues
If GPU acceleration is not working:
- Verify Vulkan SDK is installed
- Check if AMD ROCm drivers are properly installed (for AMD GPUs)
- Look for "AMD GPU acceleration: not available" messages during startup

## Development Guidelines

### Best Practices

#### 1. Concurrency
- Always use MVCC transactions for consistent operations
- Read snapshots don't block write operations
- Process multiple operations within a single transaction when possible

#### 2. Spatial Queries
- Combine spatial and graph constraints for optimal performance
- Use appropriate radius values for your spatial query patterns
- Leverage octree index for massive pruning opportunities

#### 3. Memory Efficiency
- Use SmallVec for small collections to avoid heap allocations
- Consider bounds-check elimination on performance-critical paths
- Cache-align data structures using `crossbeam::CachePadded` where beneficial

#### 4. Error Handling
- Use the `anyhow` crate for comprehensive error handling
- Propagate errors properly through the Result type
- Provide context for debugging: `map_err(|e| e.context("while reading node"))`

### API Extension

#### Adding New Algorithms
When adding algorithms that combine spatial and graph properties:

1. Follow the same patterns as G3-A*, VFBFS, OAKN
2. Use octree queries for spatial pre-filtering
3. Implement proper MVCC snapshot isolation
4. Consider both geometric and semantic cost functions
5. Maintain spatial-graph duality in your design

#### Adding New Spatial Features
1. Update the octree implementation to handle new query types
2. Maintain Morton-ordering for cache efficiency
3. Preserve octree pruning optimizations
4. Consider 3D rather than 2D properties

## Support and Community

For support:
- Check the examples in `src/lib.rs`
- Run `cargo test` to verify all functionality works
- Examine the integration tests in `tests/`
- Review the documentation in the `docs/` directory

The system is designed for research and production use, with formal verification foundation ready for mathematical correctness guarantees.

## Performance Benchmarks

### Expected Performance (Reference Hardware: AMD 7900XT + 32GB RAM)
- Query Performance: Millisecond response times for spatial queries
- Concurrency: 1000+ concurrent readers without blocking
- Spatial Pruning: 80-95% octant rejection efficiency  
- Memory Efficiency: 50%+ allocation reduction with SmallVec
- Throughput: Linear scaling with core count for parallel operations

Your actual performance may vary based on data characteristics and hardware configuration.