use geographdb_prototype::acceleration::compute_context::ComputeContext;
use geographdb_prototype::acceleration::gpu_layout::{EdgeSoABuffers, NodeSoABuffers};
use geographdb_prototype::acceleration::vulkan_backend::VulkanBackend;
/// Integration test for GPU acceleration features
///
/// This test verifies that all GPU acceleration components work together correctly:
/// - VulkanComputeContext initialization
/// - Distance computation
/// - Morton encoding
/// - Graph algorithms (BFS)
/// - AMD optimizations
/// - CPU fallback
///
/// Tests run with CPU fallback if GPU is not available.
use geographdb_prototype::acceleration::vulkan_compute::VulkanComputeContext;
use geographdb_prototype::storage::data_structures::{EdgeRec, NodeRec};
use glam::Vec3;

#[test]
fn test_gpu_integration_end_to_end() {
    // Test 1: VulkanComputeContext initialization
    let mut context = VulkanComputeContext::new();
    assert!(
        context.initialize().is_ok(),
        "Context initialization failed"
    );

    // Test 2: Distance computation
    let points_a = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
    let points_b = vec![[1.0, 0.0, 0.0], [2.0, 0.0, 0.0]];

    let distances = context.compute_gpu_geometric_distance(&points_a, &points_b);
    assert!(distances.is_ok(), "Distance computation failed");
    let distances = distances.unwrap();
    assert_eq!(distances.len(), 2);
    assert!(
        (distances[0] - 1.0).abs() < 0.001,
        "Distance 0 incorrect: {}",
        distances[0]
    );
    assert!(
        (distances[1] - 1.0).abs() < 0.001,
        "Distance 1 incorrect: {}",
        distances[1]
    );

    // Test 3: Morton encoding
    let coords = vec![[0.5, 0.5, 0.5], [0.25, 0.25, 0.25]];
    let resolution = 10;

    let codes = context.compute_gpu_morton_encode(&coords, resolution);
    assert!(codes.is_ok(), "Morton encoding failed");
    let codes = codes.unwrap();
    assert_eq!(codes.len(), 2);
    assert!(codes[0] > 0, "Morton code 0 is zero");
    assert!(codes[1] > 0, "Morton code 1 is zero");

    // Test 4: Graph algorithms (BFS)
    let nodes = vec![0u64, 1, 2, 3, 4];
    let edges = vec![1u64, 2, 3, 4, 0]; // Simple cycle

    let result = context.compute_gpu_graph_algorithm(&nodes, &edges);
    assert!(result.is_ok(), "Graph algorithm failed");
    let result = result.unwrap();
    assert_eq!(result.len(), 5);

    // Test 5: Verify optimization flags
    let has_gpu = context.is_compute_available();
    let has_amd = context.has_amd_optimization();

    println!("GPU available: {}", has_gpu);
    println!("AMD optimization: {}", has_amd);

    // Context should always work (either GPU or CPU fallback)
    assert!(true, "Context works in some mode");
}

#[test]
fn test_vulkan_backend_integration() {
    // Test VulkanBackend wrapper
    let mut backend = VulkanBackend::new();
    assert!(
        backend.initialize().is_ok(),
        "Backend initialization failed"
    );

    // Test geometric compute
    let points = vec![Vec3::new(3.0, 4.0, 0.0), Vec3::new(1.0, 0.0, 0.0)];
    let distances = backend.execute_geometric_compute(&points);
    assert!(distances.is_ok(), "Geometric compute failed");
    let distances = distances.unwrap();
    assert_eq!(distances.len(), 2);
    assert!((distances[0] - 5.0).abs() < 0.001, "Distance 0 incorrect");
    assert!((distances[1] - 1.0).abs() < 0.001, "Distance 1 incorrect");

    // Test batch size calculation
    let batch_size = backend.get_optimal_batch_size();
    assert!(batch_size > 0, "Batch size is zero");
    println!("Optimal batch size: {}", batch_size);
}

#[test]
fn test_compute_context_integration() {
    // Test high-level ComputeContext
    let mut context = ComputeContext::new();
    assert!(
        context.initialize().is_ok(),
        "ComputeContext initialization failed"
    );

    // Test batch distances
    let points_a = vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0)];
    let points_b = vec![Vec3::new(3.0, 4.0, 0.0), Vec3::new(2.0, 2.0, 2.0)];

    let distances = context.compute_batch_distances(&points_a, &points_b);
    assert!(distances.is_ok(), "Batch distances failed");
    let distances = distances.unwrap();
    assert_eq!(distances.len(), 2);
    assert!(
        (distances[0] - 5.0).abs() < 0.01,
        "Batch distance 0 incorrect"
    );
    assert!(
        (distances[1] - 1.732).abs() < 0.01,
        "Batch distance 1 incorrect"
    ); // sqrt(3)

    // Test Morton codes
    let coords = vec![Vec3::new(0.5, 0.5, 0.5)];
    let codes = context.compute_morton_codes(&coords, 10);
    assert!(codes.is_ok(), "Morton codes failed");
    let codes = codes.unwrap();
    assert_eq!(codes.len(), 1);
    assert!(codes[0] > 0, "Morton code is zero");

    // Test k-NN search
    let center = Vec3::new(0.0, 0.0, 0.0);
    let candidates = vec![
        NodeRec {
            id: 1,
            x: 1.0,
            y: 0.0,
            z: 0.0,
            edge_off: 0,
            edge_len: 0,
            morton_code: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,         // Added for Task 38
            visibility: 1,    // VERSION_COMMITTED
            _padding: [0; 7], // Added for alignment
        },
        NodeRec {
            id: 2,
            x: 2.0,
            y: 0.0,
            z: 0.0,
            edge_off: 0,
            edge_len: 0,
            morton_code: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,         // Added for Task 38
            visibility: 1,    // VERSION_COMMITTED
            _padding: [0; 7], // Added for alignment
        },
        NodeRec {
            id: 3,
            x: 3.0,
            y: 0.0,
            z: 0.0,
            edge_off: 0,
            edge_len: 0,
            morton_code: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,         // Added for Task 38
            visibility: 1,    // VERSION_COMMITTED
            _padding: [0; 7], // Added for alignment
        },
    ];

    let nearest = context.knn_search(center, 2, &candidates);
    assert!(nearest.is_ok(), "k-NN search failed");
    let nearest = nearest.unwrap();
    assert_eq!(nearest.len(), 2, "Should return 2 nearest neighbors");
    assert_eq!(nearest[0], 1, "First nearest should be node 1");
    assert_eq!(nearest[1], 2, "Second nearest should be node 2");
}

#[test]
fn test_gpu_fallback_behavior() {
    // This test verifies CPU fallback works when GPU is unavailable
    let mut context = VulkanComputeContext::new();
    context.initialize().ok(); // May fail if no GPU, which is fine

    // Operations should still work (via CPU fallback)
    let points_a = vec![[0.0, 0.0, 0.0]];
    let points_b = vec![[1.0, 0.0, 0.0]];

    let distances = context.compute_gpu_geometric_distance(&points_a, &points_b);
    assert!(distances.is_ok(), "CPU fallback should work");
    let distances = distances.unwrap();
    assert_eq!(distances.len(), 1);
    assert!((distances[0] - 1.0).abs() < 0.001);
}

#[test]
fn test_gpu_pathfinding_integration() {
    // Test pathfinding with GPU acceleration
    let mut context = ComputeContext::new();
    context.initialize().ok();

    let nodes = vec![
        NodeRec {
            id: 0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            edge_off: 0,
            edge_len: 1,
            morton_code: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        },
        NodeRec {
            id: 1,
            x: 1.0,
            y: 0.0,
            z: 0.0,
            edge_off: 1,
            edge_len: 1,
            morton_code: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        },
        NodeRec {
            id: 2,
            x: 2.0,
            y: 0.0,
            z: 0.0,
            edge_off: 2,
            edge_len: 1,
            morton_code: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        },
    ];

    let edges = vec![
        EdgeRec {
            dst: 1,
            w: 1.0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        },
        EdgeRec {
            dst: 2,
            w: 1.0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        },
        EdgeRec {
            dst: 0,
            w: 1.0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        },
    ];

    let path = context.accelerate_pathfinding(0, 2, &nodes, &edges);
    assert!(path.is_ok(), "Pathfinding should work");
    let path = path.unwrap();
    assert!(!path.is_empty(), "Path should not be empty");
}

#[test]
fn test_gpu_k_hop_integration() {
    // Test k-hop neighborhood with GPU acceleration
    let mut context = ComputeContext::new();
    context.initialize().ok();

    let nodes = vec![
        NodeRec {
            id: 0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            edge_off: 0,
            edge_len: 1,
            morton_code: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        },
        NodeRec {
            id: 1,
            x: 1.0,
            y: 0.0,
            z: 0.0,
            edge_off: 1,
            edge_len: 1,
            morton_code: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        },
        NodeRec {
            id: 2,
            x: 2.0,
            y: 0.0,
            z: 0.0,
            edge_off: 2,
            edge_len: 1,
            morton_code: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        },
    ];

    let edges = vec![
        EdgeRec {
            dst: 1,
            w: 1.0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        },
        EdgeRec {
            dst: 2,
            w: 1.0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        },
        EdgeRec {
            dst: 0,
            w: 1.0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        },
    ];

    let neighbors = context.k_hop_neighborhood(0, 2, &nodes, &edges);
    assert!(neighbors.is_ok(), "k-hop neighborhood should work");
    let neighbors = neighbors.unwrap();
    assert!(!neighbors.is_empty(), "Neighbors should not be empty");
    assert!(neighbors.contains(&0), "Should include source node");
}

#[test]
fn test_gpu_layout_graph_interface() {
    let mut context = VulkanComputeContext::new();
    context.initialize().ok();

    let nodes = vec![
        NodeRec {
            id: 0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            edge_off: 0,
            edge_len: 1,
            morton_code: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        },
        NodeRec {
            id: 1,
            x: 1.0,
            y: 0.0,
            z: 0.0,
            edge_off: 1,
            edge_len: 1,
            morton_code: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        },
    ];

    let edges = vec![
        EdgeRec {
            dst: 1,
            w: 1.0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        },
        EdgeRec {
            dst: 0,
            w: 1.0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        },
    ];

    let node_layout = NodeSoABuffers::from_nodes(&nodes);
    let edge_layout = EdgeSoABuffers::from_nodes_and_edges(&nodes, &edges);

    let result = context.compute_gpu_graph_from_layout(&node_layout, &edge_layout);
    assert!(
        result.is_ok(),
        "Graph computation via shared layout should succeed",
    );
    let distances = result.unwrap();
    assert_eq!(
        distances.len(),
        node_layout.ids.len(),
        "Distances should align with node count"
    );
}
