use std::time::Duration;
use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};

fn benchmark_rocprim_sorting(c: &mut Criterion) {
    let mut group = c.benchmark_group("rocprim_sorting");

    // Test different dataset sizes
    for size in [1_000, 10_000, 50_000, 100_000, 500_000, 1_000_000] {
        // Generate test data: random distances with corresponding node IDs
        let mut distances: Vec<f32> = (0..size).map(|i| (i as f32 * 0.001) % 100.0).collect();
        let node_ids: Vec<u64> = (0..size as u64).collect();

        // Benchmark CPU sort (for comparison)
        group.bench_with_input(
            BenchmarkId::new("cpu_sort", size),
            &size,
            |b, _| {
                b.iter(|| {
                    let mut pairs: Vec<(f32, u64)> = distances.iter()
                        .zip(node_ids.iter())
                        .map(|(dist, id)| (*dist, *id))
                        .collect();
                    pairs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                });
            },
        );

        // Benchmark GPU sort with rocPRIM (if feature is enabled)
        #[cfg(feature = "rocm-acceleration")]
        {
            use geographdb_prototype::acceleration::rocprim_safe::radix_sort_pairs_f32_u64;
            
            // Only benchmark GPU for large datasets where it makes sense
            if size >= 10_000 {
                group.bench_with_input(
                    BenchmarkId::new("gpu_rocprim_sort", size),
                    &size,
                    |b, _| {
                        b.iter(|| {
                            let _ = radix_sort_pairs_f32_u64(&distances, &node_ids);
                        });
                    },
                );
            }
        }
    }

    group.finish();
}

// Benchmark k-NN performance with and without rocPRIM
fn benchmark_knn_performance(c: &mut Criterion) {
    let mut group = c.benchmark_group("knn_with_rocprim");

    // Simulate different candidate counts for k-NN
    for candidate_count in [1_000, 5_000, 10_000, 50_000, 100_000] {
        // Generate mock distance and node ID data
        let distances: Vec<f32> = (0..candidate_count).map(|i| (i as f32 * 0.001) % 100.0).collect();
        let node_ids: Vec<u64> = (0..candidate_count as u64).collect();

        // Simulate k-NN sorting performance with different k values
        for k in [5, 10, 50, 100] {
            group.bench_with_input(
                BenchmarkId::new(format!("knn_sort_k_{}_candidates", k), candidate_count),
                &candidate_count,
                |b, _| {
                    b.iter(|| {
                        // This simulates what happens in the knn_query function
                        let dist_pairs: Vec<(f32, u64)> = distances.iter()
                            .zip(node_ids.iter())
                            .map(|(dist, id)| (*dist, *id))
                            .collect();

                        // Use rocPRIM if available and dataset is large enough
                        #[cfg(feature = "rocm-acceleration")]
                        {
                            if dist_pairs.len() > 10_000 {
                                if let Ok((sorted_distances, sorted_ids)) = 
                                    geographdb_prototype::acceleration::rocprim_safe::radix_sort_pairs_f32_u64(
                                        &dist_pairs.iter().map(|(dist, _)| *dist).collect::<Vec<_>>(),
                                        &dist_pairs.iter().map(|(_, id)| *id).collect::<Vec<_>>(),
                                    ) {
                                    // Take first k elements
                                    let _result: Vec<u64> = sorted_ids.into_iter().take(k).collect();
                                    return;
                                }
                            }
                        }

                        // Fallback to CPU sort
                        let mut dist_pairs = dist_pairs;
                        dist_pairs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                        let _result: Vec<u64> = dist_pairs.into_iter().map(|(_, id)| id).take(k).collect();
                    });
                },
            );
        }
    }

    group.finish();
}

// Test scalability with increasing dataset sizes
fn benchmark_scalability(c: &mut Criterion) {
    let mut group = c.benchmark_group("rocprim_scalability");

    for size in [1_000, 10_000, 50_000, 100_000, 500_000, 1_000_000] {
        let distances: Vec<f32> = (0..size).map(|i| (i as f32 * 0.001) % 100.0).collect();
        let node_ids: Vec<u64> = (0..size as u64).collect();

        group.throughput(Throughput::Elements(size as u64));

        #[cfg(feature = "rocm-acceleration")]
        {
            use geographdb_prototype::acceleration::rocprim_safe::radix_sort_pairs_f32_u64;

            if size >= 10_000 { // Only test GPU for larger datasets
                group.bench_with_input(
                    BenchmarkId::new("gpu_elements_per_sec", size),
                    &size,
                    |b, _| {
                        b.iter(|| {
                            let _ = radix_sort_pairs_f32_u64(&distances, &node_ids);
                        });
                    },
                );
            }
        }

        // CPU fallback for comparison
        group.bench_with_input(
            BenchmarkId::new("cpu_elements_per_sec", size),
            &size,
            |b, _| {
                b.iter(|| {
                    let mut pairs: Vec<(f32, u64)> = distances.iter()
                        .zip(node_ids.iter())
                        .map(|(dist, id)| (*dist, *id))
                        .collect();
                    pairs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                });
            },
        );
    }

    group.finish();
}

criterion_group!(
    name = rocprim_benchmarks;
    config = Criterion::default().measurement_time(Duration::from_secs(5)).sample_size(10);
    targets = benchmark_rocprim_sorting, benchmark_knn_performance, benchmark_scalability
);
criterion_main!(rocprim_benchmarks);