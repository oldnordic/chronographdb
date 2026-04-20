//! Integration tests for chunk-local node data colocation.
//!
//! These tests verify that ChunkNodeData provides correct and locality-improved
//! access to actual node records, not just node IDs.

use geographdb_prototype::spatial::chunk::{ChunkConfig, ChunkId, ChunkIndex, DEFAULT_CHUNK_SIZE};
use geographdb_prototype::spatial::chunk_node_data::{
    ChunkNodeData, ChunkNodeDataBuilder, NodeHotData,
};
use geographdb_prototype::spatial::chunk_physical::ChunkPhysicalLayout;
use geographdb_prototype::storage::data_structures::NodePoint;

fn create_test_nodes(count: usize) -> Vec<NodePoint> {
    let mut nodes = Vec::with_capacity(count);
    for i in 0..count {
        let x = (i as f32 * 10.0) % 256.0;
        let y = (i as f32 * 10.0) % 256.0;
        let z = (i as f32 * 10.0) % 256.0;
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
fn test_chunk_node_colocation_preserves_membership() {
    // Create nodes with known chunk assignments
    let nodes = vec![
        NodePoint { id: 1, x: 32.0, y: 32.0, z: 32.0 }, // chunk (0,0,0)
        NodePoint { id: 2, x: 32.0, y: 32.0, z: 32.0 }, // chunk (0,0,0)
        NodePoint { id: 3, x: 96.0, y: 32.0, z: 32.0 }, // chunk (1,0,0)
        NodePoint { id: 4, x: -32.0, y: 32.0, z: 32.0 }, // chunk (-1,0,0)
    ];

    let layout = ChunkNodeData::from_nodes(&nodes, |_| 0, ChunkConfig::default());

    // Verify chunk (0,0,0) has nodes 1 and 2
    let chunk_000 = layout.get_chunk_data(ChunkId::new(0, 0, 0));
    assert_eq!(chunk_000.len(), 2);
    let ids: Vec<u64> = chunk_000.iter().map(|n| n.id).collect();
    assert!(ids.contains(&1));
    assert!(ids.contains(&2));

    // Verify positions are preserved
    let node1 = chunk_000.iter().find(|n| n.id == 1).unwrap();
    assert!((node1.x - 32.0).abs() < 0.001);
    assert!((node1.y - 32.0).abs() < 0.001);
    assert!((node1.z - 32.0).abs() < 0.001);
}

#[test]
fn test_chunk_node_colocation_matches_logical_query() {
    let nodes = create_test_nodes(1000);

    // Build ChunkIndex for logical query
    let index = ChunkIndex::from_nodes(&nodes, ChunkConfig::default());

    // Build ChunkNodeData for colocated access
    let layout = ChunkNodeData::from_nodes(&nodes, |_| 0, ChunkConfig::default());

    // Compare results for all occupied chunks
    for chunk_id in index.occupied_chunks() {
        let logical_ids: Vec<u64> = index.get_nodes_in_chunk(chunk_id).to_vec();
        let colocated_data = layout.get_chunk_data(chunk_id);
        let colocated_ids: Vec<u64> = colocated_data.iter().map(|n| n.id).collect();

        // Should contain the same node IDs
        assert_eq!(
            colocated_ids.len(),
            logical_ids.len(),
            "Chunk {:?} should have same node count",
            chunk_id
        );

        // Sort both and compare
        let mut logical_sorted = logical_ids.clone();
        logical_sorted.sort_unstable();
        assert_eq!(
            colocated_ids, logical_sorted,
            "Chunk {:?} should have same nodes",
            chunk_id
        );
    }
}

#[test]
fn test_chunk_node_colocation_boundary_correctness() {
    // Test nodes exactly at chunk boundaries
    let nodes = vec![
        NodePoint { id: 1, x: 63.9, y: 0.0, z: 0.0 }, // chunk (0,0,0)
        NodePoint { id: 2, x: 64.0, y: 0.0, z: 0.0 }, // chunk (1,0,0)
        NodePoint { id: 3, x: -0.1, y: 0.0, z: 0.0 }, // chunk (-1,0,0)
    ];

    let layout = ChunkNodeData::from_nodes(&nodes, |_| 0, ChunkConfig::default());

    // Verify boundary nodes are in correct chunks with correct positions
    assert_eq!(layout.get_chunk_data(ChunkId::new(0, 0, 0)).len(), 1);
    assert_eq!(layout.get_chunk_data(ChunkId::new(1, 0, 0)).len(), 1);
    assert_eq!(layout.get_chunk_data(ChunkId::new(-1, 0, 0)).len(), 1);

    // Verify positions preserved
    let node1 = &layout.get_chunk_data(ChunkId::new(0, 0, 0))[0];
    assert!((node1.x - 63.9).abs() < 0.001);
}

#[test]
fn test_chunk_node_colocation_rebuild_stable() {
    let nodes = create_test_nodes(500);

    // Build layout multiple times
    let layout1 = ChunkNodeData::from_nodes(&nodes, |_| 0, ChunkConfig::default());
    let layout2 = ChunkNodeData::from_nodes(&nodes, |_| 0, ChunkConfig::default());

    // Should produce identical results
    assert_eq!(layout1.chunk_count(), layout2.chunk_count());
    assert_eq!(layout1.node_count(), layout2.node_count());

    for chunk_id in layout1.iter().map(|(id, _)| *id) {
        let data1: Vec<u64> = layout1.get_chunk_data(chunk_id).iter().map(|n| n.id).collect();
        let data2: Vec<u64> = layout2.get_chunk_data(chunk_id).iter().map(|n| n.id).collect();
        assert_eq!(data1, data2, "Rebuild should produce identical layout");
    }
}

#[test]
fn test_data_contiguity() {
    // Create many nodes to ensure some chunks have multiple nodes
    let nodes = create_test_nodes(10000);
    let layout = ChunkNodeData::from_nodes(&nodes, |_| 0, ChunkConfig::default());

    // Find a chunk with multiple nodes and verify contiguity
    let mut found_contiguous = false;
    for (_, data) in layout.iter() {
        if data.len() >= 2 {
            let ptr1 = &data[0] as *const NodeHotData as usize;
            let ptr2 = &data[1] as *const NodeHotData as usize;
            assert_eq!(
                ptr2 - ptr1,
                std::mem::size_of::<NodeHotData>(),
                "Node data should be contiguous"
            );
            found_contiguous = true;
            break;
        }
    }
    assert!(found_contiguous, "Should have found a chunk with multiple nodes");
}

#[test]
fn test_data_locality_vs_physical_layout() {
    let nodes = create_test_nodes(1000);

    // Build physical layout (IDs only)
    let physical_layout = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());

    // Build node data layout (actual data)
    let node_data = ChunkNodeData::from_nodes(&nodes, |_| 0, ChunkConfig::default());

    // Both should have same structure
    assert_eq!(node_data.chunk_count(), physical_layout.chunk_count());
    assert_eq!(node_data.node_count(), physical_layout.node_count());

    // For each chunk, data should be in same order
    for (chunk_id, physical_ids) in physical_layout.iter() {
        let node_data_ids: Vec<u64> = node_data
            .get_chunk_data(*chunk_id)
            .iter()
            .map(|n| n.id)
            .collect();

        assert_eq!(
            node_data_ids, physical_ids,
            "Node data order should match physical layout order"
        );
    }
}

#[test]
fn test_from_physical_layout() {
    let nodes = create_test_nodes(1000);

    // Build physical layout first
    let physical = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());

    // Build node data from physical layout with data function
    let layout = ChunkNodeData::from_physical_layout(&physical, |id| {
        nodes.iter().find(|n| n.id == id).map(|n| NodeHotData::from_node_point(n, 0))
    }, ChunkConfig::default());

    // Should have same structure
    assert_eq!(layout.node_count(), physical.node_count());
    assert_eq!(layout.chunk_count(), physical.chunk_count());
}

#[test]
fn test_memory_efficiency() {
    let nodes = create_test_nodes(10000);
    let layout = ChunkNodeData::from_nodes(&nodes, |_| 0, ChunkConfig::default());

    let stats = layout.stats();

    // NodeHotData should be 24 bytes
    assert_eq!(std::mem::size_of::<NodeHotData>(), 24);

    // Bytes per node should be reasonable (< 30 with overhead)
    assert!(
        stats.bytes_per_node < 30.0,
        "Bytes per node should be < 30, got {:.1}",
        stats.bytes_per_node
    );

    // Should save memory vs full NodeRec (72 bytes)
    assert!(
        stats.memory_saved_vs_noderec > 0,
        "Should save memory vs NodeRec"
    );
}

#[test]
fn test_chunk_with_neighbors_data() {
    let nodes = vec![
        NodePoint { id: 1, x: 32.0, y: 32.0, z: 32.0 },   // chunk (0,0,0)
        NodePoint { id: 2, x: 96.0, y: 32.0, z: 32.0 },   // chunk (1,0,0)
        NodePoint { id: 3, x: -32.0, y: 32.0, z: 32.0 },  // chunk (-1,0,0)
        NodePoint { id: 4, x: 32.0, y: 96.0, z: 32.0 },   // chunk (0,1,0)
        NodePoint { id: 5, x: 160.0, y: 32.0, z: 32.0 },  // chunk (2,0,0) - not neighbor
    ];

    let layout = ChunkNodeData::from_nodes(&nodes, |_| 0, ChunkConfig::default());
    let neighbors = layout.get_chunk_with_neighbors(ChunkId::new(0, 0, 0));

    // Should include 4 nodes (center + 3 neighbors, not the far one)
    assert_eq!(neighbors.len(), 4);

    let ids: Vec<u64> = neighbors.iter().map(|n| n.id).collect();
    assert!(ids.contains(&1));
    assert!(ids.contains(&2));
    assert!(ids.contains(&3));
    assert!(ids.contains(&4));
    assert!(!ids.contains(&5));
}

#[test]
fn test_find_in_chunk() {
    let nodes = vec![
        NodePoint { id: 10, x: 32.0, y: 32.0, z: 32.0 },
        NodePoint { id: 20, x: 33.0, y: 32.0, z: 32.0 },
        NodePoint { id: 30, x: 34.0, y: 32.0, z: 32.0 },
    ];

    let layout = ChunkNodeData::from_nodes(&nodes, |_| 0, ChunkConfig::default());
    let chunk_id = ChunkId::new(0, 0, 0);

    // Should find existing nodes
    let found = layout.find_in_chunk(chunk_id, 20);
    assert!(found.is_some());
    assert_eq!(found.unwrap().id, 20);

    // Should not find non-existent nodes
    assert!(layout.find_in_chunk(chunk_id, 99).is_none());
}

#[test]
fn test_builder_pattern() {
    let mut builder = ChunkNodeDataBuilder::new(ChunkConfig::default());

    // Add nodes one by one
    for i in 0..100 {
        let point = NodePoint {
            id: i as u64,
            x: (i as f32 * 10.0) % 256.0,
            y: (i as f32 * 10.0) % 256.0,
            z: (i as f32 * 10.0) % 256.0,
        };
        builder.add_node(&point, 0);
    }

    let layout = builder.build();

    assert_eq!(layout.node_count(), 100);
    assert!(layout.chunk_count() > 0);

    // Data should be sorted
    for (_, data) in layout.iter() {
        let is_sorted = data.windows(2).all(|w| w[0].id <= w[1].id);
        assert!(is_sorted, "Data should be sorted by ID");
    }
}

#[test]
fn test_large_scale_correctness() {
    let node_count = 100_000;
    let nodes = create_test_nodes(node_count);

    let layout = ChunkNodeData::from_nodes(&nodes, |_| 0, ChunkConfig::default());

    // Verify all nodes are present
    let mut total_found = 0usize;
    for (_, chunk_data) in layout.iter() {
        total_found += chunk_data.len();
    }
    assert_eq!(total_found, node_count);

    // Verify no duplicates
    let mut all_ids: Vec<u64> = layout
        .iter()
        .flat_map(|(_, data)| data.iter().map(|n| n.id))
        .collect();
    all_ids.sort_unstable();
    all_ids.dedup();
    assert_eq!(all_ids.len(), node_count);
}

#[test]
fn test_iteration_performance_characteristics() {
    let nodes = create_test_nodes(10000);
    let layout = ChunkNodeData::from_nodes(&nodes, |_| 0, ChunkConfig::default());

    // Sequential iteration over chunk data should be fast (cache friendly)
    let mut sum = 0.0f32;
    for (_, chunk_data) in layout.iter() {
        for node in chunk_data {
            sum += node.x + node.y + node.z;
        }
    }

    // Just verify iteration works and produces reasonable sum
    assert!(sum > 0.0);
}

#[test]
fn test_visibility_filtering() {
    let nodes = vec![
        NodePoint { id: 1, x: 32.0, y: 32.0, z: 32.0 },
        NodePoint { id: 2, x: 33.0, y: 32.0, z: 32.0 },
        NodePoint { id: 3, x: 34.0, y: 32.0, z: 32.0 },
    ];

    // Node 2 is tombstoned
    let layout = ChunkNodeData::from_nodes(&nodes, |id| if id == 2 { 1 } else { 0 }, ChunkConfig::default());

    let chunk_data = layout.get_chunk_data(ChunkId::new(0, 0, 0));
    assert_eq!(chunk_data.len(), 3);

    // Check visibility
    assert!(chunk_data.iter().find(|n| n.id == 1).unwrap().is_visible());
    assert!(!chunk_data.iter().find(|n| n.id == 2).unwrap().is_visible());
    assert!(chunk_data.iter().find(|n| n.id == 3).unwrap().is_visible());
}

#[test]
fn test_simd_friendly_layout() {
    // Create a chunk with many nodes for potential SIMD operations
    let mut nodes = Vec::new();
    for i in 0..256 {
        nodes.push(NodePoint {
            id: i,
            x: 32.0 + (i as f32 * 0.1),
            y: 32.0,
            z: 32.0,
        });
    }

    let layout = ChunkNodeData::from_nodes(&nodes, |_| 0, ChunkConfig::default());

    // Get the chunk data
    let chunk_data = layout.get_chunk_data(ChunkId::new(0, 0, 0));
    assert!(chunk_data.len() >= 256);

    // Verify alignment - NodeHotData is #[repr(C)] and fields are ordered for access
    let first = &chunk_data[0];
    let second = &chunk_data[1];

    // Memory should be contiguous
    let ptr_diff = (second as *const NodeHotData as usize) - (first as *const NodeHotData as usize);
    assert_eq!(ptr_diff, 24, "Should be exactly 24 bytes between records");

    // x coordinates should be sequential (SIMD-friendly stride)
    for i in 1..chunk_data.len().min(256) {
        assert!(chunk_data[i].x > chunk_data[i-1].x, "Positions should be ordered for SIMD stride");
    }
}
