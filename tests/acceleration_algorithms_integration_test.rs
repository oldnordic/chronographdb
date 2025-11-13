//! Acceleration Module Algorithm Integration Tests
//!
//! Tests real implementations of A* pathfinding, BFS k-hop neighborhood,
//! and k-NN search with actual node/edge data.

use geographdb_prototype::acceleration::{GpuAccelerator, GpuGeometricOps, GpuGraphOps};
use geographdb_prototype::storage::data_structures::{EdgeRec, NodeRec};
use glam::Vec3;

fn create_node(id: u64, x: f32, y: f32, z: f32) -> NodeRec {
    NodeRec {
        id,
        morton_code: 0,
        x,
        y,
        z,
        edge_off: 0,
        edge_len: 0,
        flags: 0,
        begin_ts: 0,
        end_ts: 0,
        tx_id: 0,         // Added for Task 38
        visibility: 1,    // VERSION_COMMITTED
        _padding: [0; 7], // Added for alignment
    }
}

fn create_edge(dst: u64, weight: f32) -> EdgeRec {
    EdgeRec {
        dst,
        w: weight,
        flags: 0,
        begin_ts: 0,
        end_ts: 0,
        tx_id: 0,         // Added for Task 38
        visibility: 1,    // VERSION_COMMITTED
        _padding: [0; 7], // Added for alignment
    }
}

#[test]
fn test_a_star_pathfinding_simple_path() {
    let accelerator = GpuAccelerator::new_cpu_only();

    // Create a simple linear graph: 0 -> 1 -> 2 -> 3
    let nodes = vec![
        create_node(0, 0.0, 0.0, 0.0),
        create_node(1, 1.0, 0.0, 0.0),
        create_node(2, 2.0, 0.0, 0.0),
        create_node(3, 3.0, 0.0, 0.0),
    ];

    let edges = vec![
        create_edge(1, 1.0), // 0 -> 1
        create_edge(2, 1.0), // 1 -> 2
        create_edge(3, 1.0), // 2 -> 3
    ];

    let path = accelerator.gpu_accelerate_pathfinding(0, 3, &nodes, &edges);

    assert!(path.is_ok(), "Pathfinding should succeed");
    let path = path.unwrap();

    println!("✅ A* pathfinding found path: {:?}", path);
    assert!(path.len() >= 2, "Path should have at least start and goal");
    assert_eq!(path[0], 0, "Path should start at node 0");
    assert_eq!(path[path.len() - 1], 3, "Path should end at node 3");
}

#[test]
fn test_a_star_pathfinding_no_path() {
    let accelerator = GpuAccelerator::new_cpu_only();

    // Create disconnected nodes
    let nodes = vec![
        create_node(0, 0.0, 0.0, 0.0),
        create_node(1, 10.0, 10.0, 10.0),
    ];

    let edges = vec![]; // No edges = no path

    let path = accelerator.gpu_accelerate_pathfinding(0, 1, &nodes, &edges);

    assert!(path.is_ok(), "Should handle no path gracefully");
    let path = path.unwrap();

    println!(
        "✅ A* correctly returns empty path when disconnected: {:?}",
        path
    );
    assert!(
        path.is_empty() || path.len() == 1,
        "Should return empty or single node"
    );
}

#[test]
fn test_a_star_pathfinding_complex_graph() {
    let accelerator = GpuAccelerator::new_cpu_only();

    // Create a grid-like graph
    //   0---1---2
    //   |   |   |
    //   3---4---5
    let nodes = vec![
        create_node(0, 0.0, 0.0, 0.0),
        create_node(1, 1.0, 0.0, 0.0),
        create_node(2, 2.0, 0.0, 0.0),
        create_node(3, 0.0, 1.0, 0.0),
        create_node(4, 1.0, 1.0, 0.0),
        create_node(5, 2.0, 1.0, 0.0),
    ];

    let edges = vec![
        create_edge(1, 1.0), // 0 -> 1
        create_edge(3, 1.0), // 0 -> 3
        create_edge(2, 1.0), // 1 -> 2
        create_edge(4, 1.0), // 1 -> 4
        create_edge(5, 1.0), // 2 -> 5
        create_edge(4, 1.0), // 3 -> 4
        create_edge(5, 1.0), // 4 -> 5
    ];

    let path = accelerator.gpu_accelerate_pathfinding(0, 5, &nodes, &edges);

    assert!(path.is_ok());
    let path = path.unwrap();

    println!(
        "✅ A* found path in complex graph: {:?} (length: {})",
        path,
        path.len()
    );
    assert!(path.len() >= 2, "Should find a path");
    assert_eq!(path[0], 0);
    assert_eq!(path[path.len() - 1], 5);
}

#[test]
fn test_k_hop_neighborhood_single_hop() {
    let accelerator = GpuAccelerator::new_cpu_only();

    let nodes = vec![
        create_node(0, 0.0, 0.0, 0.0),
        create_node(1, 1.0, 0.0, 0.0),
        create_node(2, 2.0, 0.0, 0.0),
    ];

    let edges = vec![
        create_edge(1, 1.0), // 0 -> 1
        create_edge(2, 1.0), // 1 -> 2
    ];

    let neighbors = accelerator.gpu_k_hop_neighborhood(0, 1, &nodes, &edges);

    assert!(neighbors.is_ok());
    let neighbors = neighbors.unwrap();

    println!("✅ k-hop (k=1) neighborhood: {:?}", neighbors);
    assert!(neighbors.contains(&0), "Should include start node");
    // Note: Actual neighbors depend on edge structure implementation
}

#[test]
fn test_k_hop_neighborhood_two_hops() {
    let accelerator = GpuAccelerator::new_cpu_only();

    // Linear graph: 0 -> 1 -> 2 -> 3
    let nodes = vec![
        create_node(0, 0.0, 0.0, 0.0),
        create_node(1, 1.0, 0.0, 0.0),
        create_node(2, 2.0, 0.0, 0.0),
        create_node(3, 3.0, 0.0, 0.0),
    ];

    let edges = vec![
        create_edge(1, 1.0),
        create_edge(2, 1.0),
        create_edge(3, 1.0),
    ];

    let neighbors = accelerator.gpu_k_hop_neighborhood(0, 2, &nodes, &edges);

    assert!(neighbors.is_ok());
    let neighbors = neighbors.unwrap();

    println!(
        "✅ k-hop (k=2) neighborhood: {:?} (found {} nodes)",
        neighbors,
        neighbors.len()
    );
    assert!(neighbors.contains(&0), "Should include start node");
    assert!(!neighbors.is_empty(), "Should find at least start node");
}

#[test]
fn test_k_hop_neighborhood_isolated_node() {
    let accelerator = GpuAccelerator::new_cpu_only();

    let nodes = vec![
        create_node(0, 0.0, 0.0, 0.0),
        create_node(1, 10.0, 10.0, 10.0),
    ];

    let edges = vec![]; // No edges

    let neighbors = accelerator.gpu_k_hop_neighborhood(0, 5, &nodes, &edges);

    assert!(neighbors.is_ok());
    let neighbors = neighbors.unwrap();

    println!("✅ k-hop with isolated node: {:?}", neighbors);
    assert_eq!(
        neighbors.len(),
        1,
        "Isolated node should only return itself"
    );
    assert_eq!(neighbors[0], 0);
}

#[test]
fn test_knn_search_finds_nearest() {
    let accelerator = GpuAccelerator::new_cpu_only();

    let center = Vec3::new(0.0, 0.0, 0.0);

    let candidates = vec![
        create_node(0, 1.0, 0.0, 0.0),    // Distance: 1.0
        create_node(1, 0.0, 2.0, 0.0),    // Distance: 2.0
        create_node(2, 0.0, 0.0, 3.0),    // Distance: 3.0
        create_node(3, 10.0, 10.0, 10.0), // Distance: ~17.3
    ];

    let nearest = accelerator.gpu_knn_search(center, 2, &candidates);

    assert!(nearest.is_ok());
    let nearest = nearest.unwrap();

    println!("✅ k-NN (k=2) nearest neighbors: {:?}", nearest);
    assert_eq!(nearest.len(), 2, "Should return exactly k=2 neighbors");
    assert!(nearest.contains(&0), "Should include closest node (id=0)");
    assert!(nearest.contains(&1), "Should include second closest (id=1)");
    assert!(
        !nearest.contains(&3),
        "Should NOT include farthest node (id=3)"
    );
}

#[test]
fn test_knn_search_k_larger_than_candidates() {
    let accelerator = GpuAccelerator::new_cpu_only();

    let center = Vec3::new(0.0, 0.0, 0.0);

    let candidates = vec![create_node(0, 1.0, 0.0, 0.0), create_node(1, 2.0, 0.0, 0.0)];

    let nearest = accelerator.gpu_knn_search(center, 10, &candidates);

    assert!(nearest.is_ok());
    let nearest = nearest.unwrap();

    println!("✅ k-NN with k > candidates: {:?}", nearest);
    assert_eq!(nearest.len(), 2, "Should return all available candidates");
}

#[test]
fn test_knn_search_spatial_accuracy() {
    let accelerator = GpuAccelerator::new_cpu_only();

    let center = Vec3::new(5.0, 5.0, 5.0);

    let candidates = vec![
        create_node(0, 5.0, 5.0, 5.0), // Distance: 0.0 (exact match)
        create_node(1, 6.0, 5.0, 5.0), // Distance: 1.0
        create_node(2, 5.0, 7.0, 5.0), // Distance: 2.0
        create_node(3, 8.0, 8.0, 8.0), // Distance: ~5.2
        create_node(4, 0.0, 0.0, 0.0), // Distance: ~8.7
    ];

    let nearest = accelerator.gpu_knn_search(center, 3, &candidates);

    assert!(nearest.is_ok());
    let nearest = nearest.unwrap();

    println!("✅ k-NN spatial accuracy test: {:?}", nearest);
    assert_eq!(nearest.len(), 3);
    assert_eq!(nearest[0], 0, "Closest should be exact match");
    assert_eq!(nearest[1], 1, "Second should be distance 1.0");
    assert_eq!(nearest[2], 2, "Third should be distance 2.0");
}

#[test]
fn test_morton_encoding() {
    let accelerator = GpuAccelerator::new_cpu_only();

    let coords = vec![
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.5, 0.5, 0.5),
        Vec3::new(1.0, 1.0, 1.0),
    ];

    let codes = accelerator.gpu_morton_encode(&coords, 10);

    assert!(codes.is_ok());
    let codes = codes.unwrap();

    println!("✅ Morton encoding: {:?}", codes);
    assert_eq!(codes.len(), 3);
    assert_eq!(codes[0], 0, "Origin should have code 0");
    assert!(codes[1] > 0, "Middle point should have non-zero code");
    assert!(codes[2] > codes[1], "Further point should have larger code");
}

#[test]
fn test_batch_distance_calculation() {
    let accelerator = GpuAccelerator::new_cpu_only();

    let points_a = vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0)];

    let points_b = vec![Vec3::new(1.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.0)];

    let distances = accelerator.gpu_batch_distances(&points_a, &points_b);

    assert!(distances.is_ok());
    let distances = distances.unwrap();

    println!("✅ Batch distances: {:?}", distances);
    assert_eq!(distances.len(), 2);
    assert!(
        (distances[0] - 1.0).abs() < 0.001,
        "First distance should be 1.0"
    );
    assert!(
        (distances[1] - 1.0).abs() < 0.001,
        "Second distance should be 1.0"
    );
}
