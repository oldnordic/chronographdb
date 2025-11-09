//! Spatial Join Scaling Benchmark Suite for Phase B Month 1 Week 3
//!
//! Measures performance of naive O(N × M) spatial join operators to establish
//! baseline for Month 2's dual-octree acceleration (expected 10-100x speedup).
//!
//! # Benchmark Targets (Month 1 Naive Implementation)
//!
//! - 100 pairs < 2 ms
//! - 1K pairs ≈ 30 ms
//! - 10K pairs ≈ 300 ms
//!
//! These measurements will be compared against Month 2's optimized implementation
//! using dual-octree spatial pruning (target: O(N log M) complexity).

use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion};
use geographdb_prototype::engine::spatial::SpatialJoinEngine;
use geographdb_prototype::spatial::octree::BoundingBox;
use geographdb_prototype::storage::data_structures::{NodeRec, VERSION_COMMITTED};
use geographdb_prototype::{build_store, Store};
use glam::Vec3;

/// Helper: Create a test store with N nodes in a grid layout
fn create_test_store_with_nodes(num_nodes: usize) -> anyhow::Result<Store> {
    std::env::set_var("GEODB_BASE_PATH", "./bench_data/spatial_join_scaling");
    std::env::set_var("GEODB_RESET", "1");

    let mut store = build_store()?;

    // Create nodes in a grid layout
    // Calculate grid dimensions to accommodate num_nodes
    let grid_size = (num_nodes as f64).cbrt().ceil() as usize;
    let spacing = 10.0; // 10 units between nodes

    let mut created_nodes = 0;
    for x in 0..grid_size {
        for y in 0..grid_size {
            for z in 0..grid_size {
                if created_nodes >= num_nodes {
                    break;
                }

                let node_id = (created_nodes + 100) as u64; // Start at ID 100 to avoid conflicts
                let node = NodeRec {
                    id: node_id,
                    morton_code: 0,
                    x: (x as f32) * spacing,
                    y: (y as f32) * spacing,
                    z: (z as f32) * spacing,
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
                created_nodes += 1;
            }
            if created_nodes >= num_nodes {
                break;
            }
        }
        if created_nodes >= num_nodes {
            break;
        }
    }

    Ok(store)
}

/// Benchmark: Distance join with varying source/candidate set sizes
fn bench_distance_join(c: &mut Criterion) {
    let mut group = c.benchmark_group("spatial_join_distance");

    // Test configurations: (num_sources, num_candidates, expected_pairs)
    let configs = vec![
        (10, 10, "100_pairs"),   // 10 × 10 = ~100 pairs
        (32, 32, "1K_pairs"),    // 32 × 32 = ~1K pairs
        (100, 100, "10K_pairs"), // 100 × 100 = ~10K pairs
    ];

    for (num_sources, num_candidates, label) in configs {
        let total_nodes = num_sources + num_candidates;
        let store = create_test_store_with_nodes(total_nodes).expect("Failed to create test store");

        // Source IDs: [100, 100+num_sources)
        let source_ids: Vec<u64> = (100..(100 + num_sources as u64)).collect();

        // Candidate IDs: [100+num_sources, 100+total_nodes)
        let candidate_ids: Vec<u64> =
            ((100 + num_sources as u64)..(100 + total_nodes as u64)).collect();

        let max_distance = 50.0; // Large enough to find neighbors
        let timestamp = 1000;

        group.bench_with_input(
            BenchmarkId::new("naive_O(N×M)", label),
            &(source_ids, candidate_ids, max_distance, timestamp),
            |b, (sources, candidates, dist, ts)| {
                b.iter(|| {
                    let results = store
                        .spatial_join_distance(
                            black_box(sources.clone()),
                            black_box(candidates.clone()),
                            black_box(*dist),
                            black_box(*ts),
                        )
                        .expect("Distance join failed");

                    black_box(results)
                })
            },
        );
    }

    group.finish();
}

/// Benchmark: Intersect join with varying bbox sizes and candidate counts
fn bench_intersect_join(c: &mut Criterion) {
    let mut group = c.benchmark_group("spatial_join_intersect");

    // Test configurations: (num_nodes, bbox_size, expected_pairs)
    let configs = vec![
        (100, 50.0, "small_bbox"),   // ~10-20 nodes inside bbox
        (500, 100.0, "medium_bbox"), // ~50-100 nodes inside bbox
        (1000, 150.0, "large_bbox"), // ~100-200 nodes inside bbox
    ];

    for (num_nodes, bbox_size, label) in configs {
        let store = create_test_store_with_nodes(num_nodes).expect("Failed to create test store");

        // Query bbox centered at origin
        let bbox = BoundingBox {
            min: Vec3::new(0.0, 0.0, 0.0),
            max: Vec3::new(bbox_size, bbox_size, bbox_size),
        };

        // All nodes are candidates
        let candidate_ids: Vec<u64> = (100..(100 + num_nodes as u64)).collect();
        let timestamp = 1000;

        group.bench_with_input(
            BenchmarkId::new("naive_bbox_check", label),
            &(bbox, candidate_ids, timestamp),
            |b, (query_bbox, candidates, ts)| {
                b.iter(|| {
                    let results = store
                        .spatial_join_intersect(
                            black_box(query_bbox),
                            black_box(candidates.clone()),
                            black_box(*ts),
                        )
                        .expect("Intersect join failed");

                    black_box(results)
                })
            },
        );
    }

    group.finish();
}

/// Benchmark: Self-join scenario (same set for source and candidates)
fn bench_self_join(c: &mut Criterion) {
    let mut group = c.benchmark_group("spatial_join_self");

    // Test configurations: (num_nodes, expected_pairs)
    let configs = vec![
        (20, "400_pairs"),  // 20 × 20 = 400 pairs (excluding self)
        (50, "2.5K_pairs"), // 50 × 50 = 2.5K pairs
        (100, "10K_pairs"), // 100 × 100 = 10K pairs
    ];

    for (num_nodes, label) in configs {
        let store = create_test_store_with_nodes(num_nodes).expect("Failed to create test store");

        let node_ids: Vec<u64> = (100..(100 + num_nodes as u64)).collect();
        let max_distance = 100.0; // Large enough for many neighbors
        let timestamp = 1000;

        group.bench_with_input(
            BenchmarkId::new("self_join_O(N²)", label),
            &(node_ids.clone(), node_ids, max_distance, timestamp),
            |b, (sources, candidates, dist, ts)| {
                b.iter(|| {
                    let results = store
                        .spatial_join_distance(
                            black_box(sources.clone()),
                            black_box(candidates.clone()),
                            black_box(*dist),
                            black_box(*ts),
                        )
                        .expect("Self-join failed");

                    black_box(results)
                })
            },
        );
    }

    group.finish();
}

/// Benchmark: Temporal filtering impact on spatial join performance
fn bench_temporal_filtering(c: &mut Criterion) {
    let mut group = c.benchmark_group("spatial_join_temporal");

    // Create store with nodes at different timestamps
    std::env::set_var("GEODB_BASE_PATH", "./bench_data/spatial_join_temporal");
    std::env::set_var("GEODB_RESET", "1");

    let mut store = build_store().expect("Failed to create test store");

    let num_nodes = 100;
    let spacing = 10.0;

    // Create nodes with staggered timestamps
    for i in 0..num_nodes {
        let node_id = (i + 100) as u64;
        let timestamp = 1000 + (i as u64 * 100); // Timestamps: 1000, 1100, 1200, ...

        let node = NodeRec {
            id: node_id,
            morton_code: 0,
            x: ((i % 10) as f32) * spacing,
            y: ((i / 10) as f32) * spacing,
            z: 0.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: timestamp,
            end_ts: 0,
            tx_id: timestamp,
            visibility: VERSION_COMMITTED,
            _padding: [0; 7],
        };

        store.write_node_raw(&node).expect("Failed to write node");
    }

    // Benchmark with different temporal predicates
    let timestamps = vec![
        (1000, "early_ts"), // Only first few nodes
        (5000, "mid_ts"),   // About half the nodes
        (10000, "late_ts"), // All nodes
    ];

    for (timestamp, label) in timestamps {
        let source_ids: Vec<u64> = (100..150).collect();
        let candidate_ids: Vec<u64> = (150..200).collect();
        let max_distance = 50.0;

        group.bench_with_input(
            BenchmarkId::new("temporal_filter", label),
            &(source_ids, candidate_ids, max_distance, timestamp),
            |b, (sources, candidates, dist, ts)| {
                b.iter(|| {
                    let results = store
                        .spatial_join_distance(
                            black_box(sources.clone()),
                            black_box(candidates.clone()),
                            black_box(*dist),
                            black_box(*ts),
                        )
                        .expect("Temporal join failed");

                    black_box(results)
                })
            },
        );
    }

    group.finish();
}

criterion_group!(
    benches,
    bench_distance_join,
    bench_intersect_join,
    bench_self_join,
    bench_temporal_filtering
);
criterion_main!(benches);
