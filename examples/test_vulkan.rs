#[cfg(feature = "gpu-acceleration")]
fn main() {
    use geographdb_prototype::acceleration::VulkanBackend;

    let mut backend = VulkanBackend::new();
    match backend.initialize() {
        Ok(()) => {
            if backend.compute_available() {
                eprintln!("✓ Vulkan initialized successfully");
                eprintln!("✓ GPU compute available");
            } else {
                eprintln!("✓ Vulkan initialized but GPU compute not available");
            }
        }
        Err(e) => {
            eprintln!("✗ Vulkan initialization failed: {}", e);
            eprintln!("Error chain:");
            let mut source = e.source();
            while let Some(err) = source {
                eprintln!("  caused by: {}", err);
                source = err.source();
            }
        }
    }
}

#[cfg(not(feature = "gpu-acceleration"))]
fn main() {
    eprintln!("GPU acceleration feature not enabled");
    eprintln!("Rebuild with: cargo run --features=gpu-acceleration --example test_vulkan");
}
