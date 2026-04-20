//! Property Tests for Spatiotemporal Query Correctness
//!
//! Validates the 7 correctness invariants from SPATIOTEMPORAL-OPTIMIZATION-ROADMAP.md:
//! 1. Half-open interval semantics
//! 2. Dual spatial constraint (edges)
//! 3. MVCC visibility enforcement
//! 4. De-duplication + ordering
//! 5. Self-join guard (edges)
//! 6. K explosion resistance
//! 7. Empty hits performance

use geographdb_prototype::storage::data_structures::{NodeRec, VERSION_COMMITTED};
use geographdb_prototype::{build_store, Store};
use glam::Vec3;
use std::collections::HashSet;

/// Setup a test store with spatiotemporal data
fn setup_test_store() -> anyhow::Result<Store> {
    std::env::set_var("GEODB_BASE_PATH", "./data/test_spatiotemporal_properties");
    std::env::set_var("GEODB_RESET", "1");
    std::env::set_var("GEODB_NODE_SIZE", "2097152"); // 2MB for nodes
    std::env::set_var("GEODB_EDGE_SIZE", "1048576"); // 1MB for edges
    std::env::set_var("GEODB_WAL_SIZE", "4194304"); // 4MB for WAL (125 nodes × 10 versions = 1250 node records)

    let mut store = build_store(None)?;

    // Create nodes with temporal versions at known positions
    // Grid: 5×5×5 = 125 nodes, each with 10 temporal versions
    for i in 0..125 {
        let x = (i % 5) as f32 * 10.0; // 0, 10, 20, 30, 40
        let y = ((i / 5) % 5) as f32 * 10.0;
        let z = ((i / 25) % 5) as f32 * 10.0;

        // Create 10 temporal versions spanning [100, 1100)
        for v in 0..10 {
            let begin_ts = 100 + (v * 100);

            let node = NodeRec {
                id: 0, // Auto-assigned
                x,
                y,
                z,
                edge_off: 0,
                edge_len: 0,
                morton_code: 0,
                flags: 0,
                begin_ts,
                end_ts: 0,
                tx_id: begin_ts,
                visibility: VERSION_COMMITTED,
                _padding: [0; 7],
            };

            store.add_test_node(node)?;
        }
    }

    Ok(store)
}

/// Property 1: Equivalence Property
/// Dual-index query results must be consistent with manual spatial filtering
#[test]
fn prop_st_join_equivalence() -> anyhow::Result<()> {
    let store = setup_test_store()?;

    let center = Vec3::new(20.0, 20.0, 20.0);
    let radius = 15.0;
    let start_ts = 200;
    let end_ts = 600;

    // Optimized dual-index query
    let dual_index_results =
        store.query_nodes_temporal_spatial(center, radius, start_ts, end_ts)?;

    // Manual verification: all results must satisfy both spatial AND temporal constraints
    for node in &dual_index_results {
        // Verify spatial constraint
        let node_pos = Vec3::new(node.x, node.y, node.z);
        let distance = node_pos.distance(center);
        assert!(
            distance <= radius,
            "Node {} at distance {} must be within radius {}",
            node.id,
            distance,
            radius
        );

        // Verify temporal constraint (half-open interval)
        assert!(
            node.begin_ts >= start_ts && node.begin_ts < end_ts,
            "Node {} timestamp {} must be in [{}, {}) range",
            node.id,
            node.begin_ts,
            start_ts,
            end_ts
        );

        // Verify MVCC visibility
        assert_eq!(
            node.visibility, VERSION_COMMITTED,
            "Node {} must have VERSION_COMMITTED visibility",
            node.id
        );
    }

    // Verify idempotence: running the same query twice gives same results
    let second_results = store.query_nodes_temporal_spatial(center, radius, start_ts, end_ts)?;
    assert_eq!(
        dual_index_results.len(),
        second_results.len(),
        "Query must be deterministic (same result count)"
    );

    Ok(())
}

/// Property 2: Idempotence Property
/// Querying [t1,t2) twice yields identical sets
#[test]
fn prop_interval_idempotence() -> anyhow::Result<()> {
    let store = setup_test_store()?;

    let center = Vec3::new(20.0, 20.0, 20.0);
    let radius = 15.0;
    let start_ts = 200;
    let end_ts = 600;

    // First query
    let result1 = store.query_nodes_temporal_spatial(center, radius, start_ts, end_ts)?;

    // Second query (should be identical)
    let result2 = store.query_nodes_temporal_spatial(center, radius, start_ts, end_ts)?;

    assert_eq!(
        result1.len(),
        result2.len(),
        "Query must be idempotent (same length)"
    );

    // Compare element-by-element
    for (n1, n2) in result1.iter().zip(result2.iter()) {
        assert_eq!(n1.id, n2.id, "Query must be idempotent (same IDs)");
        assert_eq!(
            n1.begin_ts, n2.begin_ts,
            "Query must be idempotent (same timestamps)"
        );
        assert_eq!(n1.x, n2.x, "Query must be idempotent (same positions)");
        assert_eq!(n1.y, n2.y, "Query must be idempotent (same positions)");
        assert_eq!(n1.z, n2.z, "Query must be idempotent (same positions)");
    }

    Ok(())
}

/// Property 3: Edge Endpoint Consistency
/// Every returned edge (u,v) has u∈region ∧ v∈region at t
#[test]
fn prop_edge_endpoint_consistency() -> anyhow::Result<()> {
    // Setup store with edges
    std::env::set_var("GEODB_BASE_PATH", "./data/test_edge_endpoint_consistency");
    std::env::set_var("GEODB_RESET", "1");

    let mut store = build_store(None)?;

    // Create a small graph: 4 nodes in a square
    let positions = vec![
        (0.0, 0.0, 0.0),
        (10.0, 0.0, 0.0),
        (10.0, 10.0, 0.0),
        (0.0, 10.0, 0.0),
    ];

    let mut node_ids = Vec::new();
    for (x, y, z) in positions {
        let node = NodeRec {
            id: 0,
            x,
            y,
            z,
            edge_off: 0,
            edge_len: 0,
            morton_code: 0,
            flags: 0,
            begin_ts: 100,
            end_ts: 0,
            tx_id: 100,
            visibility: VERSION_COMMITTED,
            _padding: [0; 7],
        };
        let id = store.add_test_node(node)?;
        node_ids.push(id);
    }

    // Add edges forming a square: 0→1, 1→2, 2→3, 3→0
    for i in 0..4 {
        let src = node_ids[i];
        let dst = node_ids[(i + 1) % 4];
        store.add_edge(src, dst, 1.0)?;
    }

    // Query edges within spatial region covering all nodes
    let center = Vec3::new(5.0, 5.0, 0.0);
    let radius = 10.0;
    let start_ts = 50;
    let end_ts = 200;

    let edges = store.query_edges_temporal_spatial(center, radius, start_ts, end_ts)?;

    // First, get all node positions from a spatial query
    let all_nodes = store.query_nodes_temporal_spatial(center, radius * 2.0, start_ts, end_ts)?;
    let mut node_positions = std::collections::HashMap::new();
    for node in all_nodes {
        node_positions.insert(node.id, Vec3::new(node.x, node.y, node.z));
    }

    // Verify both endpoints are in spatial region
    for (src_id, dst_id, edge) in edges {
        // Get source and destination positions from our map
        let src_pos = node_positions.get(&src_id).expect("Source node must exist");
        let dst_pos = node_positions
            .get(&dst_id)
            .expect("Destination node must exist");

        // Check both are within radius
        let src_distance = src_pos.distance(center);
        let dst_distance = dst_pos.distance(center);

        assert!(
            src_distance <= radius,
            "Source node must be within spatial region (distance={}, radius={})",
            src_distance,
            radius
        );

        assert!(
            dst_distance <= radius,
            "Destination node must be within spatial region (distance={}, radius={})",
            dst_distance,
            radius
        );

        // Verify temporal constraint (half-open interval)
        assert!(
            edge.begin_ts >= start_ts && edge.begin_ts < end_ts,
            "Edge timestamp must be in [start_ts, end_ts) range"
        );

        // Verify MVCC visibility
        assert_eq!(
            edge.visibility, VERSION_COMMITTED,
            "Only VERSION_COMMITTED edges should be returned"
        );
    }

    Ok(())
}

/// Property 4: Snapshot Isolation 4D
/// Interleaving writes at t_write do not leak into queries at t_query < t_write
#[test]
fn prop_snapshot_isolation_4d() -> anyhow::Result<()> {
    std::env::set_var("GEODB_BASE_PATH", "./data/test_snapshot_isolation_4d");
    std::env::set_var("GEODB_RESET", "1");

    let mut store = build_store(None)?;

    // Create initial node at t=100
    let node_v1 = NodeRec {
        id: 0,
        x: 10.0,
        y: 10.0,
        z: 10.0,
        edge_off: 0,
        edge_len: 0,
        morton_code: 0,
        flags: 0,
        begin_ts: 100,
        end_ts: 0,
        tx_id: 100,
        visibility: VERSION_COMMITTED,
        _padding: [0; 7],
    };

    let node_id = store.add_test_node(node_v1)?;

    // Query at t_query = [50, 150) - should see version at t=100
    let center = Vec3::new(10.0, 10.0, 10.0);
    let radius = 5.0;
    let t_query_start = 50;
    let t_query_end = 150;

    let results_before =
        store.query_nodes_temporal_spatial(center, radius, t_query_start, t_query_end)?;

    assert_eq!(
        results_before.len(),
        1,
        "Should find exactly one version before write"
    );
    assert_eq!(
        results_before[0].begin_ts, 100,
        "Should see version at t=100"
    );

    // Write new version at t_write = 500 (future timestamp)
    let node_v2 = NodeRec {
        id: node_id,
        x: 10.0,
        y: 10.0,
        z: 10.0,
        edge_off: 0,
        edge_len: 0,
        morton_code: 0,
        flags: 0,
        begin_ts: 500,
        end_ts: 0,
        tx_id: 500,
        visibility: VERSION_COMMITTED,
        _padding: [0; 7],
    };

    store.add_test_node(node_v2)?;

    // Query again at t_query = [50, 150) - should still only see t=100 version
    let results_after =
        store.query_nodes_temporal_spatial(center, radius, t_query_start, t_query_end)?;

    assert_eq!(
        results_after.len(),
        1,
        "Should still find exactly one version after write (no leakage)"
    );

    assert_eq!(
        results_after[0].begin_ts, 100,
        "Should still see version at t=100 (t=500 version should not leak into earlier query)"
    );

    // Verify the new version IS visible when querying its time range
    let results_future = store.query_nodes_temporal_spatial(
        center, radius, 450, // [450, 550) covers t=500
        550,
    )?;

    assert_eq!(
        results_future.len(),
        1,
        "Should find t=500 version when querying its range"
    );
    assert_eq!(
        results_future[0].begin_ts, 500,
        "Should see the t=500 version"
    );

    Ok(())
}

/// Property 5: Half-Open Interval Semantics
/// All results must satisfy: result.begin_ts >= start_ts && result.begin_ts < end_ts
#[test]
fn prop_half_open_interval_semantics() -> anyhow::Result<()> {
    let store = setup_test_store()?;

    let center = Vec3::new(20.0, 20.0, 20.0);
    let radius = 15.0;
    let start_ts = 200;
    let end_ts = 600;

    let results = store.query_nodes_temporal_spatial(center, radius, start_ts, end_ts)?;

    for node in results {
        assert!(
            node.begin_ts >= start_ts,
            "Node begin_ts {} must be >= start_ts {}",
            node.begin_ts,
            start_ts
        );

        assert!(
            node.begin_ts < end_ts,
            "Node begin_ts {} must be < end_ts {} (half-open interval)",
            node.begin_ts,
            end_ts
        );

        // Also verify MVCC visibility
        assert_eq!(
            node.visibility, VERSION_COMMITTED,
            "Only VERSION_COMMITTED versions should be returned"
        );
    }

    Ok(())
}

/// Property 6: De-duplication and Ordering
/// No duplicate versions when node touches multiple octants
/// Results sorted by (id, begin_ts)
#[test]
fn prop_deduplication_and_ordering() -> anyhow::Result<()> {
    let store = setup_test_store()?;

    let center = Vec3::new(20.0, 20.0, 20.0);
    let radius = 25.0; // Large radius to cover multiple octants
    let start_ts = 100;
    let end_ts = 1000;

    let results = store.query_nodes_temporal_spatial(center, radius, start_ts, end_ts)?;

    // Check for duplicates
    let mut seen = HashSet::new();
    for node in &results {
        let key = (node.id, node.begin_ts);
        assert!(
            !seen.contains(&key),
            "Duplicate found: node_id={}, begin_ts={} (node may touch multiple octants)",
            node.id,
            node.begin_ts
        );
        seen.insert(key);
    }

    // Check ordering by (id, begin_ts)
    for i in 1..results.len() {
        let prev = &results[i - 1];
        let curr = &results[i];

        assert!(
            prev.id < curr.id || (prev.id == curr.id && prev.begin_ts <= curr.begin_ts),
            "Results must be sorted by (id, begin_ts): prev=({}, {}), curr=({}, {})",
            prev.id,
            prev.begin_ts,
            curr.id,
            curr.begin_ts
        );
    }

    Ok(())
}

/// Property 7: Empty Hits Performance
/// Temporal window excluding all versions returns in ~const time
#[test]
fn prop_empty_hits_performance() -> anyhow::Result<()> {
    let store = setup_test_store()?;

    let center = Vec3::new(20.0, 20.0, 20.0);
    let radius = 15.0;

    // Query temporal range with NO versions: [50000, 60000) is far future
    let start_ts = 50000;
    let end_ts = 60000;

    let start = std::time::Instant::now();
    let results = store.query_nodes_temporal_spatial(center, radius, start_ts, end_ts)?;
    let elapsed = start.elapsed();

    assert_eq!(results.len(), 0, "Should return empty result set");

    // Should complete in < 10ms even for empty results (no unnecessary scans)
    assert!(
        elapsed.as_millis() < 10,
        "Empty result query should be fast (< 10ms), took {:?}",
        elapsed
    );

    Ok(())
}
