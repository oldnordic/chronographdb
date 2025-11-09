//! Property-based tests for Temporal Query Engine (Phase B Month 1)
//!
//! Validates three core properties:
//! 1. **Ordering**: Results sorted by non-decreasing begin_ts
//! 2. **Completeness**: Every committed version in [start, end) appears exactly once
//! 3. **Consistency**: Adjacent intervals can be merged to reconstruct timeline

use geographdb_prototype::engine::{EntityVersion, TemporalQueryEngine};
use geographdb_prototype::storage::data_structures::{
    NodeRec, VERSION_COMMITTED, VERSION_UNCOMMITTED,
};
use geographdb_prototype::{build_store, Store};
use glam::Vec3;

/// Helper: Create a store with multiple temporal versions of the same entity
fn setup_temporal_store() -> anyhow::Result<Store> {
    // Use isolated test directory
    std::env::set_var("GEODB_BASE_PATH", "./data/test_temporal_query_properties");
    std::env::set_var("GEODB_RESET", "1");

    let mut store = build_store()?;

    // Create entity with ID 8 (after the 8 nodes created by build_store: IDs 0-7)
    // Use sequential ID so it's within node_count range
    let entity_id = 8;
    let versions_data = vec![
        (10u64, VERSION_COMMITTED, (1.0, 1.0, 1.0)), // Version 1: ts=10
        (20u64, VERSION_COMMITTED, (2.0, 2.0, 2.0)), // Version 2: ts=20
        (30u64, VERSION_COMMITTED, (3.0, 3.0, 3.0)), // Version 3: ts=30
        (40u64, VERSION_COMMITTED, (4.0, 4.0, 4.0)), // Version 4: ts=40
        (50u64, VERSION_COMMITTED, (5.0, 5.0, 5.0)), // Version 5: ts=50
    ];

    for (begin_ts, visibility, (x, y, z)) in versions_data {
        let mut node = NodeRec {
            id: entity_id, // All same entity_id
            morton_code: 0,
            x,
            y,
            z,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts,
            end_ts: 0,       // Current version
            tx_id: begin_ts, // Use timestamp as tx_id
            visibility,
            _padding: [0; 7],
        };

        // Manually write versions to storage (bypassing normal append which auto-assigns IDs)
        store.write_node_raw(&node)?;
    }

    Ok(store)
}

// ========== PROPERTY 1: ORDERING ==========

#[test]
fn property_ordering_results_sorted_by_timestamp() -> anyhow::Result<()> {
    let store = setup_temporal_store()?;

    // Query full range [0, 100)
    let results = store.query_range(8, 0, 100)?;

    // Check that results are sorted by begin_ts
    for i in 1..results.len() {
        assert!(
            results[i - 1].begin_ts <= results[i].begin_ts,
            "Ordering violated: results[{}].begin_ts ({}) > results[{}].begin_ts ({})",
            i - 1,
            results[i - 1].begin_ts,
            i,
            results[i].begin_ts
        );
    }

    println!(
        "✓ Property 1 (Ordering): {} versions correctly sorted",
        results.len()
    );
    Ok(())
}

#[test]
fn property_ordering_partial_range() -> anyhow::Result<()> {
    let store = setup_temporal_store()?;

    // Query partial range [15, 45) - should get versions at ts=20, 30, 40
    let results = store.query_range(8, 15, 45)?;

    // Verify ordering
    for i in 1..results.len() {
        assert!(results[i - 1].begin_ts <= results[i].begin_ts);
    }

    println!(
        "✓ Property 1 (Ordering - Partial): {} versions sorted",
        results.len()
    );
    Ok(())
}

// ========== PROPERTY 2: COMPLETENESS ==========

#[test]
fn property_completeness_all_versions_appear_once() -> anyhow::Result<()> {
    let store = setup_temporal_store()?;

    // Query full range [0, 100)
    let results = store.query_range(8, 0, 100)?;

    // Expected: 5 committed versions (ts = 10, 20, 30, 40, 50)
    assert_eq!(
        results.len(),
        5,
        "Expected 5 versions, got {}",
        results.len()
    );

    // Check that each expected timestamp appears exactly once
    let expected_timestamps = vec![10u64, 20, 30, 40, 50];
    for expected_ts in expected_timestamps {
        let count = results.iter().filter(|v| v.begin_ts == expected_ts).count();
        assert_eq!(
            count, 1,
            "Timestamp {} appears {} times (expected 1)",
            expected_ts, count
        );
    }

    println!("✓ Property 2 (Completeness): All 5 versions appear exactly once");
    Ok(())
}

#[test]
fn property_completeness_partial_range() -> anyhow::Result<()> {
    let store = setup_temporal_store()?;

    // Query [15, 45) - should get versions at ts=20, 30, 40 (3 versions)
    let results = store.query_range(8, 15, 45)?;

    assert_eq!(
        results.len(),
        3,
        "Expected 3 versions in [15, 45), got {}",
        results.len()
    );

    // Check timestamps
    let expected = vec![20u64, 30, 40];
    for ts in expected {
        assert!(
            results.iter().any(|v| v.begin_ts == ts),
            "Missing version with ts={}",
            ts
        );
    }

    println!("✓ Property 2 (Completeness - Partial): 3 versions in range");
    Ok(())
}

#[test]
fn property_completeness_excludes_uncommitted() -> anyhow::Result<()> {
    // Create store with mix of committed/uncommitted versions
    std::env::set_var("GEODB_BASE_PATH", "./data/test_temporal_uncommitted");
    std::env::set_var("GEODB_RESET", "1");

    let mut store = build_store()?;
    let entity_id = 9; // Sequential ID after the 8 nodes from build_store()

    // Add committed and uncommitted versions
    let versions = vec![
        (10u64, VERSION_COMMITTED),   // Should appear
        (20u64, VERSION_UNCOMMITTED), // Should NOT appear
        (30u64, VERSION_COMMITTED),   // Should appear
    ];

    for (begin_ts, visibility) in versions {
        let node = NodeRec {
            id: entity_id,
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

    // Query full range
    let results = store.query_range(entity_id, 0, 100)?;

    // Should only see 2 committed versions (ts=10, 30)
    assert_eq!(
        results.len(),
        2,
        "Expected 2 committed versions, got {}",
        results.len()
    );

    let timestamps: Vec<u64> = results.iter().map(|v| v.begin_ts).collect();
    assert_eq!(timestamps, vec![10, 30]);

    println!("✓ Property 2 (Completeness): Uncommitted versions excluded");
    Ok(())
}

// ========== PROPERTY 3: CONSISTENCY ==========

#[test]
fn property_consistency_adjacent_ranges_merge() -> anyhow::Result<()> {
    let store = setup_temporal_store()?;

    // Query two adjacent ranges: [0, 30) and [30, 100)
    let range1 = store.query_range(8, 0, 30)?; // ts=10, 20
    let range2 = store.query_range(8, 30, 100)?; // ts=30, 40, 50

    // Merge results
    let mut merged = range1.clone();
    merged.extend(range2.clone());

    // Query full range [0, 100)
    let full = store.query_range(8, 0, 100)?;

    // Merged should equal full query
    assert_eq!(
        merged.len(),
        full.len(),
        "Merged length {} != full length {}",
        merged.len(),
        full.len()
    );

    // Check that all timestamps match
    let merged_ts: Vec<u64> = merged.iter().map(|v| v.begin_ts).collect();
    let full_ts: Vec<u64> = full.iter().map(|v| v.begin_ts).collect();
    assert_eq!(merged_ts, full_ts);

    println!("✓ Property 3 (Consistency): Adjacent ranges [0,30) + [30,100) = [0,100)");
    Ok(())
}

#[test]
fn property_consistency_three_way_merge() -> anyhow::Result<()> {
    let store = setup_temporal_store()?;

    // Query three adjacent ranges
    let r1 = store.query_range(8, 0, 20)?; // ts=10
    let r2 = store.query_range(8, 20, 40)?; // ts=20, 30
    let r3 = store.query_range(8, 40, 100)?; // ts=40, 50

    // Merge
    let mut merged = r1.clone();
    merged.extend(r2.clone());
    merged.extend(r3.clone());

    // Full query
    let full = store.query_range(8, 0, 100)?;

    // Verify equivalence
    assert_eq!(merged.len(), full.len());

    let merged_ts: Vec<u64> = merged.iter().map(|v| v.begin_ts).collect();
    let full_ts: Vec<u64> = full.iter().map(|v| v.begin_ts).collect();
    assert_eq!(merged_ts, full_ts);

    println!("✓ Property 3 (Consistency): Three-way merge [0,20) + [20,40) + [40,100) = [0,100)");
    Ok(())
}

#[test]
fn property_consistency_half_open_interval_boundary() -> anyhow::Result<()> {
    let store = setup_temporal_store()?;

    // Test half-open interval semantics: [20, 30) should include ts=20 but exclude ts=30
    let results = store.query_range(8, 20, 30)?;

    assert_eq!(
        results.len(),
        1,
        "Expected 1 version in [20, 30), got {}",
        results.len()
    );

    assert_eq!(results[0].begin_ts, 20, "Should include ts=20");

    // Verify ts=30 is NOT included
    assert!(
        !results.iter().any(|v| v.begin_ts == 30),
        "Half-open interval should exclude end boundary (ts=30)"
    );

    println!("✓ Property 3 (Consistency): Half-open interval [20, 30) correctly excludes ts=30");
    Ok(())
}

// ========== INTEGRATION TEST ==========

#[test]
fn integration_test_all_properties_together() -> anyhow::Result<()> {
    let store = setup_temporal_store()?;

    // Query range [5, 55)
    let results = store.query_range(8, 5, 55)?;

    // PROPERTY 1: Ordering
    for i in 1..results.len() {
        assert!(results[i - 1].begin_ts <= results[i].begin_ts);
    }

    // PROPERTY 2: Completeness (all versions ts=10,20,30,40,50 should appear)
    assert_eq!(results.len(), 5);
    for ts in vec![10, 20, 30, 40, 50] {
        assert!(results.iter().any(|v| v.begin_ts == ts));
    }

    // PROPERTY 3: Consistency (split and merge)
    let left = store.query_range(8, 5, 30)?;
    let right = store.query_range(8, 30, 55)?;
    let mut merged = left.clone();
    merged.extend(right);

    assert_eq!(merged.len(), results.len());

    println!("✓ Integration Test: All 3 properties validated together");
    Ok(())
}
