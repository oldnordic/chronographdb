//! Edge Temporal Query Performance Benchmarks
//!
//! Measures query_edge_range() latency across different dataset sizes to validate
//! LSTS write hooks and establish baseline performance.
//!
//! **Current Implementation:** O(N) linear scan (baseline)
//! **Future with LSTS:** O(log S + M) where S=slices, M=matches

use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion};
use geographdb_prototype::storage::data_structures::{EdgeRec, VERSION_COMMITTED};
use geographdb_prototype::{build_store, Store};
use std::time::Duration;

/// Create a store with N temporal edge versions spread across different timestamps
fn setup_store_with_edge_versions(n_versions: usize) -> anyhow::Result<Store> {
    std::env::set_var(
        "GEODB_BASE_PATH",
        format!("./data/bench_edge_temporal_{}", n_versions),
    );
    std::env::set_var("GEODB_RESET", "1");
    std::env::set_var("GEODB_EDGE_SIZE", "1048576"); // 1MB for edge storage (supports 10K+ edges)

    let mut store = build_store()?;

    // Create source and destination nodes (IDs will be auto-assigned)
    let src_node = geographdb_prototype::storage::data_structures::NodeRec {
        id: 0, // Will be auto-assigned
        x: 0.0,
        y: 0.0,
        z: 0.0,
        edge_off: 0,
        edge_len: 0,
        morton_code: 0,
        flags: 0,
        begin_ts: 0,
        end_ts: 0,
        tx_id: 0,
        visibility: VERSION_COMMITTED,
        _padding: [0; 7],
    };
    let src_id = store.add_test_node(src_node)?;

    let dst_node = geographdb_prototype::storage::data_structures::NodeRec {
        id: 0, // Will be auto-assigned
        x: 10.0,
        y: 10.0,
        z: 10.0,
        edge_off: 0,
        edge_len: 0,
        morton_code: 0,
        flags: 0,
        begin_ts: 0,
        end_ts: 0,
        tx_id: 0,
        visibility: VERSION_COMMITTED,
        _padding: [0; 7],
    };
    let dst_id = store.add_test_node(dst_node)?;

    // Spread timestamps evenly across range [100, 100000]
    let time_span = 100000u64;
    let time_step = if n_versions > 1 {
        time_span / (n_versions as u64 - 1)
    } else {
        0
    };

    for i in 0..n_versions {
        let begin_ts = 100 + (i as u64 * time_step);

        let edge = EdgeRec {
            dst: dst_id,
            w: (i as f32) * 0.1, // Vary weight for differentiation
            flags: 0,
            begin_ts,
            end_ts: 0,
            tx_id: begin_ts,
            visibility: VERSION_COMMITTED,
            _padding: [0; 7],
        };

        // Use write_edge_raw to create specific temporal versions
        // (This populates LSTS temporal slices via the write hook)
        store.write_edge_raw(src_id, dst_id, &edge)?;
    }

    Ok(store)
}

fn bench_edge_range_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("edge_range_scaling");

    // Configure for longer benchmarks (edge queries can be slow at large N)
    group.sample_size(20); // Reduce sample size for large datasets
    group.measurement_time(Duration::from_secs(10));

    // Test scaling from 100 to 10K edge versions
    // (Mirroring node temporal benchmark structure)
    for n_versions in [100, 500, 1_000, 2_000, 5_000, 10_000] {
        let store =
            setup_store_with_edge_versions(n_versions).expect("Failed to create benchmark store");

        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}_edge_versions", n_versions)),
            &n_versions,
            |b, &_n| {
                b.iter(|| {
                    // Query a range that should match ~10% of edge versions
                    let start_ts = 100;
                    let end_ts = 100 + (100000 / 10);

                    // Query edge versions using actual node IDs
                    // src_id and dst_id are captured from setup_store_with_edge_versions
                    // which should be the first two nodes (typically 8 and 9 after bootstrap)
                    // For now, hardcode as first two nodes after initial store creation
                    let src = 8u64; // First test node
                    let dst = 9u64; // Second test node

                    store
                        .query_edge_range(src, dst, start_ts, end_ts)
                        .expect("Query failed");
                });
            },
        );
    }

    group.finish();
}

fn bench_edge_range_selectivity(c: &mut Criterion) {
    let mut group = c.benchmark_group("edge_range_selectivity");
    group.sample_size(30);

    // Fixed dataset size, vary selectivity (% of versions matched)
    let n_versions = 1_000;
    let store =
        setup_store_with_edge_versions(n_versions).expect("Failed to create benchmark store");

    for selectivity_pct in [1, 10, 25, 50, 100] {
        let range_size = (100000 * selectivity_pct) / 100;

        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}pct_selectivity", selectivity_pct)),
            &selectivity_pct,
            |b, &_pct| {
                b.iter(|| {
                    let src = 8u64; // First test node
                    let dst = 9u64; // Second test node
                    store
                        .query_edge_range(src, dst, 100, 100 + range_size)
                        .expect("Query failed");
                });
            },
        );
    }

    group.finish();
}

fn bench_empty_edge_range(c: &mut Criterion) {
    let store = setup_store_with_edge_versions(1_000).expect("Failed to create benchmark store");

    c.bench_function("edge_range_empty", |b| {
        b.iter(|| {
            // Query a range with no matching edge versions
            let src = 8u64; // First test node
            let dst = 9u64; // Second test node
            store
                .query_edge_range(src, dst, 200_000, 300_000)
                .expect("Query failed");
        });
    });
}

criterion_group!(
    benches,
    bench_edge_range_scaling,
    bench_edge_range_selectivity,
    bench_empty_edge_range
);
criterion_main!(benches);
