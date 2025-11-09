//! Basic temporal query tests for Phase B Month 1
//!
//! RED phase: Simple tests to validate temporal filtering logic works correctly.
//! GREEN phase: Optimize with LSTS slicing + sequential replay.

use geographdb_prototype::engine::TemporalQueryEngine;
use geographdb_prototype::storage::data_structures::{
    NodeRec, VERSION_COMMITTED, VERSION_UNCOMMITTED,
};
use geographdb_prototype::{build_store, Store};

#[test]
fn test_temporal_filtering_by_timestamp() -> anyhow::Result<()> {
    // Setup: Create store with nodes at different timestamps
    std::env::set_var("GEODB_BASE_PATH", "./data/test_temporal_basic");
    std::env::set_var("GEODB_RESET", "1");

    let mut store = build_store()?; // Creates nodes 0-7

    // Create nodes 8-12 with different begin_ts values
    // All have entity_id = 0 (reusing existing entity for test simplicity)
    let test_nodes = vec![
        (8u64, 10u64, VERSION_COMMITTED),    // Node 8: ts=10
        (9u64, 20u64, VERSION_COMMITTED),    // Node 9: ts=20
        (10u64, 30u64, VERSION_COMMITTED),   // Node 10: ts=30
        (11u64, 40u64, VERSION_UNCOMMITTED), // Node 11: ts=40 (uncommitted - should be filtered)
        (12u64, 50u64, VERSION_COMMITTED),   // Node 12: ts=50
    ];

    for (id, begin_ts, visibility) in test_nodes {
        let node = NodeRec {
            id,
            morton_code: 0,
            x: 1.0,
            y: 1.0,
            z: 1.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts,
            end_ts: 0,
            tx_id: begin_ts,
            visibility,
            _padding: [0; 7],
        };
        store.write_node_raw(&node)?;
    }

    // Test 1: Query node 0 in range [0, 100) - should find the original node 0
    let results = store.query_range(0, 0, 100)?;
    assert!(results.len() >= 1, "Should find at least original node 0");
    println!("✓ Test 1: Found {} versions of entity 0", results.len());

    // Test 2: Query nodes with begin_ts in specific range via temporal_spatial (using full bbox)
    use geographdb_prototype::spatial::octree::BoundingBox;
    use glam::Vec3;

    let full_bbox = BoundingBox {
        min: Vec3::new(-100.0, -100.0, -100.0),
        max: Vec3::new(100.0, 100.0, 100.0),
    };

    // Query time range [15, 45) - should get nodes with ts=20, 30 (not 10, not 40 uncommitted, not 50)
    let spatial_results = store.query_temporal_spatial(&full_bbox, (15, 45))?;

    // Filter to just nodes 9 and 10 (the test nodes in range)
    let test_results: Vec<_> = spatial_results
        .iter()
        .filter(|v| v.id >= 8 && v.id <= 12)
        .collect();

    assert_eq!(
        test_results.len(),
        2,
        "Should find 2 committed versions in [15, 45)"
    );
    assert!(
        test_results.iter().any(|v| v.begin_ts == 20),
        "Should include ts=20"
    );
    assert!(
        test_results.iter().any(|v| v.begin_ts == 30),
        "Should include ts=30"
    );
    assert!(
        !test_results.iter().any(|v| v.begin_ts == 40),
        "Should exclude ts=40 (uncommitted)"
    );

    println!(
        "✓ Test 2: Temporal-spatial query correctly filtered {} nodes",
        test_results.len()
    );

    // Test 3: Verify MVCC visibility filtering
    assert!(
        !test_results
            .iter()
            .any(|v| v.visibility != VERSION_COMMITTED),
        "All results should be VERSION_COMMITTED"
    );
    println!("✓ Test 3: MVCC visibility filtering works");

    // Test 4: Verify half-open interval semantics
    let edge_results = store.query_temporal_spatial(&full_bbox, (20, 30))?;
    let edge_test: Vec<_> = edge_results
        .iter()
        .filter(|v| v.id >= 8 && v.id <= 12)
        .collect();

    assert!(
        edge_test.iter().any(|v| v.begin_ts == 20),
        "Should include start boundary ts=20"
    );
    assert!(
        !edge_test.iter().any(|v| v.begin_ts == 30),
        "Should exclude end boundary ts=30"
    );
    println!("✓ Test 4: Half-open interval [20, 30) works correctly");

    // Test 5: Verify ordering (results sorted by begin_ts)
    let all_results = store.query_temporal_spatial(&full_bbox, (0, 100))?;
    for i in 1..all_results.len() {
        assert!(
            all_results[i - 1].begin_ts <= all_results[i].begin_ts,
            "Results should be sorted by begin_ts"
        );
    }
    println!("✓ Test 5: Results correctly sorted by begin_ts");

    Ok(())
}

#[test]
fn test_empty_temporal_range() -> anyhow::Result<()> {
    std::env::set_var("GEODB_BASE_PATH", "./data/test_temporal_empty");
    std::env::set_var("GEODB_RESET", "1");

    let store = build_store()?;

    // Query a time range with no matching nodes
    let results = store.query_range(0, 1000, 2000)?;

    // Original node 0 has begin_ts from build_store (likely < 1000)
    assert_eq!(
        results.len(),
        0,
        "Should find no results in empty time range"
    );

    println!("✓ Empty range query returns empty results");
    Ok(())
}
