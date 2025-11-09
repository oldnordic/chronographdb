//! Basic temporal query tests for Phase B Month 1
//!
//! RED phase: Simple tests to validate temporal filtering logic works correctly.
//! GREEN phase: Optimize with LSTS slicing + sequential replay.

use geographdb_prototype::engine::TemporalQueryEngine;
use geographdb_prototype::storage::data_structures::VERSION_COMMITTED;
use geographdb_prototype::build_store;

#[test]
fn test_temporal_filtering_by_timestamp() -> anyhow::Result<()> {
    // Setup: Create store with nodes at different timestamps
    std::env::set_var("GEODB_BASE_PATH", "./data/test_temporal_basic");
    std::env::set_var("GEODB_RESET", "1");

    let store = build_store()?; // Creates nodes with IDs 1-8

    // Test 1: Query node 1 in range [0, 100) - should find the original node 1
    let results = store.query_range(1, 0, 100)?;
    assert!(results.len() >= 1, "Should find at least original node 1");
    println!("✓ Test 1: Found {} versions of entity 1", results.len());

    // Test 2: Verify MVCC visibility filtering - all results should be committed
    assert!(
        !results
            .iter()
            .any(|v| v.visibility != VERSION_COMMITTED),
        "All results should be VERSION_COMMITTED"
    );
    println!("✓ Test 2: MVCC visibility filtering works");

    // Test 3: Query empty range - should return no results
    let empty_results = store.query_range(1, 1000, 2000)?;
    assert_eq!(
        empty_results.len(),
        0,
        "Should find no results in empty time range [1000, 2000)"
    );
    println!("✓ Test 3: Empty range returns no results");

    // Test 4: Verify ordering (results sorted by begin_ts)
    let all_results = store.query_range(1, 0, 100)?;
    for i in 1..all_results.len() {
        assert!(
            all_results[i - 1].begin_ts <= all_results[i].begin_ts,
            "Results should be sorted by begin_ts"
        );
    }
    println!("✓ Test 4: Results correctly sorted by begin_ts");

    Ok(())
}

#[test]
fn test_empty_temporal_range() -> anyhow::Result<()> {
    std::env::set_var("GEODB_BASE_PATH", "./data/test_temporal_empty");
    std::env::set_var("GEODB_RESET", "1");

    let store = build_store()?;

    // Query a time range with no matching nodes
    let results = store.query_range(1, 1000, 2000)?;

    // Original node 1 has begin_ts from build_store (likely < 1000)
    assert_eq!(
        results.len(),
        0,
        "Should find no results in empty time range"
    );

    println!("✓ Empty range query returns empty results");
    Ok(())
}
