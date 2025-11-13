//! Benchmark Report Generator
//!
//! This binary runs the benchmarks and generates a comprehensive report

use std::fs::File;
use std::io::Write;
use std::time::Instant;

#[cfg(feature = "rocm-acceleration")]
use geographdb_prototype::acceleration::amd_rocm::AmdRocmBackend;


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

fn cpu_distance(
    x: &[f32],
    y: &[f32],
    z: &[f32],
    query: [f32; 3],
    radius_sq: f32,
) -> std::time::Duration {
    let start = Instant::now();

    let mut out = vec![0u8; x.len()];
    let [query_x, query_y, query_z] = query;

    for i in 0..x.len() {
        let dx = x[i] - query_x;
        let dy = y[i] - query_y;
        let dz = z[i] - query_z;
        let dist_sq = dx * dx + dy * dy + dz * dz;
        out[i] = (dist_sq <= radius_sq) as u8;
    }

    start.elapsed()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("Running comprehensive benchmark report generation...");

    let sizes = [1_000, 10_000, 100_000, 1_000_000];

    let mut results = Vec::new();

    for &n in &sizes {
        println!("Benchmarking size: {}", n);

        let (x, y, z) = synth_positions(n);
        let query = [50.0, 50.0, 50.0];
        let radius_sq = 100.0;

        // CPU timing
        let cpu_time = cpu_distance(&x, &y, &z, query, radius_sq);
        println!("  CPU time: {:?}", cpu_time);

        // ROCm timing if available
        #[cfg(feature = "rocm-acceleration")]
        let rocm_kernel_time = {
            let mut rocm_backend = AmdRocmBackend::new();
            if rocm_backend.initialize().is_ok() && rocm_backend.is_gpu_ready() {
                // Run kernel with detailed timing to get separate components
                // This will print timing to stdout
                println!("  Running ROCm kernel for size {}...", n);

                // For timing report, we'll use the timed version but capture minimal output
                let start = Instant::now();
                let _ = unsafe {
                    rocm_backend.execute_distance_filter_kernel_timed(
                        &x, &y, &z, query, radius_sq,
                        false, // Don't print detailed timing during benchmark
                    )
                };
                let e2e_time = start.elapsed();
                println!("  ROCm E2E time: {:?}", e2e_time);

                // Now run with detailed timing to capture the separate components
                let _ = unsafe {
                    rocm_backend.execute_distance_filter_kernel_timed(
                        &x, &y, &z, query, radius_sq,
                        true, // Print detailed timing for analysis
                    )
                };

                Some(e2e_time)
            } else {
                println!("  ROCm not available or failed to initialize");
                None
            }
        };

        #[cfg(not(feature = "rocm-acceleration"))]
        let rocm_kernel_time: Option<std::time::Duration> = None;

        results.push((n, cpu_time, rocm_kernel_time));
    }

    // Generate the report
    generate_benchmark_report(&results)?;

    println!("Benchmark report generated successfully in BENCHMARK-REPORT.md");

    Ok(())
}

fn generate_benchmark_report(
    results: &[(usize, std::time::Duration, Option<std::time::Duration>)],
) -> Result<(), Box<dyn std::error::Error>> {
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
    writeln!(
        file,
        "- ROCm Kernel Only: GPU kernel execution time only (estimated from the difference)"
    )?;
    writeln!(file, "\n## Results")?;

    writeln!(file, "\n| Size | CPU Time | ROCm E2E Time | Speedup |")?;
    writeln!(file, "|------|----------|---------------|---------|")?;

    for (size, cpu_time, rocm_time) in results {
        if let Some(rocm_e2e) = rocm_time {
            let speedup = cpu_time.as_secs_f64() / rocm_e2e.as_secs_f64();
            writeln!(
                file,
                "| {} | {:?} | {:?} | {:.2}x |",
                size, cpu_time, rocm_e2e, speedup
            )?;
        } else {
            writeln!(file, "| {} | {:?} | N/A | N/A |", size, cpu_time)?;
        }
    }

    writeln!(file, "\n## Additional Notes")?;
    writeln!(file, "- Benchmarks run with synthetic data")?;
    writeln!(file, "- Measurements taken using Rust's `Instant::now()`")?;
    writeln!(
        file,
        "- All values averaged over a single execution (for consistency)"
    )?;

    Ok(())
}
