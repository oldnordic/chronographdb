#[cfg(feature = "rocm-acceleration")]
fn main() {
    use geographdb_prototype::acceleration::amd_rocm::AmdRocmBackend;

    let mut backend = AmdRocmBackend::new();
    match backend.initialize() {
        Ok(()) => {
            eprintln!("✓ ROCm initialized");

            // Create test data - larger dataset like the benchmark
            let n = 1_000_000;
            let pos_x: Vec<f32> = (0..n).map(|i| (i % 1000) as f32).collect();
            let pos_y: Vec<f32> = (0..n).map(|i| (i % 1000) as f32).collect();
            let pos_z: Vec<f32> = vec![0.0; n];
            let query_pos = [50.0, 50.0, 0.0];
            let radius = 100.0;
            let radius_sq = radius * radius;

            eprintln!(
                "Test: {} points, query at {:?}, radius = {}",
                n, query_pos, radius
            );

            // Call kernel 10 times to simulate benchmark iterations
            for i in 0..10 {
                unsafe {
                    match backend.execute_distance_filter_kernel(
                        &pos_x, &pos_y, &pos_z, query_pos, radius_sq,
                    ) {
                        Ok(result) => {
                            let count = result.iter().filter(|&&x| x != 0).count();
                            eprintln!(
                                "  Iteration {}: ✓ Found {} points within radius",
                                i + 1,
                                count
                            );
                        }
                        Err(e) => {
                            eprintln!("  Iteration {}: ✗ Kernel execution failed: {}", i + 1, e);
                            break;
                        }
                    }
                }
            }
        }
        Err(e) => {
            eprintln!("✗ ROCm initialization failed: {}", e);
        }
    }
}

#[cfg(not(feature = "rocm-acceleration"))]
fn main() {
    eprintln!("ROCm feature not enabled");
}
