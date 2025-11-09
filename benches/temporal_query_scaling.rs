//! Temporal Query Performance Benchmarks
//!
//! Measures query_range() latency across different dataset sizes to characterize
//! performance scaling. Results stored for regression tracking.
//!
//! **Current Implementation:** O(N) linear scan
//! **Future with LSTS:** O(log S + M) where S=slices, M=matches

use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion};
use geographdb_prototype::engine::TemporalQueryEngine;
use geographdb_prototype::storage::data_structures::{NodeRec, VERSION_COMMITTED};
use geographdb_prototype::{build_store, Store};
use std::time::Duration;

/// Create a store with N temporal versions spread across different timestamps
fn setup_store_with_versions(n_versions: usize) -> anyhow::Result<Store> {
    std::env::set_var(
        "GEODB_BASE_PATH",
        format!("./data/bench_temporal_{}", n_versions),
    );
    std::env::set_var("GEODB_RESET", "1");

    let mut store = build_store()?;

    // Create versions with sequential IDs (8 onwards, after build_store's 0-7)
    // Spread timestamps evenly across range [100, 100000]
    let time_span = 100000u64;
    let time_step = if n_versions > 1 {
        time_span / (n_versions as u64 - 1)
    } else {
        0
    };

    for i in 0..n_versions {
        let node_id = 8 + i as u64;
        let begin_ts = 100 + (i as u64 * time_step);

        let node = NodeRec {
            id: node_id,
            morton_code: 0,
            x: (i as f32) * 0.1, // Spread spatially
            y: (i as f32) * 0.1,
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

    Ok(store)
}

fn bench_query_range_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("query_range_scaling");

    // Configure for longer benchmarks (temporal queries can be slow at large N)
    group.sample_size(20); // Reduce sample size for large datasets
    group.measurement_time(Duration::from_secs(10));

    // Test scaling from 100 to 10K versions
    // (Limiting to 10K for reasonable benchmark time; expand after LSTS optimization)
    for n_versions in [100, 500, 1_000, 2_000, 5_000, 10_000] {
        let store =
            setup_store_with_versions(n_versions).expect("Failed to create benchmark store");

        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}_versions", n_versions)),
            &n_versions,
            |b, &_n| {
                b.iter(|| {
                    // Query a range that should match ~10% of versions
                    let start_ts = 100;
                    let end_ts = 100 + (100000 / 10);

                    // Query first entity with temporal versions
                    store
                        .query_range(8, start_ts, end_ts)
                        .expect("Query failed");
                });
            },
        );
    }

    group.finish();
}

fn bench_query_range_selectivity(c: &mut Criterion) {
    let mut group = c.benchmark_group("query_range_selectivity");
    group.sample_size(30);

    // Fixed dataset size, vary selectivity (% of versions matched)
    let n_versions = 1_000;
    let store = setup_store_with_versions(n_versions).expect("Failed to create benchmark store");

    for selectivity_pct in [1, 10, 25, 50, 100] {
        let range_size = (100000 * selectivity_pct) / 100;

        group.bench_with_input(
            BenchmarkId::from_parameter(format!("{}pct_selectivity", selectivity_pct)),
            &selectivity_pct,
            |b, &_pct| {
                b.iter(|| {
                    store
                        .query_range(8, 100, 100 + range_size)
                        .expect("Query failed");
                });
            },
        );
    }

    group.finish();
}

fn bench_empty_range(c: &mut Criterion) {
    let store = setup_store_with_versions(1_000).expect("Failed to create benchmark store");

    c.bench_function("query_range_empty", |b| {
        b.iter(|| {
            // Query a range with no matching versions
            store
                .query_range(8, 200_000, 300_000)
                .expect("Query failed");
        });
    });
}

criterion_group!(
    benches,
    bench_query_range_scaling,
    bench_query_range_selectivity,
    bench_empty_range
);
criterion_main!(benches);
