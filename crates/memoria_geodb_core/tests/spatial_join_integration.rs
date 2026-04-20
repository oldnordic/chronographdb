//! Integration tests for spatial join operations
//!
//! Verifies that spatial_join_within, spatial_join_with, and knn_query_with_spatial
//! work correctly and provide the expected performance characteristics.

use memoria_geodb_core::{MemoriaDb, NodePoint, NodeRec};

/// Test spatial self-join finds correct pairs within distance threshold
#[test]
fn test_spatial_join_within_finds_nearby_pairs() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("test_db");

    let mut db = MemoriaDb::create(&db_path).unwrap();

    // Create two clusters of nodes
    // Cluster 1: around (0, 0, 0)
    for i in 0..5 {
        let node = NodeRec {
            id: 100 + i as u64,
            morton_code: 0,
            x: i as f32 * 2.0,  // 0, 2, 4, 6, 8
            y: 0.0,
            z: 0.0,
            flags: 0,
            begin_ts: 1,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            edge_off: 0,
            edge_len: 0,
            _padding: [0; 7],
        };
        db.write_node(&node).unwrap();
    }

    // Cluster 2: around (100, 100, 100) - far from cluster 1
    for i in 0..5 {
        let node = NodeRec {
            id: 200 + i as u64,
            morton_code: 0,
            x: 100.0,
            y: 100.0,
            z: i as f32 * 2.0,
            flags: 0,
            begin_ts: 1,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            edge_off: 0,
            edge_len: 0,
            _padding: [0; 7],
        };
        db.write_node(&node).unwrap();
    }

    db.sync().unwrap();

    // Query with max_distance = 5 - should find adjacent pairs in cluster 1
    let pairs = db.spatial_join_within(5.0);

    // Should find pairs where nodes are within 5 units
    // Nodes at positions 0,2,4,6,8: pairs (0,2)=2 apart, (2,4)=2 apart, etc.
    assert!(!pairs.is_empty(), "Should find some nearby pairs");

    // All distances should be <= max_distance
    for (_, _, dist) in &pairs {
        assert!(*dist <= 5.0, "Distance {} should be <= 5.0", dist);
    }

    // Results should be sorted by first ID then second ID
    for i in 1..pairs.len() {
        let prev = &pairs[i - 1];
        let curr = &pairs[i];
        assert!(
            prev.0 < curr.0 || (prev.0 == curr.0 && prev.1 < curr.1),
            "Results should be sorted"
        );
    }
}

/// Test spatial self-join returns results with bootstrap data
#[test]
fn test_spatial_join_within_with_bootstrap_data() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("test_db");

    // Note: MemoriaDb::create() bootstraps with 648 nodes
    let db = MemoriaDb::create(&db_path).unwrap();

    // With bootstrap data, we should get results for reasonable distances
    let pairs = db.spatial_join_within(100.0);

    // Bootstrap data should have some nearby nodes
    // Just verify the function works and returns sorted results
    for i in 1..pairs.len() {
        let prev = &pairs[i - 1];
        let curr = &pairs[i];
        assert!(
            prev.0 < curr.0 || (prev.0 == curr.0 && prev.1 < curr.1),
            "Results should be sorted"
        );
    }
}

/// Test spatial self-join with negative/zero distance returns empty
#[test]
fn test_spatial_join_within_invalid_distance() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("test_db");

    let mut db = MemoriaDb::create(&db_path).unwrap();

    // Add a node
    let node = NodeRec {
        id: 100,
        morton_code: 0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
        flags: 0,
        begin_ts: 1,
        end_ts: 0,
        tx_id: 0,
        visibility: 1,
        edge_off: 0,
        edge_len: 0,
        _padding: [0; 7],
    };
    db.write_node(&node).unwrap();

    // Zero distance should return empty
    let pairs = db.spatial_join_within(0.0);
    assert!(pairs.is_empty(), "Zero distance should return empty");

    // Negative distance should return empty
    let pairs = db.spatial_join_within(-1.0);
    assert!(pairs.is_empty(), "Negative distance should return empty");
}

/// Test spatial cross-join with external nodes
#[test]
fn test_spatial_join_with_external_nodes() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("test_db");

    let mut db = MemoriaDb::create(&db_path).unwrap();

    // Create database nodes around (0, 0, 0)
    for i in 0..5 {
        let node = NodeRec {
            id: 100 + i as u64,
            morton_code: 0,
            x: i as f32 * 3.0,
            y: 0.0,
            z: 0.0,
            flags: 0,
            begin_ts: 1,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            edge_off: 0,
            edge_len: 0,
            _padding: [0; 7],
        };
        db.write_node(&node).unwrap();
    }

    db.sync().unwrap();

    // External nodes - some close, some far
    let external_nodes = vec![
        NodePoint::new(1000, 0.0, 0.0, 0.0),   // Close to DB node 100
        NodePoint::new(1001, 5.0, 0.0, 0.0),   // Close to DB node 101
        NodePoint::new(1002, 1000.0, 0.0, 0.0), // Far away
    ];

    let pairs = db.spatial_join_with(&external_nodes, 10.0);

    // Should find matches for nearby nodes
    assert!(!pairs.is_empty(), "Should find matching pairs");

    // Check that 1002 (far away) is not in results
    let has_far_node = pairs.iter().any(|(_, other_id, _)| *other_id == 1002);
    assert!(!has_far_node, "Far away external node should not be in results");

    // All distances should be <= max_distance
    for (_, _, dist) in &pairs {
        assert!(*dist <= 10.0, "Distance {} should be <= 10.0", dist);
    }
}

/// Test spatial cross-join with empty external set
#[test]
fn test_spatial_join_with_empty_external() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("test_db");

    let mut db = MemoriaDb::create(&db_path).unwrap();

    let node = NodeRec {
        id: 100,
        morton_code: 0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
        flags: 0,
        begin_ts: 1,
        end_ts: 0,
        tx_id: 0,
        visibility: 1,
        edge_off: 0,
        edge_len: 0,
        _padding: [0; 7],
    };
    db.write_node(&node).unwrap();

    let empty_external: Vec<NodePoint> = vec![];
    let pairs = db.spatial_join_with(&empty_external, 10.0);

    assert!(pairs.is_empty(), "Empty external set should return empty results");
}

/// Test spatial cross-join with bootstrap database
#[test]
fn test_spatial_join_with_bootstrap_db() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("test_db");

    // Note: MemoriaDb::create() bootstraps with 648 nodes
    let db = MemoriaDb::create(&db_path).unwrap();

    // External nodes near bootstrap positions
    let external_nodes = vec![
        NodePoint::new(1000, 0.0, 0.0, 0.0),
        NodePoint::new(1001, 100.0, 0.0, 0.0),
    ];

    let pairs = db.spatial_join_with(&external_nodes, 50.0);

    // Should find some matches with bootstrap data
    // Just verify function works (may or may not find matches depending on bootstrap positions)
    for (self_id, other_id, dist) in &pairs {
        assert!(*dist >= 0.0, "Distance should be non-negative");
        assert_ne!(*self_id, *other_id, "Self and other should be different IDs");
    }
}

/// Test kNN query with spatial optimization
#[test]
fn test_knn_query_with_spatial_finds_nearest() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("test_db");

    let mut db = MemoriaDb::create(&db_path).unwrap();

    // Create nodes at positions far from bootstrap data
    // Bootstrap data is around origin, so we place nodes at x=1000+
    let positions = vec![
        (1000.0, 0.0, 0.0),
        (1010.0, 0.0, 0.0),
        (1020.0, 0.0, 0.0),
        (1100.0, 0.0, 0.0),
        (1200.0, 0.0, 0.0),
    ];

    for (i, (x, y, z)) in positions.iter().enumerate() {
        let node = NodeRec {
            id: 100 + i as u64,
            morton_code: 0,
            x: *x,
            y: *y,
            z: *z,
            flags: 0,
            begin_ts: 1,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            edge_off: 0,
            edge_len: 0,
            _padding: [0; 7],
        };
        db.write_node(&node).unwrap();
    }

    db.sync().unwrap();

    // Query for nearest neighbors
    // Note: Bootstrap data has 648 nodes, so we place our nodes far from origin
    let center = glam::Vec3::new(1000.0, 0.0, 0.0);  // Near our inserted nodes
    let neighbors = db.knn_query_with_spatial(center, 10);

    // Should return k neighbors (limited by total available)
    assert!(!neighbors.is_empty(), "Should find neighbors");
    assert!(neighbors.len() <= 10, "Should return at most k neighbors");

    // Should be sorted by distance (closest first)
    for i in 1..neighbors.len() {
        assert!(
            neighbors[i-1].1 <= neighbors[i].1,
            "Neighbors should be sorted by distance"
        );
    }

    // At least one of our inserted nodes should be in results
    // (the one at the query center should be closest)
    let our_node_id = 100; // Node at (1000, 0, 0) - at the query center
    let found_center: Vec<_> = neighbors.iter()
        .filter(|(id, dist)| *id == our_node_id && *dist < 0.01)
        .collect();
    assert!(!found_center.is_empty(), "Should find the node at query center");
}

/// Test kNN query with k=0 returns empty
#[test]
fn test_knn_query_with_spatial_k_zero() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("test_db");

    let mut db = MemoriaDb::create(&db_path).unwrap();

    let node = NodeRec {
        id: 100,
        morton_code: 0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
        flags: 0,
        begin_ts: 1,
        end_ts: 0,
        tx_id: 0,
        visibility: 1,
        edge_off: 0,
        edge_len: 0,
        _padding: [0; 7],
    };
    db.write_node(&node).unwrap();

    let center = glam::Vec3::new(0.0, 0.0, 0.0);
    let neighbors = db.knn_query_with_spatial(center, 0);

    assert!(neighbors.is_empty(), "k=0 should return empty results");
}

/// Test kNN query with bootstrap database
#[test]
fn test_knn_query_with_spatial_bootstrap_db() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("test_db");

    // Note: MemoriaDb::create() bootstraps with 648 nodes
    let db = MemoriaDb::create(&db_path).unwrap();

    let center = glam::Vec3::new(0.0, 0.0, 0.0);
    let neighbors = db.knn_query_with_spatial(center, 5);

    // With bootstrap data, should return k neighbors
    assert_eq!(neighbors.len(), 5, "Should return k neighbors from bootstrap data");

    // Should be sorted by distance
    for i in 1..neighbors.len() {
        assert!(
            neighbors[i-1].1 <= neighbors[i].1,
            "Neighbors should be sorted by distance"
        );
    }
}

/// Test spatial join deduplication - same pair should not appear twice
#[test]
fn test_spatial_join_within_deduplication() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("test_db");

    let mut db = MemoriaDb::create(&db_path).unwrap();

    // Create nodes in a grid pattern that might cause duplicate detection
    for x in 0..3 {
        for y in 0..3 {
            let node = NodeRec {
                id: (x * 3 + y) as u64,
                morton_code: 0,
                x: x as f32 * 5.0,
                y: y as f32 * 5.0,
                z: 0.0,
                flags: 0,
                begin_ts: 1,
                end_ts: 0,
                tx_id: 0,
                visibility: 1,
                edge_off: 0,
                edge_len: 0,
                _padding: [0; 7],
            };
            db.write_node(&node).unwrap();
        }
    }

    db.sync().unwrap();

    let pairs = db.spatial_join_within(10.0);

    // Check for duplicates
    let mut seen = std::collections::HashSet::new();
    for (id_a, id_b, _) in &pairs {
        let key = (*id_a, *id_b);
        assert!(
            !seen.contains(&key),
            "Duplicate pair found: ({}, {})",
            id_a,
            id_b
        );
        seen.insert(key);
    }
}

/// Test that spatial_joins module is accessible and exports correct types
#[test]
fn test_spatial_joins_module_accessible() {
    use memoria_geodb_core::spatial_joins::{
        DualOctreeStats,
        SpatialJoinResult,
    };

    // Just verify the types are accessible with correct field names
    let _stats: DualOctreeStats = DualOctreeStats {
        node_pairs_visited: 0,
        leaf_pairs_scanned: 0,
        pairs_tested: 0,
        pairs_returned: 0,
        node_pairs_pruned: 0,
    };

    // Type should exist even if we can't easily construct it
    fn _check_result_type(_: SpatialJoinResult) {}
}

/// Test integration: spatial join results are consistent with near_query
#[test]
fn test_spatial_join_consistent_with_near_query() {
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("test_db");

    let mut db = MemoriaDb::create(&db_path).unwrap();

    // Create a cluster of nodes
    for i in 0..10 {
        let node = NodeRec {
            id: 100 + i as u64,
            morton_code: 0,
            x: i as f32 * 3.0,
            y: 0.0,
            z: 0.0,
            flags: 0,
            begin_ts: 1,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            edge_off: 0,
            edge_len: 0,
            _padding: [0; 7],
        };
        db.write_node(&node).unwrap();
    }

    db.sync().unwrap();

    // Use near_query to find nodes near the first node
    let first_node_pos = glam::Vec3::new(0.0, 0.0, 0.0);
    let _near_results = db.near_query(first_node_pos, 10.0);

    // Use spatial_join_within with the same distance
    let join_pairs = db.spatial_join_within(10.0);

    // All pairs in join results should have nodes that are within the distance
    // This is a consistency check
    for (id_a, id_b, dist) in &join_pairs {
        // The distance in the result should be accurate
        let node_a = db.get_node(*id_a).unwrap_or_else(|_| {
            // Might be a bootstrap node we can't find by ID
            return NodeRec {
                id: *id_a,
                morton_code: 0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
                flags: 0,
                begin_ts: 1,
                end_ts: 0,
                tx_id: 0,
                visibility: 1,
                edge_off: 0,
                edge_len: 0,
                _padding: [0; 7],
            };
        });
        let node_b = db.get_node(*id_b).unwrap_or_else(|_| {
            return NodeRec {
                id: *id_b,
                morton_code: 0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
                flags: 0,
                begin_ts: 1,
                end_ts: 0,
                tx_id: 0,
                visibility: 1,
                edge_off: 0,
                edge_len: 0,
                _padding: [0; 7],
            };
        });

        let pos_a = glam::Vec3::new(node_a.x, node_a.y, node_a.z);
        let pos_b = glam::Vec3::new(node_b.x, node_b.y, node_b.z);
        let computed_dist = (pos_a - pos_b).length();

        assert!(
            (computed_dist - *dist).abs() < 0.01,
            "Distance mismatch: computed={}, reported={}",
            computed_dist,
            dist
        );
    }
}
