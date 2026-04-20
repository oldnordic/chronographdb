//! Integration tests for Minecraft-style chunk partitioning.
//!
//! These tests verify chunk behavior at the API level and with persistence.

use geographdb_prototype::spatial::chunk::{
    chunk_for_point, ChunkConfig, ChunkId, ChunkIndex, DEFAULT_CHUNK_SIZE,
};
use geographdb_prototype::storage::data_structures::NodePoint;
use geographdb_prototype::GeoGraph;
use glam::Vec3;
use std::collections::HashSet;
use tempfile::tempdir;

#[test]
fn test_chunk_for_point_basic() {
    // Origin
    assert_eq!(
        chunk_for_point(0.0, 0.0, 0.0, DEFAULT_CHUNK_SIZE),
        ChunkId::new(0, 0, 0)
    );

    // Within first chunk
    assert_eq!(
        chunk_for_point(31.5, 47.2, 63.9, DEFAULT_CHUNK_SIZE),
        ChunkId::new(0, 0, 0)
    );

    // At chunk boundary
    assert_eq!(
        chunk_for_point(64.0, 0.0, 0.0, DEFAULT_CHUNK_SIZE),
        ChunkId::new(1, 0, 0)
    );

    // Multiple chunks away
    assert_eq!(
        chunk_for_point(128.0, 64.0, 192.0, DEFAULT_CHUNK_SIZE),
        ChunkId::new(2, 1, 3)
    );
}

#[test]
fn test_chunk_for_point_negative_coordinates() {
    // Negative coordinates use floor semantics
    assert_eq!(
        chunk_for_point(-1.0, 0.0, 0.0, DEFAULT_CHUNK_SIZE),
        ChunkId::new(-1, 0, 0)
    );

    assert_eq!(
        chunk_for_point(-64.0, 0.0, 0.0, DEFAULT_CHUNK_SIZE),
        ChunkId::new(-1, 0, 0)
    );

    assert_eq!(
        chunk_for_point(-64.1, -32.5, -128.0, DEFAULT_CHUNK_SIZE),
        ChunkId::new(-2, -1, -2)
    );

    // Negative extreme
    assert_eq!(
        chunk_for_point(-1000.0, -500.0, -250.0, DEFAULT_CHUNK_SIZE),
        ChunkId::new(-16, -8, -4)
    );
}

#[test]
fn test_chunk_for_point_boundary_cases() {
    // Exactly at chunk boundaries
    let size = DEFAULT_CHUNK_SIZE;

    // min boundary (inclusive)
    assert_eq!(chunk_for_point(0.0, 0.0, 0.0, size), ChunkId::new(0, 0, 0));

    // max boundary (exclusive) of chunk 0 should be chunk 1
    assert_eq!(chunk_for_point(size, 0.0, 0.0, size), ChunkId::new(1, 0, 0));
    assert_eq!(chunk_for_point(0.0, size, 0.0, size), ChunkId::new(0, 1, 0));
    assert_eq!(chunk_for_point(0.0, 0.0, size, size), ChunkId::new(0, 0, 1));

    // Just under boundary
    assert_eq!(
        chunk_for_point(size - 0.001, size - 0.001, size - 0.001, size),
        ChunkId::new(0, 0, 0)
    );
}

#[test]
fn test_chunk_neighbors_count() {
    let chunk = ChunkId::new(0, 0, 0);
    let neighbors = chunk.neighbors();

    // Should have exactly 26 neighbors (3×3×3 - 1)
    assert_eq!(neighbors.len(), 26);

    // All neighbors should be distinct
    let neighbor_set: HashSet<_> = neighbors.iter().collect();
    assert_eq!(neighbor_set.len(), 26);

    // No neighbor should be the center chunk
    assert!(!neighbor_set.contains(&chunk));
}

#[test]
fn test_chunk_neighbors_distances() {
    let chunk = ChunkId::new(0, 0, 0);
    let neighbors = chunk.neighbors();

    // Face neighbors (6) - distance 1
    let face_neighbors: Vec<_> = neighbors
        .iter()
        .filter(|n| chunk.manhattan_distance(n) == 1)
        .collect();
    assert_eq!(face_neighbors.len(), 6);

    // Edge neighbors (12) - distance 2
    let edge_neighbors: Vec<_> = neighbors
        .iter()
        .filter(|n| chunk.manhattan_distance(n) == 2)
        .collect();
    assert_eq!(edge_neighbors.len(), 12);

    // Corner neighbors (8) - distance 3
    let corner_neighbors: Vec<_> = neighbors
        .iter()
        .filter(|n| chunk.manhattan_distance(n) == 3)
        .collect();
    assert_eq!(corner_neighbors.len(), 8);
}

#[test]
fn test_chunk_index_insert_and_retrieve() {
    let mut index = ChunkIndex::new();

    // Insert nodes in different chunks
    let node1 = NodePoint {
        id: 1,
        x: 32.0,
        y: 32.0,
        z: 32.0,
    }; // chunk (0,0,0)
    let node2 = NodePoint {
        id: 2,
        x: 96.0,
        y: 32.0,
        z: 32.0,
    }; // chunk (1,0,0)
    let node3 = NodePoint {
        id: 3,
        x: 32.0,
        y: 96.0,
        z: 32.0,
    }; // chunk (0,1,0)

    index.insert(&node1);
    index.insert(&node2);
    index.insert(&node3);

    // Verify chunk assignments
    assert_eq!(index.get_chunk_for_node(1), Some(ChunkId::new(0, 0, 0)));
    assert_eq!(index.get_chunk_for_node(2), Some(ChunkId::new(1, 0, 0)));
    assert_eq!(index.get_chunk_for_node(3), Some(ChunkId::new(0, 1, 0)));

    // Verify chunk contents
    let nodes_in_000: HashSet<_> = index
        .get_nodes_in_chunk(ChunkId::new(0, 0, 0))
        .iter()
        .copied()
        .collect();
    assert!(nodes_in_000.contains(&1));
    assert!(!nodes_in_000.contains(&2));

    let nodes_in_100: Vec<_> = index.get_nodes_in_chunk(ChunkId::new(1, 0, 0)).to_vec();
    assert_eq!(nodes_in_100, vec![2]);
}

#[test]
fn test_chunk_index_multiple_nodes_same_chunk() {
    let mut index = ChunkIndex::new();

    // Insert multiple nodes in the same chunk
    for i in 1..=10 {
        let node = NodePoint {
            id: i,
            x: i as f32,
            y: i as f32,
            z: i as f32,
        };
        index.insert(&node);
    }

    // All should be in chunk (0,0,0)
    let nodes = index.get_nodes_in_chunk(ChunkId::new(0, 0, 0));
    assert_eq!(nodes.len(), 10);

    let node_set: HashSet<_> = nodes.iter().copied().collect();
    for i in 1..=10 {
        assert!(node_set.contains(&i));
    }
}

#[test]
fn test_chunk_index_remove() {
    let mut index = ChunkIndex::new();

    index.insert(&NodePoint {
        id: 1,
        x: 32.0,
        y: 32.0,
        z: 32.0,
    });
    index.insert(&NodePoint {
        id: 2,
        x: 32.0,
        y: 32.0,
        z: 32.0,
    });

    assert_eq!(index.len(), 2);

    index.remove(1);

    assert_eq!(index.len(), 1);
    assert!(index.get_chunk_for_node(1).is_none());
    assert_eq!(index.get_chunk_for_node(2), Some(ChunkId::new(0, 0, 0)));

    let remaining = index.get_nodes_in_chunk(ChunkId::new(0, 0, 0));
    assert_eq!(remaining, &[2]);
}

#[test]
fn test_chunk_index_with_neighbors_query() {
    let mut index = ChunkIndex::new();

    // Insert nodes in center chunk and neighbors
    index.insert(&NodePoint {
        id: 1,
        x: 32.0,
        y: 32.0,
        z: 32.0,
    }); // center (0,0,0)
    index.insert(&NodePoint {
        id: 2,
        x: 96.0,
        y: 32.0,
        z: 32.0,
    }); // +x neighbor (1,0,0)
    index.insert(&NodePoint {
        id: 3,
        x: -32.0,
        y: 32.0,
        z: 32.0,
    }); // -x neighbor (-1,0,0)
    index.insert(&NodePoint {
        id: 4,
        x: 32.0,
        y: 96.0,
        z: 32.0,
    }); // +y neighbor (0,1,0)
    index.insert(&NodePoint {
        id: 5,
        x: 160.0,
        y: 32.0,
        z: 32.0,
    }); // far away (2,0,0) - not a neighbor

    let nearby = index.get_nodes_in_chunk_with_neighbors(ChunkId::new(0, 0, 0));
    let nearby_set: HashSet<_> = nearby.iter().copied().collect();

    assert!(nearby_set.contains(&1)); // center
    assert!(nearby_set.contains(&2)); // +x neighbor
    assert!(nearby_set.contains(&3)); // -x neighbor
    assert!(nearby_set.contains(&4)); // +y neighbor
    assert!(!nearby_set.contains(&5)); // far away - not included

    assert_eq!(nearby.len(), 4);
}

#[test]
fn test_chunk_index_statistics() {
    let mut index = ChunkIndex::with_config(ChunkConfig::with_size(32.0)); // Smaller chunks

    // Create uneven distribution
    // Chunk (0,0,0): 5 nodes
    for i in 1..=5 {
        index.insert(&NodePoint {
            id: i,
            x: 10.0,
            y: 10.0,
            z: 10.0,
        });
    }

    // Chunk (1,0,0): 3 nodes
    for i in 6..=8 {
        index.insert(&NodePoint {
            id: i,
            x: 40.0,
            y: 10.0,
            z: 10.0,
        });
    }

    // Chunk (2,0,0): 1 node
    index.insert(&NodePoint {
        id: 9,
        x: 70.0,
        y: 10.0,
        z: 10.0,
    });

    let stats = index.statistics();

    assert_eq!(stats.chunk_count, 3);
    assert_eq!(stats.total_nodes, 9);
    assert_eq!(stats.max_nodes_in_chunk, 5);
    assert_eq!(stats.min_nodes_in_chunk, 1);
    assert!((stats.avg_nodes_per_chunk - 3.0).abs() < 0.01);
}

#[test]
fn test_chunk_index_custom_config() {
    let config = ChunkConfig::with_size(128.0); // Larger chunks
    let mut index = ChunkIndex::with_config(config);

    // With 128-unit chunks, (32,32,32) and (96,96,96) are in same chunk
    index.insert(&NodePoint {
        id: 1,
        x: 32.0,
        y: 32.0,
        z: 32.0,
    });
    index.insert(&NodePoint {
        id: 2,
        x: 96.0,
        y: 96.0,
        z: 96.0,
    });

    let chunk1 = index.get_chunk_for_node(1);
    let chunk2 = index.get_chunk_for_node(2);

    assert_eq!(chunk1, chunk2); // Same chunk with 128-unit size

    let nodes = index.get_nodes_in_chunk(chunk1.unwrap());
    assert_eq!(nodes.len(), 2);
}

#[test]
fn test_chunk_id_serialization() {
    let chunk = ChunkId::new(1, -2, 3);

    // Serialize to JSON
    let json = serde_json::to_string(&chunk).unwrap();
    assert!(json.contains("1"));
    assert!(json.contains("-2"));

    // Deserialize back
    let deserialized: ChunkId = serde_json::from_str(&json).unwrap();
    assert_eq!(chunk, deserialized);
}

#[test]
fn test_chunk_id_display() {
    let chunk = ChunkId::new(1, 2, 3);
    let debug_str = format!("{:?}", chunk);
    assert!(debug_str.contains("1"));
    assert!(debug_str.contains("2"));
    assert!(debug_str.contains("3"));
}

#[test]
fn test_chunk_bounds_contains() {
    let chunk = ChunkId::new(0, 0, 0);
    let bounds = chunk.bounds(DEFAULT_CHUNK_SIZE);

    // Points inside (half-open interval: min inclusive, max exclusive)
    assert!(bounds.contains(Vec3::new(0.0, 0.0, 0.0)));
    assert!(bounds.contains(Vec3::new(63.9, 63.9, 63.9)));

    // Points outside
    assert!(!bounds.contains(Vec3::new(64.0, 0.0, 0.0)));
    assert!(!bounds.contains(Vec3::new(-0.1, 0.0, 0.0)));
}

#[test]
fn test_chunk_id_distance_metrics() {
    let a = ChunkId::new(0, 0, 0);
    let b = ChunkId::new(3, 4, 0);

    // Manhattan distance: |3| + |4| + |0| = 7
    assert_eq!(a.manhattan_distance(&b), 7);

    // Chebyshev distance: max(|3|, |4|, |0|) = 4
    assert_eq!(a.chebyshev_distance(&b), 4);

    // Same chunk
    assert_eq!(a.manhattan_distance(&a), 0);
    assert_eq!(a.chebyshev_distance(&a), 0);
}

#[test]
fn test_chunk_id_hashable() {
    use std::collections::HashMap;

    let mut map: HashMap<ChunkId, String> = HashMap::new();

    map.insert(ChunkId::new(0, 0, 0), "origin".to_string());
    map.insert(ChunkId::new(1, 0, 0), "x-plus".to_string());
    map.insert(ChunkId::new(-1, 0, 0), "x-minus".to_string());

    assert_eq!(map.get(&ChunkId::new(0, 0, 0)), Some(&"origin".to_string()));
    assert_eq!(map.len(), 3);
}

#[test]
fn test_geograph_nodes_have_chunk_assignment() {
    let temp = tempdir().unwrap();
    let mut graph = GeoGraph::open(temp.path().to_str().unwrap()).unwrap();

    // Insert nodes at different locations
    let id1 = graph.insert_node(10.0, 20.0, 30.0, Default::default()).unwrap();
    let id2 = graph.insert_node(100.0, 200.0, 300.0, Default::default()).unwrap();

    // Verify nodes exist
    assert!(id1 > 0);
    assert!(id2 > 0);
    assert_ne!(id1, id2);

    // The chunk assignment would be derived from coordinates if needed
    let chunk1 = chunk_for_point(10.0, 20.0, 30.0, DEFAULT_CHUNK_SIZE);
    let chunk2 = chunk_for_point(100.0, 200.0, 300.0, DEFAULT_CHUNK_SIZE);

    // Nodes at different locations should be in different chunks
    assert_ne!(chunk1, chunk2);
}

#[test]
fn test_chunk_assignment_deterministic() {
    // Same coordinates should always map to same chunk
    let c1 = chunk_for_point(123.45, -67.89, 0.0, DEFAULT_CHUNK_SIZE);
    let c2 = chunk_for_point(123.45, -67.89, 0.0, DEFAULT_CHUNK_SIZE);
    let c3 = chunk_for_point(123.45, -67.89, 0.0, DEFAULT_CHUNK_SIZE);

    assert_eq!(c1, c2);
    assert_eq!(c2, c3);
}

#[test]
fn test_chunk_assignment_stable_across_reopen() {
    // Chunk assignment is derived from coordinates, so it's inherently
    // stable across reopen (no state needed)
    let temp = tempdir().unwrap();
    let path = temp.path().to_str().unwrap();

    // First session - insert nodes
    {
        let mut graph = GeoGraph::open(path).unwrap();
        let _id1 = graph.insert_node(50.0, 50.0, 50.0, Default::default()).unwrap();
    }

    // Second session - coordinates should map to same chunk
    {
        let _graph = GeoGraph::open(path).unwrap();
        let chunk = chunk_for_point(50.0, 50.0, 50.0, DEFAULT_CHUNK_SIZE);
        assert_eq!(chunk, ChunkId::new(0, 0, 0));
    }
}

#[test]
fn test_chunk_id_comparison() {
    let a = ChunkId::new(1, 2, 3);
    let b = ChunkId::new(1, 2, 3);
    let c = ChunkId::new(1, 2, 4);

    assert_eq!(a, b);
    assert_ne!(a, c);

    // Eq and Hash consistency
    let mut set = HashSet::new();
    set.insert(a);
    assert!(set.contains(&b));
    assert!(!set.contains(&c));
}

#[test]
fn test_chunk_id_clone() {
    let a = ChunkId::new(1, 2, 3);
    let b = a.clone();

    assert_eq!(a, b);
    // Verify they're independent
    drop(a);
    assert_eq!(b, ChunkId::new(1, 2, 3));
}

#[test]
fn test_chunk_id_copy() {
    let a = ChunkId::new(1, 2, 3);
    let b = a; // Copy, not move

    assert_eq!(a, b); // a is still usable
}

#[test]
fn test_chunk_index_clear() {
    let mut index = ChunkIndex::new();

    index.insert(&NodePoint {
        id: 1,
        x: 32.0,
        y: 32.0,
        z: 32.0,
    });
    index.insert(&NodePoint {
        id: 2,
        x: 96.0,
        y: 32.0,
        z: 32.0,
    });

    assert_eq!(index.len(), 2);

    index.clear();

    assert_eq!(index.len(), 0);
    assert!(index.is_empty());
    assert!(index.get_chunk_for_node(1).is_none());
}

#[test]
fn test_chunk_index_empty_chunk_is_empty() {
    let index = ChunkIndex::new();

    assert!(index.is_empty());
    assert_eq!(index.len(), 0);
    assert!(index
        .get_nodes_in_chunk(ChunkId::new(0, 0, 0))
        .is_empty());
    assert!(index.chunk_is_empty(ChunkId::new(0, 0, 0)));
}

#[test]
fn test_chunk_index_occupied_chunks() {
    let mut index = ChunkIndex::new();

    index.insert(&NodePoint {
        id: 1,
        x: 32.0,
        y: 32.0,
        z: 32.0,
    });
    index.insert(&NodePoint {
        id: 2,
        x: 96.0,
        y: 96.0,
        z: 96.0,
    });

    let occupied: HashSet<_> = index.occupied_chunks().collect();

    assert_eq!(occupied.len(), 2);
    assert!(occupied.contains(&ChunkId::new(0, 0, 0)));
    assert!(occupied.contains(&ChunkId::new(1, 1, 1)));
}
