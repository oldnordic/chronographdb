#[cfg(feature = "rocm-acceleration")]
fn main() {
    use geographdb_prototype::acceleration::amd_rocm::AmdRocmBackend;

    let mut backend = AmdRocmBackend::new();
    match backend.initialize() {
        Ok(()) => {
            eprintln!("✓ ROCm initialized");

            // Create test data
            let n = 10;
            let pos_x: Vec<f32> = (0..n).map(|i| i as f32).collect();
            let pos_y: Vec<f32> = (0..n).map(|i| i as f32).collect();
            let pos_z: Vec<f32> = vec![0.0; n];
            let query_pos = [5.0, 5.0, 0.0];
            let radius = 3.0;
            let radius_sq = radius * radius;

            eprintln!(
                "Test: {} points, query at {:?}, radius = {}",
                n, query_pos, radius
            );

            unsafe {
                match backend
                    .execute_distance_filter_kernel(&pos_x, &pos_y, &pos_z, query_pos, radius_sq)
                {
                    Ok(result) => {
                        eprintln!("✓ Kernel executed successfully");
                        eprintln!("Results:");
                        for i in 0..n {
                            let dx = pos_x[i] - query_pos[0];
                            let dy = pos_y[i] - query_pos[1];
                            let dist = (dx * dx + dy * dy).sqrt();
                            let expected = if dist <= radius { 1 } else { 0 };
                            let actual = result[i];
                            eprintln!(
                                "  Point {} at ({}, {}, {}): dist={:.2}, expected={}, actual={} {}",
                                i,
                                pos_x[i],
                                pos_y[i],
                                pos_z[i],
                                dist,
                                expected,
                                actual,
                                if expected == actual { "✓" } else { "✗" }
                            );
                        }
                    }
                    Err(e) => {
                        eprintln!("✗ Kernel execution failed: {}", e);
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
