use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use geographdb_prototype::acceleration::{ComputeBackend, DistanceMetric};
use std::fs::File;
use std::io::Write;

fn synth_positions(n: usize) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let mut x = Vec::with_capacity(n);
    let mut y = Vec::with_capacity(n);
    let mut z = Vec::with_capacity(n);

    // Use a deterministic seed for consistent benchmarks
    for i in 0..n {
        x.push(i as f32 * 0.1);
        y.push(i as f32 * 0.2);
        z.push(i as f32 * 0.3);
    }

    (x, y, z)
}

// Structure to hold timing data
#[derive(Debug, Clone)]
struct TimingResult {
    method: String,
    size: usize,
    transfer_time: std::time::Duration,
    kernel_time: std::time::Duration,
    download_time: std::time::Duration,
    total_time: std::time::Duration,
}

fn bench_distance_kernel_only(c: &mut Criterion) {
    let sizes = [1_000, 10_000, 100_000, 1_000_000];
    let mut results = Vec::new();

    for &n in &sizes {
        let (x, y, z) = synth_positions(n);
        let mut out = vec![0u8; n];

        let mut g = c.benchmark_group(format!("distance_kernel_only_n={}", n));
        g.throughput(Throughput::Elements(n as u64));

        // CPU baseline
        g.bench_function("cpu", |b| {
            b.iter(|| {
                // CPU implementation
                let query_x = 50.0;
                let query_y = 50.0;
                let query_z = 50.0;
                let radius_sq = 100.0;

                for i in 0..x.len() {
                    let dx = x[i] - query_x;
                    let dy = y[i] - query_y;
                    let dz = z[i] - query_z;
                    let dist_sq = dx * dx + dy * dy + dz * dz;
                    out[i] = (dist_sq <= radius_sq) as u8;
                }
            })
        });

        // ROCm kernel-only timing (if available)
        #[cfg(feature = "rocm-acceleration")]
        if geographdb_prototype::acceleration::RocmBackend::is_device_present() {
            use geographdb_prototype::acceleration::amd_rocm::AmdRocmBackend;

            let mut rocm_backend = AmdRocmBackend::new();
            if rocm_backend.initialize().is_ok() && rocm_backend.is_gpu_ready() {
                // Benchmark end-to-end for comparison
                g.bench_function("rocm_e2e", |b| {
                    b.iter(|| {
                        let _ = rocm_backend.execute_distance_filter_kernel(
                            &x,
                            &y,
                            &z,
                            [50.0, 50.0, 50.0],
                            100.0,
                        );
                    })
                });

                // Benchmark kernel-only timing
                g.bench_function("rocm_kernel_only", |b| {
                    b.iter(|| {
                        let _ = rocm_backend.execute_distance_filter_kernel_timed(
                            &x,
                            &y,
                            &z,
                            [50.0, 50.0, 50.0],
                            100.0,
                            true, // enable detailed timing
                        );
                    })
                });
            }
        }

        g.finish();
    }
}

// Alternative benchmark that captures timing data for detailed report generation
fn bench_detailed_timings(c: &mut Criterion) {
    let sizes = [100_000, 1_000_000]; // Smaller set for detailed timing to reduce verbosity
    let mut results = Vec::new();

    for &n in &sizes {
        let (x, y, z) = synth_positions(n);

        #[cfg(feature = "rocm-acceleration")]
        if geographdb_prototype::acceleration::RocmBackend::is_device_present() {
            use geographdb_prototype::acceleration::amd_rocm::AmdRocmBackend;

            let mut rocm_backend = AmdRocmBackend::new();
            if rocm_backend.initialize().is_ok() && rocm_backend.is_gpu_ready() {
                // Run kernel with detailed timing but not in criterion loop to avoid overhead
                // Instead, run it once to get timing information
                println!("Running detailed timing for size {}", n);

                // Execute a single run to capture the timing information
                let _ = rocm_backend.execute_distance_filter_kernel_timed(
                    &x,
                    &y,
                    &z,
                    [50.0, 50.0, 50.0],
                    100.0,
                    true, // enable detailed timing which prints to stdout
                );
            }
        }
    }
}

fn generate_benchmark_report(results: &[TimingResult]) -> Result<(), Box<dyn std::error::Error>> {
    let mut file = File::create("BENCHMARK-REPORT.md")?;

    writeln!(file, "# ROCm GPU vs CPU Performance Benchmark")?;
    writeln!(
        file,
        "\nThis report contains detailed timing information for GPU operations,"
    )?;
    writeln!(
        file,
        "including separate measurements for data transfer, kernel execution, and result download."
    )?;
    writeln!(file, "\n## Methodology")?;
    writeln!(file, "- CPU: Standard CPU implementation")?;
    writeln!(
        file,
        "- ROCm E2E: End-to-end GPU operation including transfers"
    )?;
    writeln!(file, "- ROCm Kernel Only: GPU kernel execution time only")?;
    writeln!(file, "\n## Results")?;

    writeln!(
        file,
        "\n| Method | Size | Transfer | Kernel | Download | Total |"
    )?;
    writeln!(
        file,
        "|--------|------|----------|--------|----------|-------|"
    )?;

    for result in results {
        writeln!(
            file,
            "| {} | {} | {:?} | {:?} | {:?} | {:?} |",
            result.method,
            result.size,
            result.transfer_time,
            result.kernel_time,
            result.download_time,
            result.total_time
        )?;
    }

    Ok(())
}

criterion_group!(benches, bench_distance_kernel_only, bench_detailed_timings);
criterion_main!(benches);
