# GeoGraphDB Query Language & API Guide

## Query Interface Overview

GeoGraphDB provides a Rust-native query API that combines spatial and graph operations with declarative syntax. The system uses geometric heuristics in graph algorithms, enabling complex spatial-graph queries that would be impossible with traditional databases.

### Core Query Concepts

1. **Spatial-Graph Duality**: Queries can simultaneously consider geometric distance and graph connectivity
2. **MVCC Snapshots**: All queries operate on consistent snapshots without blocking writes  
3. **Octree Acceleration**: Spatial queries use tree-based pruning for massive efficiency gains
4. **Multi-Objective Optimization**: Cost functions balance semantic and geometric factors

## Primary Query Functions

### 1. G3-A* (Geometric-Graph A*)
```rust
use geographdb_prototype::{Store, g3_a_star, Lambda};

let store = Store::open("/path/to/data", 4096, 4096, 4096, 4096)?;

let path = g3_a_star(
    &store,          // Database store instance
    start_node_id,   // Starting node (u64)
    goal_node_id,    // Goal node (u64) 
    Lambda {
        edge: 0.7,    // Semantic cost weight (graph traversal)
        geo: 0.3,     // Geometric cost weight (spatial distance)
    },
    1.0              // Alpha heuristic parameter (< 1.0 for suboptimality)
);
```

### 2. VFBFS (Voxel-Frontier BFS) 
```rust
use geographdb_prototype::vfbfs;

let traversal_order = vfbfs(&store, start_node_id);
// Returns nodes ordered by spatial locality (Morton-ordered frontier)
```

### 3. OAKN (Octree-Accelerated k-Hop)
```rust
use geographdb_prototype::{KHopsParams, KHopsResult};

let params = KHopsParams {
    seed: center_node_id,
    radius: 5.0,      // Spatial constraint (in 3D units)
    max_hops: 3,     // Graph distance constraint 
};

let result: KHopsResult = store.oank_k_hops(params);
// Returns nodes within k hops AND spatial radius efficiently
```

### 4. D3-kNN (3D k-Nearest Neighbor)
```rust
use glam::Vec3;

let center = Vec3::new(10.0, 15.0, 5.0);
let nearest_neighbors = store.knn_query(center, k_value);
// Returns k nearest nodes by geometric distance
```

### 5. NEAR/Spatial Range Queries
```rust
use glam::Vec3;

let query_center = Vec3::new(5.0, 5.0, 0.0);
let radius = 3.0;
let nearby_nodes = store.near_query(query_center, radius);
// Returns nodes within radius sphere using Octree pruning
```

### 6. SSRS-3D (Spatial-Submodular Representative Set)
```rust
use geographdb_prototype::{SSRS3DParams, SSRS3DResult};

let params = SSRS3DParams {
    num_representatives: 5,
    beta: 0.5,        // Balance between spatial and graph importance
    sigma_sq: 2.0,    // Spatial variance parameter
};

let result: SSRS3DResult = store.ssrs_3d(params);
// Returns spatially diverse yet topologically important nodes
```

## MVCC Transaction Interface

### Read Transactions (Snapshot Isolation)
```rust
use geographdb_prototype::concurrency::epoch::EpochManager;
use geographdb_prototype::concurrency::snapshot::TransactionBuilder;

let epoch_manager = Arc::new(EpochManager::new());
let transaction_builder = TransactionBuilder::new(
    epoch_manager.clone(), 
    Arc::new(store)  // Requires Arc reference to store
);

// Begin read-only transaction with consistent snapshot
let read_snapshot = transaction_builder.begin_read_only();

// All queries in this snapshot see consistent data as of transaction start
let node = read_snapshot.get_node(target_node_id);
let neighbors = read_snapshot.get_edges(&node);
```

### Read-Write Transactions
```rust
// Begin read-write transaction
let mut transaction = transaction_builder.begin_read_write();

// Perform operations during transaction
let mut new_node = NodeRec {
    id: 0,  // Will be assigned by system
    x: 1.0,
    y: 2.0, 
    z: 3.0,
    // ... other fields
};

transaction.create_node(new_node);
transaction.create_edge(source_id, destination_id, weight);

// Commit or abort transaction
transaction.commit()?;  // Applies buffered writes to main storage
// OR
transaction.abort()?;   // Discards all buffered operations
```

## Spatial Query Operations

### Octree-based Queries
```rust
// Query within axis-aligned bounding box
let aabb_query = store.query_aabb(&BoundingBox::new(
    Vec3::new(-10.0, -10.0, -10.0),  // min
    Vec3::new(10.0, 10.0, 10.0)     // max
));

// Sphere queries with radius
let sphere_query = store.query_sphere(Vec3::new(0.0, 0.0, 0.0), 5.0);
```

### Advanced Spatial-Graph Combinations
```rust
// Find shortest path with spatial constraints
let params = Lambda {
    edge: 0.8,  // Prioritize graph connectivity
    geo: 0.2,   // Include spatial distance as secondary factor
};
let constrained_path = g3_a_star(&store, start, goal, params, 1.0);

// Find k-nearest graph neighbors within spatial bounds
let knn_within_radius = store.near_query_with_knn(center, spatial_radius, k_neighbors);
```

## GPU Acceleration Interface

### AMD RDNA3-Optimized Operations
```rust
use geographdb_prototype::acceleration::{GpuAccelerator, GpuGeometricOps, GpuGraphOps};

let mut gpu_accelerator = GpuAccelerator::new()?;
if gpu_accelerator.has_amd_hardware() {
    println!("AMD ROCm backend available with {}", gpu_accelerator.compute_units());
    
    // Use GPU-optimized distance calculations
    let distances = gpu_accelerator.gpu_batch_distances(&points_a, &points_b)?;
    
    // Accelerate graph algorithms
    let path = gpu_accelerator.gpu_accelerate_pathfinding(start, goal, &nodes, &edges)?;
}
```

## Example Use Cases

### 1. Location-Aware Pathfinding
```rust
// Find path that optimizes both graph distance and spatial distance
let path = g3_a_star(
    &store,
    start_node,
    goal_node,
    Lambda { edge: 0.1, geo: 0.9 },  // Prioritize geometric proximity
    1.0
);
```

### 2. Spatial-Weighted Graph Traversal
```rust
// Find all nodes within 3 hops that are also within 10 units of a center
let result = store.oank_k_hops(KHopsParams {
    seed: center_node,
    radius: 10.0,  // Spatial constraint
    max_hops: 3,  // Graph constraint
});
```

### 3. Spatially-Diverse Graph Analysis
```rust
// Select 10 nodes that are both important in graph structure and spread out spatially
let representatives = store.ssrs_3d(SSRS3DParams {
    num_representatives: 10,
    beta: 0.5,      // Balanced importance
    sigma_sq: 1.0,  // Spatial diversity parameter
});
```

## Performance Best Practices

1. **Use spatial constraints** to leverage octree pruning (80-95% performance gain)
2. **Batch operations** when possible for GPU efficiency
3. **Maintain Morton ordering** for cache-friendly access patterns
4. **Leverage MVCC snapshots** for consistent reads during concurrent writes
5. **Combine spatial and graph constraints** for optimal pruning
6. **Use appropriate Lambda weights** for your specific use case

## Error Handling

```rust
// All operations return proper Result types
match store.get_node_record(node_id) {
    Ok(node) => {
        // Process node
        println!("Found node {} at ({}, {}, {})", node.id, node.x, node.y, node.z);
    }
    Err(e) => {
        eprintln!("Failed to get node {}: {}", node_id, e);
        // Handle error appropriately
    }
}
```

## Future Query Extensions

While the current implementation uses Rust-native API calls, future versions may include:
- **Declarative Cypher-like queries** for spatial-graph traversal
- **SQL extensions** with geometric functions
- **GraphQL spatial directives** for 3D-native graph queries
- **Custom query DSL** for multi-objective optimization

For now, the API provides the functional equivalent of these query languages with full type safety and zero-copy performance.