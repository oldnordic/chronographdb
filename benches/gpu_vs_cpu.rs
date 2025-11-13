use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use geographdb_prototype::acceleration::compute_backend::{
    ComputeBackend, CpuComputeBackend, DistanceMetric,
};
#[cfg(feature = "rocm-acceleration")]
use geographdb_prototype::acceleration::rocm_backend::RocmBackend;

fn synth_positions(n: usize) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let mut x = Vec::with_capacity(n);
    let mut y = Vec::with_capacity(n);
    let mut z = Vec::with_capacity(n);

    for i in 0..n {
        x.push(i as f32 * 0.1);
        y.push(i as f32 * 0.2);
        z.push(i as f32 * 0.3);
    }

    (x, y, z)
}

fn bench_distance(c: &mut Criterion) {
    // Extended workload sizes to show GPU scaling benefits
    let sizes = [1_000, 10_000, 50_000, 100_000, 500_000, 1_000_000];

    println!("\n=== GPU vs CPU Benchmark ===");
    println!("Testing distance filter with varying workload sizes");

    // Initialize backends once
    let cpu_backend = CpuComputeBackend::new();

    #[cfg(feature = "rocm-acceleration")]
    let rocm_backend = RocmBackend::new().ok();

    #[cfg(feature = "rocm-acceleration")]
    if rocm_backend.is_some() {
        println!("✓ ROCm GPU backend available");
        if let Some(ref backend) = rocm_backend {
            let stats = backend.gpu_memory_stats();
            println!(
                "  GPU Memory: {} GB total, {} GB limit ({:.0}%)",
                stats.total_bytes / (1024 * 1024 * 1024),
                stats.max_bytes / (1024 * 1024 * 1024),
                stats.limit_fraction * 100.0
            );
        }
    } else {
        println!("⚠ ROCm GPU not available - CPU only");
    }

    #[cfg(not(feature = "rocm-acceleration"))]
    println!("⚠ ROCm feature not enabled - CPU only");

    for &n in &sizes {
        let (x, y, z) = synth_positions(n);
        let mut out = vec![0u8; n];

        let mut g = c.benchmark_group(format!("distance_filter"));
        g.throughput(Throughput::Elements(n as u64));

        // CPU baseline
        g.bench_with_input(BenchmarkId::new("CPU", n), &n, |b, _| {
            b.iter(|| {
                cpu_backend
                    .distance_filter(
                        DistanceMetric::L2Squared,
                        &x,
                        &y,
                        &z,
                        50.0,
                        50.0,
                        50.0,
                        100.0,
                        &mut out,
                    )
                    .unwrap();
                black_box(&out);
            })
        });

        // ROCm GPU (if available)
        #[cfg(feature = "rocm-acceleration")]
        if let Some(ref backend) = rocm_backend {
            g.bench_with_input(BenchmarkId::new("GPU-ROCm", n), &n, |b, _| {
                b.iter(|| {
                    backend
                        .distance_filter(
                            DistanceMetric::L2Squared,
                            &x,
                            &y,
                            &z,
                            50.0,
                            50.0,
                            50.0,
                            100.0,
                            &mut out,
                        )
                        .unwrap();
                    black_box(&out);
                })
            });
        }

        g.finish();
    }

    println!("\n=== Benchmark Complete ===");
    println!("Results saved to target/criterion/distance_filter/");
    println!("Open target/criterion/report/index.html to view detailed report");
}

criterion_group!(benches, bench_distance);
criterion_main!(benches);
