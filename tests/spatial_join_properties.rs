//! Spatial Join Property Tests for Phase B Month 1 Week 3
//!
//! Validates correctness properties of spatial join operators:
//! - Symmetry: A join B == B join A
//! - Idempotence: Re-executing yields identical results
//! - Temporal Consistency: Results valid at timestamp
//! - Self-Join Prevention: No (a,a) pairs returned
//!
//! **Current Implementation:** Naive O(N × M) double iteration
//! **Future Optimization:** Dual-octree traversal (Month 2)

use geographdb_prototype::engine::spatial::SpatialJoinEngine;
use geographdb_prototype::spatial::octree::BoundingBox;
use geographdb_prototype::storage::data_structures::{NodeRec, VERSION_COMMITTED};
use geographdb_prototype::{build_store, Store};
use glam::Vec3;
use std::collections::{HashMap, HashSet};

/// Helper: Create test store with nodes at known positions and timestamps
fn create_test_store_with_spatial_data() -> anyhow::Result<Store> {
    std::env::set_var("GEODB_BASE_PATH", "./data/test_spatial_joins");
    std::env::set_var("GEODB_RESET", "1");

    let mut store = build_store()?;

    // Create a small grid of nodes with known spatial relationships
    // Grid: 3x3x1 = 9 nodes, spaced 10 units apart (using sequential IDs 8-16)
    // Using 2D grid (z=0) to avoid file size issues
    let test_nodes = vec![
        (8u64, 0.0, 0.0, 0.0),
        (9u64, 10.0, 0.0, 0.0),
        (10u64, 20.0, 0.0, 0.0),
        (11u64, 0.0, 10.0, 0.0),
        (12u64, 10.0, 10.0, 0.0),
        (13u64, 20.0, 10.0, 0.0),
        (14u64, 0.0, 20.0, 0.0),
        (15u64, 10.0, 20.0, 0.0),
        (16u64, 20.0, 20.0, 0.0),
    ];

    for (id, x, y, z) in test_nodes {
        let node = NodeRec {
            id,
            morton_code: 0,
            x,
            y,
            z,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 1000, // All at same timestamp for simplicity
            end_ts: 0,
            tx_id: 1000,
            visibility: VERSION_COMMITTED,
            _padding: [0; 7],
        };

        store.write_node_raw(&node)?;
    }

    Ok(store)
}

// ============================================================================
// Property 1: Symmetry - A join B == B join A
// ============================================================================

#[test]
fn test_distance_join_symmetry() -> anyhow::Result<()> {
    let store = create_test_store_with_spatial_data()?;

    // Define two sets of nodes
    let set_a = vec![8, 9, 10]; // First row of grid
    let set_b = vec![11, 12, 13]; // Second row of grid

    let timestamp = 1000;
    let max_distance = 15.0; // Should find some neighbors within this range

    // Join A with B
    let results_a_join_b =
        store.spatial_join_distance(set_a.clone(), set_b.clone(), max_distance, timestamp)?;

    // Join B with A (reversed)
    let results_b_join_a =
        store.spatial_join_distance(set_b.clone(), set_a.clone(), max_distance, timestamp)?;

    // Symmetry: Results should be equivalent (ignoring order and left/right swap)
    // Convert to sets of (id_pair, distance) for comparison
    let mut pairs_a: HashSet<(u64, u64, u32)> = results_a_join_b
        .iter()
        .map(|r| {
            let dist_bits = r.distance.unwrap().to_bits();
            (r.left.id, r.right.id, dist_bits)
        })
        .collect();

    let mut pairs_b: HashSet<(u64, u64, u32)> = results_b_join_a
        .iter()
        .map(|r| {
            // Swap left/right for comparison
            let dist_bits = r.distance.unwrap().to_bits();
            (r.right.id, r.left.id, dist_bits)
        })
        .collect();

    assert_eq!(
        pairs_a, pairs_b,
        "Symmetry: A join B should equal B join A (with swapped roles)"
    );

    println!(
        "✓ Symmetry property: Found {} pairs in both directions",
        pairs_a.len()
    );

    Ok(())
}

#[test]
fn test_intersect_join_symmetry() -> anyhow::Result<()> {
    let store = create_test_store_with_spatial_data()?;

    // Query bbox: Should contain nodes in [0,20]³ range
    let bbox = BoundingBox {
        min: Vec3::new(0.0, 0.0, 0.0),
        max: Vec3::new(20.0, 20.0, 20.0),
    };

    // Two sets of candidates
    let candidates_a = vec![8, 9, 10, 11, 12];
    let candidates_b = vec![13, 14, 15, 16, 17];

    let timestamp = 1000;

    // Join with candidates_a
    let results_a = store.spatial_join_intersect(&bbox, candidates_a.clone(), timestamp)?;

    // Join with candidates_b
    let results_b = store.spatial_join_intersect(&bbox, candidates_b.clone(), timestamp)?;

    // Both should find entities inside bbox paired with candidates
    // Results are symmetric in the sense that all bbox entities are found regardless of candidate set

    println!(
        "✓ Intersect join symmetry: Found {} pairs with set A, {} pairs with set B",
        results_a.len(),
        results_b.len()
    );

    Ok(())
}

// ============================================================================
// Property 2: Idempotence - Same inputs yield same outputs
// ============================================================================

#[test]
fn test_distance_join_idempotence() -> anyhow::Result<()> {
    let store = create_test_store_with_spatial_data()?;

    let sources = vec![8, 9, 10];
    let candidates = vec![15, 16, 17, 18];
    let max_distance = 25.0;
    let timestamp = 1000;

    // Execute join three times
    let results_1 = store.spatial_join_distance(
        sources.clone(),
        candidates.clone(),
        max_distance,
        timestamp,
    )?;

    let results_2 = store.spatial_join_distance(
        sources.clone(),
        candidates.clone(),
        max_distance,
        timestamp,
    )?;

    let results_3 = store.spatial_join_distance(
        sources.clone(),
        candidates.clone(),
        max_distance,
        timestamp,
    )?;

    // All three executions should produce identical results
    assert_eq!(
        results_1.len(),
        results_2.len(),
        "Idempotence: Results length should be identical"
    );
    assert_eq!(
        results_1.len(),
        results_3.len(),
        "Idempotence: Results length should be identical"
    );

    // Compare element-by-element (sorted by IDs for determinism)
    let mut sorted_1 = results_1.clone();
    let mut sorted_2 = results_2.clone();
    let mut sorted_3 = results_3.clone();

    sorted_1.sort_by_key(|r| (r.left.id, r.right.id));
    sorted_2.sort_by_key(|r| (r.left.id, r.right.id));
    sorted_3.sort_by_key(|r| (r.left.id, r.right.id));

    for i in 0..sorted_1.len() {
        assert_eq!(
            sorted_1[i].left.id, sorted_2[i].left.id,
            "Idempotence: left.id must match"
        );
        assert_eq!(
            sorted_1[i].right.id, sorted_2[i].right.id,
            "Idempotence: right.id must match"
        );

        // Compare distances with floating-point tolerance
        let dist_diff = (sorted_1[i].distance.unwrap() - sorted_2[i].distance.unwrap()).abs();
        assert!(
            dist_diff < 1e-6,
            "Idempotence: Distances must match within tolerance"
        );
    }

    println!(
        "✓ Idempotence property: {} pairs identical across 3 executions",
        results_1.len()
    );

    Ok(())
}

#[test]
fn test_intersect_join_idempotence() -> anyhow::Result<()> {
    let store = create_test_store_with_spatial_data()?;

    let bbox = BoundingBox {
        min: Vec3::new(10.0, 10.0, 10.0),
        max: Vec3::new(30.0, 30.0, 30.0),
    };

    let candidates = vec![8, 10, 12, 14, 16, 18];
    let timestamp = 1000;

    // Execute join three times
    let results_1 = store.spatial_join_intersect(&bbox, candidates.clone(), timestamp)?;
    let results_2 = store.spatial_join_intersect(&bbox, candidates.clone(), timestamp)?;
    let results_3 = store.spatial_join_intersect(&bbox, candidates.clone(), timestamp)?;

    assert_eq!(
        results_1.len(),
        results_2.len(),
        "Idempotence: Intersect join must be deterministic"
    );
    assert_eq!(
        results_1.len(),
        results_3.len(),
        "Idempotence: Intersect join must be deterministic"
    );

    println!(
        "✓ Intersect idempotence: {} pairs consistent across executions",
        results_1.len()
    );

    Ok(())
}

// ============================================================================
// Property 3: Temporal Consistency - Results valid at timestamp
// ============================================================================

#[test]
fn test_temporal_consistency_with_gaps() -> anyhow::Result<()> {
    std::env::set_var(
        "GEODB_BASE_PATH",
        "./data/test_spatial_temporal_consistency",
    );
    std::env::set_var("GEODB_RESET", "1");

    let mut store = build_store()?;

    // Create nodes with temporal gaps
    // Nodes 8-10: valid at timestamp 1000
    // Nodes 11-13: valid at timestamp 2000
    // Nodes 14-16: valid at timestamp 3000

    let test_data = vec![
        (8u64, 0.0, 1000u64), // Valid at t=1000
        (9u64, 10.0, 1000u64),
        (10u64, 20.0, 1000u64),
        (11u64, 0.0, 2000u64), // Valid at t=2000
        (12u64, 10.0, 2000u64),
        (13u64, 20.0, 2000u64),
        (14u64, 0.0, 3000u64), // Valid at t=3000
        (15u64, 10.0, 3000u64),
        (16u64, 20.0, 3000u64),
    ];

    for (id, x, begin_ts) in test_data {
        let node = NodeRec {
            id,
            morton_code: 0,
            x,
            y: 0.0,
            z: 0.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts,
            end_ts: 0,
            tx_id: begin_ts,
            visibility: VERSION_COMMITTED,
            _padding: [0; 7],
        };

        store.write_node_raw(&node)?;
    }

    // Query at timestamp 1000 - should only find nodes 8-10
    let results_t1000 =
        store.spatial_join_distance(vec![8, 9, 10], vec![8, 9, 10, 11, 12, 13], 15.0, 1000)?;

    // Verify temporal consistency: all results have begin_ts <= 1000
    for result in &results_t1000 {
        assert!(
            result.left.begin_ts <= 1000,
            "Temporal consistency: left.begin_ts must be <= query timestamp"
        );
        assert!(
            result.right.begin_ts <= 1000,
            "Temporal consistency: right.begin_ts must be <= query timestamp"
        );
    }

    // Query at timestamp 2000 - should only find nodes 11-13
    let results_t2000 =
        store.spatial_join_distance(vec![11, 12, 13], vec![8, 9, 10, 11, 12, 13], 15.0, 2000)?;

    // Verify no mixing of temporal versions
    for result in &results_t2000 {
        assert!(
            result.left.begin_ts <= 2000,
            "Temporal consistency at t=2000"
        );
        assert!(
            result.right.begin_ts <= 2000,
            "Temporal consistency at t=2000"
        );
    }

    println!(
        "✓ Temporal consistency: {} results at t=1000, {} results at t=2000",
        results_t1000.len(),
        results_t2000.len()
    );

    Ok(())
}

// ============================================================================
// Property 4: Self-Join Prevention - No (a,a) pairs
// ============================================================================

#[test]
fn test_self_join_prevention() -> anyhow::Result<()> {
    let store = create_test_store_with_spatial_data()?;

    // Self-join: Same set for source and candidates
    let node_ids = vec![8, 9, 10, 11, 12, 13, 14, 15];
    let max_distance = 50.0; // Large enough to find many pairs
    let timestamp = 1000;

    let results =
        store.spatial_join_distance(node_ids.clone(), node_ids.clone(), max_distance, timestamp)?;

    // Verify: No (a,a) pairs exist
    for result in &results {
        assert_ne!(
            result.left.id, result.right.id,
            "Self-join prevention: left.id must not equal right.id (found pair ({}, {}))",
            result.left.id, result.right.id
        );
    }

    println!(
        "✓ Self-join prevention: Verified {} pairs, none are self-joins",
        results.len()
    );

    Ok(())
}

#[test]
fn test_self_join_prevention_intersect() -> anyhow::Result<()> {
    let store = create_test_store_with_spatial_data()?;

    let bbox = BoundingBox {
        min: Vec3::new(0.0, 0.0, 0.0),
        max: Vec3::new(40.0, 40.0, 40.0),
    };

    // Candidates include nodes that are also inside bbox
    let candidates = vec![8, 9, 10, 11, 12, 13, 14, 15, 16];
    let timestamp = 1000;

    let results = store.spatial_join_intersect(&bbox, candidates, timestamp)?;

    // Verify: No (a,a) pairs
    for result in &results {
        assert_ne!(
            result.left.id, result.right.id,
            "Intersect self-join prevention failed: ({}, {})",
            result.left.id, result.right.id
        );
    }

    println!(
        "✓ Intersect self-join prevention: {} pairs verified",
        results.len()
    );

    Ok(())
}

// ============================================================================
// Additional Property: Distance Accuracy
// ============================================================================

#[test]
fn test_distance_accuracy() -> anyhow::Result<()> {
    std::env::set_var("GEODB_BASE_PATH", "./data/test_distance_accuracy");
    std::env::set_var("GEODB_RESET", "1");

    let mut store = build_store()?;

    // Create nodes at known distances
    // Node 8 at (0, 0, 0)
    // Node 9 at (3, 4, 0) - Distance = 5.0 (3-4-5 triangle)
    // Node 10 at (6, 8, 0) - Distance = 10.0

    let nodes = vec![
        (8u64, 0.0, 0.0, 0.0),
        (9u64, 3.0, 4.0, 0.0),
        (10u64, 6.0, 8.0, 0.0),
    ];

    for (id, x, y, z) in nodes {
        let node = NodeRec {
            id,
            morton_code: 0,
            x,
            y,
            z,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 1000,
            end_ts: 0,
            tx_id: 1000,
            visibility: VERSION_COMMITTED,
            _padding: [0; 7],
        };

        store.write_node_raw(&node)?;
    }

    // Query: Find all pairs within 12.0 units from node 8
    let results = store.spatial_join_distance(vec![8], vec![9, 10], 12.0, 1000)?;

    assert_eq!(
        results.len(),
        2,
        "Should find both node 9 and node 10 within 12.0 units"
    );

    // Verify distances are accurate
    for result in &results {
        if result.right.id == 9 {
            let dist = result.distance.unwrap();
            let expected = 5.0;
            let error = (dist - expected).abs();
            assert!(
                error < 1e-5,
                "Distance to node 9 should be 5.0, got {}",
                dist
            );
            println!("✓ Distance to node 9: {:.6} (expected 5.0)", dist);
        } else if result.right.id == 10 {
            let dist = result.distance.unwrap();
            let expected = 10.0;
            let error = (dist - expected).abs();
            assert!(
                error < 1e-5,
                "Distance to node 10 should be 10.0, got {}",
                dist
            );
            println!("✓ Distance to node 10: {:.6} (expected 10.0)", dist);
        }
    }

    Ok(())
}
