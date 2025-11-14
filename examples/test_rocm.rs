#[cfg(feature = "rocm-acceleration")]
fn main() {
    use geographdb_prototype::acceleration::amd_rocm::AmdRocmBackend;

    let mut backend = AmdRocmBackend::new();
    match backend.initialize() {
        Ok(()) => {
            eprintln!("✓ ROCm initialized successfully");
            if let Some(cus) = backend.get_compute_units() {
                eprintln!("✓ Compute Units: {}", cus);
            }
            if backend.is_gpu_ready() {
                eprintln!("✓ GPU is ready");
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
