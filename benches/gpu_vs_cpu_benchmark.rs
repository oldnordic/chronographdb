/// GPU vs CPU Benchmark
///
/// Comprehensive benchmark comparing ROCm GPU acceleration against CPU fallback
/// for various geometric database operations.
use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use geographdb_prototype::acceleration::compute_backend::CpuComputeBackend;
use geographdb_prototype::acceleration::compute_backend::{
    backend_from_env_or_default, ComputeBackend, DistanceMetric,
};
use geographdb_prototype::acceleration::rocm_backend::RocmBackend;

/// Test workload sizes
const WORKLOAD_SIZES: &[usize] = &[
    1_000,     // 1K elements - Small
    10_000,    // 10K elements - Medium
    50_000,    // 50K elements - Large (GPU threshold)
    100_000,   // 100K elements - Very Large
    500_000,   // 500K elements - Huge
    1_000_000, // 1M elements - Massive
];

/// Generate random 3D points for testing
fn generate_test_data(size: usize) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    use rand::Rng;
    let mut rng = rand::thread_rng();

    let pos_x: Vec<f32> = (0..size).map(|_| rng.gen_range(-100.0..100.0)).collect();
    let pos_y: Vec<f32> = (0..size).map(|_| rng.gen_range(-100.0..100.0)).collect();
    let pos_z: Vec<f32> = (0..size).map(|_| rng.gen_range(-100.0..100.0)).collect();

    (pos_x, pos_y, pos_z)
}

/// Generate random temporal data for testing
fn generate_temporal_data(size: usize) -> (Vec<u64>, Vec<u64>) {
    use rand::Rng;
    let mut rng = rand::thread_rng();

    let ts_begin: Vec<u64> = (0..size).map(|_| rng.gen_range(0..1_000_000)).collect();
    let ts_end: Vec<u64> = ts_begin
        .iter()
        .map(|&start| start + rng.gen_range(1..1000))
        .collect();

    (ts_begin, ts_end)
}

/// Benchmark: Distance Filter (Spatial Query)
fn bench_distance_filter(c: &mut Criterion) {
    let mut group = c.benchmark_group("distance_filter");

    // CPU backend
    let cpu_backend = CpuComputeBackend::new();

    // Try to create ROCm backend
    let rocm_backend = RocmBackend::new().ok();
    let has_gpu = rocm_backend.is_some();

    if has_gpu {
        println!("✓ GPU (ROCm) available - benchmarking GPU vs CPU");
    } else {
        println!("⚠ GPU not available - benchmarking CPU only");
    }

    for &size in WORKLOAD_SIZES {
        group.throughput(Throughput::Elements(size as u64));

        let (pos_x, pos_y, pos_z) = generate_test_data(size);
        let query_point = (0.0, 0.0, 0.0);
        let radius_sq = 25.0; // 5 unit radius

        // CPU benchmark
        group.bench_with_input(BenchmarkId::new("CPU", size), &size, |b, _| {
            let mut out_mask = vec![0u8; size];
            b.iter(|| {
                cpu_backend
                    .distance_filter(
                        DistanceMetric::L2Squared,
                        &pos_x,
                        &pos_y,
                        &pos_z,
                        query_point.0,
                        query_point.1,
                        query_point.2,
                        radius_sq,
                        &mut out_mask,
                    )
                    .unwrap();
                black_box(&out_mask);
            });
        });

        // GPU benchmark (if available)
        if let Some(ref backend) = rocm_backend {
            group.bench_with_input(BenchmarkId::new("GPU", size), &size, |b, _| {
                let mut out_mask = vec![0u8; size];
                b.iter(|| {
                    backend
                        .distance_filter(
                            DistanceMetric::L2Squared,
                            &pos_x,
                            &pos_y,
                            &pos_z,
                            query_point.0,
                            query_point.1,
                            query_point.2,
                            radius_sq,
                            &mut out_mask,
                        )
                        .unwrap();
                    black_box(&out_mask);
                });
            });
        }
    }

    group.finish();
}

/// Benchmark: Temporal Overlap Filter
fn bench_temporal_filter(c: &mut Criterion) {
    let mut group = c.benchmark_group("temporal_filter");

    let cpu_backend = CpuComputeBackend::new();
    let rocm_backend = RocmBackend::new().ok();

    for &size in WORKLOAD_SIZES {
        group.throughput(Throughput::Elements(size as u64));

        let (ts_begin, ts_end) = generate_temporal_data(size);
        let window = (100_000u64, 200_000u64);

        // CPU benchmark
        group.bench_with_input(BenchmarkId::new("CPU", size), &size, |b, _| {
            let mut out_mask = vec![0u8; size];
            b.iter(|| {
                cpu_backend
                    .temporal_overlap_filter(&ts_begin, &ts_end, window.0, window.1, &mut out_mask)
                    .unwrap();
                black_box(&out_mask);
            });
        });

        // GPU benchmark (if available)
        if let Some(ref backend) = rocm_backend {
            group.bench_with_input(BenchmarkId::new("GPU", size), &size, |b, _| {
                let mut out_mask = vec![0u8; size];
                b.iter(|| {
                    backend
                        .temporal_overlap_filter(
                            &ts_begin,
                            &ts_end,
                            window.0,
                            window.1,
                            &mut out_mask,
                        )
                        .unwrap();
                    black_box(&out_mask);
                });
            });
        }
    }

    group.finish();
}

/// Benchmark: Spatiotemporal Combined Query
fn bench_spatiotemporal(c: &mut Criterion) {
    let mut group = c.benchmark_group("spatiotemporal");

    let cpu_backend = CpuComputeBackend::new();
    let rocm_backend = RocmBackend::new().ok();

    for &size in WORKLOAD_SIZES {
        group.throughput(Throughput::Elements(size as u64));

        let (pos_x, pos_y, pos_z) = generate_test_data(size);
        let (ts_begin, ts_end) = generate_temporal_data(size);
        let query_point = (0.0, 0.0, 0.0);
        let radius_sq = 25.0;
        let window = (100_000u64, 200_000u64);

        // CPU benchmark
        group.bench_with_input(BenchmarkId::new("CPU", size), &size, |b, _| {
            let mut out_mask = vec![0u8; size];
            b.iter(|| {
                cpu_backend
                    .spatiotemporal_l2_mask(
                        &pos_x,
                        &pos_y,
                        &pos_z,
                        &ts_begin,
                        &ts_end,
                        query_point.0,
                        query_point.1,
                        query_point.2,
                        radius_sq,
                        window.0,
                        window.1,
                        &mut out_mask,
                    )
                    .unwrap();
                black_box(&out_mask);
            });
        });

        // GPU benchmark (if available)
        if let Some(ref backend) = rocm_backend {
            group.bench_with_input(BenchmarkId::new("GPU", size), &size, |b, _| {
                let mut out_mask = vec![0u8; size];
                b.iter(|| {
                    backend
                        .spatiotemporal_l2_mask(
                            &pos_x,
                            &pos_y,
                            &pos_z,
                            &ts_begin,
                            &ts_end,
                            query_point.0,
                            query_point.1,
                            query_point.2,
                            radius_sq,
                            window.0,
                            window.1,
                            &mut out_mask,
                        )
                        .unwrap();
                    black_box(&out_mask);
                });
            });
        }
    }

    group.finish();
}

criterion_group!(
    name = benches;
    config = Criterion::default()
        .sample_size(20)  // Fewer samples for faster benchmarking
        .measurement_time(std::time::Duration::from_secs(10));
    targets = bench_distance_filter, bench_temporal_filter, bench_spatiotemporal
);

criterion_main!(benches);
