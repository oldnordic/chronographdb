//! Integration tests for chunk-aware physical layout.
//!
//! These tests verify that the physical layout provides correct
//! and locality-improved access compared to logical chunk indexing.

use geographdb_prototype::spatial::chunk::{
    chunk_for_node, ChunkConfig, ChunkId, ChunkIndex, DEFAULT_CHUNK_SIZE,
};
use geographdb_prototype::spatial::chunk_physical::{
    compare_locality, ChunkPhysicalLayout, ChunkPhysicalStats,
};
use geographdb_prototype::storage::data_structures::NodePoint;

fn create_test_nodes(count: usize, chunk_size: f32) -> Vec<NodePoint> {
    let mut nodes = Vec::with_capacity(count);
    for i in 0..count {
        let x = (i as f32 * 10.0) % (chunk_size * 4.0);
        let y = (i as f32 * 10.0) % (chunk_size * 4.0);
        let z = (i as f32 * 10.0) % (chunk_size * 4.0);
        nodes.push(NodePoint {
            id: i as u64,
            x,
            y,
            z,
        });
    }
    nodes
}

#[test]
fn test_chunk_grouping_preserves_membership() {
    // Create nodes with known chunk assignments
    let nodes = vec![
        NodePoint { id: 1, x: 32.0, y: 32.0, z: 32.0 }, // chunk (0,0,0)
        NodePoint { id: 2, x: 32.0, y: 32.0, z: 32.0 }, // chunk (0,0,0)
        NodePoint { id: 3, x: 96.0, y: 32.0, z: 32.0 }, // chunk (1,0,0)
        NodePoint { id: 4, x: -32.0, y: 32.0, z: 32.0 }, // chunk (-1,0,0)
    ];

    let layout = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());

    // Verify chunk (0,0,0) has nodes 1 and 2
    let chunk_000 = layout.get_chunk_slice(ChunkId::new(0, 0, 0));
    assert_eq!(chunk_000.len(), 2);
    assert!(chunk_000.contains(&1));
    assert!(chunk_000.contains(&2));

    // Verify chunk (1,0,0) has node 3
    let chunk_100 = layout.get_chunk_slice(ChunkId::new(1, 0, 0));
    assert_eq!(chunk_100.len(), 1);
    assert_eq!(chunk_100[0], 3);

    // Verify chunk (-1,0,0) has node 4
    let chunk_n100 = layout.get_chunk_slice(ChunkId::new(-1, 0, 0));
    assert_eq!(chunk_n100.len(), 1);
    assert_eq!(chunk_n100[0], 4);
}

#[test]
fn test_chunk_local_retrieval_matches_logical_chunk_query() {
    let nodes = create_test_nodes(1000, DEFAULT_CHUNK_SIZE);

    // Build both index and layout
    let index = ChunkIndex::from_nodes(&nodes, ChunkConfig::default());
    let layout = ChunkPhysicalLayout::from_chunk_index(&index);

    // Compare results for all occupied chunks
    for chunk_id in index.occupied_chunks() {
        let logical_nodes: Vec<u64> = index.get_nodes_in_chunk(chunk_id).to_vec();
        let physical_nodes: Vec<u64> = layout.get_chunk_slice(chunk_id).to_vec();

        // Should contain the same nodes (order may differ)
        let mut logical_sorted = logical_nodes.clone();
        logical_sorted.sort_unstable();

        assert_eq!(
            physical_nodes, logical_sorted,
            "Physical layout should return same nodes as logical index for chunk {:?}",
            chunk_id
        );
    }
}

#[test]
fn test_chunk_grouping_boundary_correctness() {
    // Test nodes exactly at chunk boundaries
    let nodes = vec![
        NodePoint { id: 1, x: 63.9, y: 0.0, z: 0.0 }, // chunk (0,0,0) - max of chunk 0
        NodePoint { id: 2, x: 64.0, y: 0.0, z: 0.0 }, // chunk (1,0,0) - min of chunk 1
        NodePoint { id: 3, x: -0.1, y: 0.0, z: 0.0 }, // chunk (-1,0,0) - negative
        NodePoint { id: 4, x: -64.0, y: 0.0, z: 0.0 }, // chunk (-1,0,0) - exact boundary
    ];

    let layout = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());

    // Verify boundary nodes are in correct chunks
    assert!(layout.get_chunk_slice(ChunkId::new(0, 0, 0)).contains(&1));
    assert!(layout.get_chunk_slice(ChunkId::new(1, 0, 0)).contains(&2));
    assert!(layout.get_chunk_slice(ChunkId::new(-1, 0, 0)).contains(&3));
    assert!(layout.get_chunk_slice(ChunkId::new(-1, 0, 0)).contains(&4));
}

#[test]
fn test_chunk_grouped_index_rebuild_stable() {
    let nodes = create_test_nodes(500, DEFAULT_CHUNK_SIZE);

    // Build layout multiple times
    let layout1 = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());
    let layout2 = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());

    // Should produce identical results
    assert_eq!(layout1.chunk_count(), layout2.chunk_count());
    assert_eq!(layout1.node_count(), layout2.node_count());

    for chunk_id in layout1.iter().map(|(id, _)| *id) {
        let nodes1 = layout1.get_chunk_slice(chunk_id);
        let nodes2 = layout2.get_chunk_slice(chunk_id);
        assert_eq!(nodes1, nodes2, "Rebuild should produce identical layout for chunk {:?}", chunk_id);
    }
}

#[test]
fn test_physical_layout_has_sorted_chunks() {
    // Create nodes with non-sequential IDs in same chunk
    let nodes = vec![
        NodePoint { id: 100, x: 32.0, y: 32.0, z: 32.0 },
        NodePoint { id: 5, x: 33.0, y: 32.0, z: 32.0 },
        NodePoint { id: 50, x: 34.0, y: 32.0, z: 32.0 },
        NodePoint { id: 1, x: 35.0, y: 32.0, z: 32.0 },
    ];

    let layout = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());
    let chunk_nodes = layout.get_chunk_slice(ChunkId::new(0, 0, 0));

    // Should be sorted: [1, 5, 50, 100]
    assert_eq!(chunk_nodes, &[1, 5, 50, 100]);
}

#[test]
fn test_locality_comparison_improvement() {
    // Create nodes with scattered IDs in same chunk
    let nodes = vec![
        NodePoint { id: 1000, x: 32.0, y: 32.0, z: 32.0 },
        NodePoint { id: 100, x: 33.0, y: 32.0, z: 32.0 },
        NodePoint { id: 500, x: 34.0, y: 32.0, z: 32.0 },
        NodePoint { id: 10, x: 35.0, y: 32.0, z: 32.0 },
    ];

    let index = ChunkIndex::from_nodes(&nodes, ChunkConfig::default());
    let layout = ChunkPhysicalLayout::from_chunk_index(&index);

    let comparison = compare_locality(&index, &layout, ChunkId::new(0, 0, 0));

    println!("Logical scatter: {:.1}", comparison.logical_scatter);
    println!("Physical scatter: {:.1}", comparison.physical_scatter);
    println!("Improvement: {:.1}x", comparison.improvement_factor);

    // Physical should have scatter of 1.0 (consecutive IDs after sorting)
    // Logical could have large scatter (e.g., 1000 - 10 = 990 jumps)
    assert!(
        comparison.physical_scatter <= comparison.logical_scatter,
        "Physical layout should have less or equal scatter"
    );
}

#[test]
fn test_chunk_with_neighbors() {
    let nodes = vec![
        NodePoint { id: 1, x: 32.0, y: 32.0, z: 32.0 },   // chunk (0,0,0)
        NodePoint { id: 2, x: 96.0, y: 32.0, z: 32.0 },   // chunk (1,0,0) - neighbor
        NodePoint { id: 3, x: -32.0, y: 32.0, z: 32.0 },  // chunk (-1,0,0) - neighbor
        NodePoint { id: 4, x: 32.0, y: 96.0, z: 32.0 },   // chunk (0,1,0) - neighbor
        NodePoint { id: 5, x: 160.0, y: 32.0, z: 32.0 },  // chunk (2,0,0) - not neighbor
    ];

    let layout = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());
    let neighbors = layout.get_chunk_with_neighbors(ChunkId::new(0, 0, 0));

    // Should include nodes from center (0,0,0) and 26 neighbors
    // In this case: chunks (0,0,0), (1,0,0), (-1,0,0), (0,1,0)
    assert!(neighbors.contains(&1), "Should include center chunk node");
    assert!(neighbors.contains(&2), "Should include +x neighbor");
    assert!(neighbors.contains(&3), "Should include -x neighbor");
    assert!(neighbors.contains(&4), "Should include +y neighbor");
    assert!(!neighbors.contains(&5), "Should NOT include chunk (2,0,0)");
}

#[test]
fn test_memory_stats() {
    let nodes = create_test_nodes(10000, DEFAULT_CHUNK_SIZE);
    let layout = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());

    let stats = layout.stats();

    assert_eq!(stats.total_nodes, 10000);
    assert!(stats.chunk_count > 0);
    assert!(stats.avg_chunk_size > 0.0);
    assert!(stats.max_chunk_size >= stats.min_chunk_size);
    assert!(stats.memory_bytes > 0);
    assert!(stats.bytes_per_node < 20.0, "Bytes per node should be reasonable");
}

#[test]
fn test_iteration_preserves_all_nodes() {
    let nodes = create_test_nodes(1000, DEFAULT_CHUNK_SIZE);
    let layout = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());

    // Collect all nodes via iteration
    let mut collected = Vec::new();
    for (_, chunk_nodes) in layout.iter() {
        for &node_id in chunk_nodes {
            collected.push(node_id);
        }
    }

    // Sort and compare
    collected.sort_unstable();
    let expected: Vec<u64> = (0..1000).map(|i| i as u64).collect();

    assert_eq!(collected, expected, "Iteration should visit all nodes");
}

#[test]
fn test_chunk_iterator() {
    let nodes = vec![
        NodePoint { id: 5, x: 32.0, y: 32.0, z: 32.0 },
        NodePoint { id: 1, x: 33.0, y: 32.0, z: 32.0 },
        NodePoint { id: 9, x: 34.0, y: 32.0, z: 32.0 },
    ];

    let layout = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());

    // Test iter_chunk
    let collected: Vec<u64> = layout.iter_chunk(ChunkId::new(0, 0, 0)).collect();
    assert_eq!(collected, vec![1, 5, 9]);
}

#[test]
fn test_empty_chunk_handling() {
    let nodes = vec![
        NodePoint { id: 1, x: 32.0, y: 32.0, z: 32.0 },
    ];

    let layout = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());

    // Empty chunk should return empty slice
    let empty = layout.get_chunk_slice(ChunkId::new(100, 100, 100));
    assert!(empty.is_empty());

    // is_empty should return true for this chunk
    assert!(layout.chunk_is_empty(ChunkId::new(100, 100, 100)));
}

#[test]
fn test_large_scale_correctness() {
    let node_count = 100_000;
    let nodes = create_test_nodes(node_count, DEFAULT_CHUNK_SIZE);

    let index = ChunkIndex::from_nodes(&nodes, ChunkConfig::default());
    let layout = ChunkPhysicalLayout::from_chunk_index(&index);

    // Verify counts match
    assert_eq!(layout.node_count(), index.len());
    assert_eq!(layout.node_count(), node_count);

    // Verify all nodes are present
    let mut total_in_layout = 0usize;
    for (_, chunk_nodes) in layout.iter() {
        total_in_layout += chunk_nodes.len();
    }
    assert_eq!(total_in_layout, node_count);
}

#[test]
fn test_from_chunk_index_equivalence() {
    let nodes = create_test_nodes(5000, DEFAULT_CHUNK_SIZE);

    // Build via from_nodes
    let layout1 = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());

    // Build via from_chunk_index
    let index = ChunkIndex::from_nodes(&nodes, ChunkConfig::default());
    let layout2 = ChunkPhysicalLayout::from_chunk_index(&index);

    // Should produce identical results
    assert_eq!(layout1.chunk_count(), layout2.chunk_count());
    assert_eq!(layout1.node_count(), layout2.node_count());

    for chunk_id in layout1.iter().map(|(id, _)| *id) {
        assert_eq!(
            layout1.get_chunk_slice(chunk_id),
            layout2.get_chunk_slice(chunk_id)
        );
    }
}

#[test]
fn test_simd_friendly_layout() {
    // Create a chunk with many nodes
    let mut nodes = Vec::new();
    for i in 0..256 {
        nodes.push(NodePoint {
            id: i,
            x: 32.0 + (i as f32 * 0.1), // All in chunk (0,0,0)
            y: 32.0,
            z: 32.0,
        });
    }

    let layout = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());
    let chunk_nodes = layout.get_chunk_slice(ChunkId::new(0, 0, 0));

    // Should have exactly 256 nodes in one chunk
    assert_eq!(chunk_nodes.len(), 256);

    // Should be sorted for cache-friendly sequential access
    for i in 1..chunk_nodes.len() {
        assert!(
            chunk_nodes[i] >= chunk_nodes[i - 1],
            "Node IDs should be sorted for SIMD-friendly access"
        );
    }

    // Memory should be contiguous
    let ptr_diff = (&chunk_nodes[255] as *const u64 as usize) - (&chunk_nodes[0] as *const u64 as usize);
    assert_eq!(ptr_diff, 255 * 8, "Nodes should be contiguous in memory");
}

#[test]
fn test_clear_and_rebuild() {
    let nodes = create_test_nodes(1000, DEFAULT_CHUNK_SIZE);
    let mut layout = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());

    assert!(!layout.is_empty());
    assert_eq!(layout.node_count(), 1000);

    layout.clear();

    assert!(layout.is_empty());
    assert_eq!(layout.node_count(), 0);
    assert_eq!(layout.chunk_count(), 0);
}
