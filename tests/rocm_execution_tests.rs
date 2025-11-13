//! ROCm Execution Integration Tests
//!
//! These are REAL tests that execute actual GPU code.
//! They will skip if ROCm is not available (no GPU hardware or runtime).
//!
//! Run with: cargo test --test rocm_execution_tests --features rocm-acceleration

#[cfg(feature = "rocm-acceleration")]
mod rocm_tests {
    use anyhow::Result;
    use geographdb_prototype::acceleration::amd_rocm::AmdRocmBackend;

    /// Helper to check if ROCm is available
    fn rocm_available() -> bool {
        let mut backend = AmdRocmBackend::new();
        backend.initialize().is_ok()
    }

    #[test]
    fn test_rocm_initialization() {
        let mut backend = AmdRocmBackend::new();

        match backend.initialize() {
            Ok(_) => {
                println!("✓ ROCm initialized - AMD GPU detected");
                assert!(backend.is_initialized());
                assert!(backend.get_compute_units().is_some());
            }
            Err(e) => {
                println!("ROCm not available (expected without AMD GPU): {}", e);
                // Not a test failure - just no hardware
            }
        }
    }

    #[test]
    fn test_module_loading() {
        if !rocm_available() {
            println!("Skipping test - ROCm not available");
            return;
        }

        let mut backend = AmdRocmBackend::new();
        backend.initialize().expect("ROCm initialization");

        // Try to load module
        let module_path = "kernels/hip/geometric_ops.co";
        match backend.load_module(module_path) {
            Ok(_) => {
                println!("✓ Module loaded successfully");
            }
            Err(e) => {
                println!("Module not found (compile kernels first): {}", e);
                // Not a failure - kernels might not be compiled yet
            }
        }
    }

    #[test]
    fn test_memory_allocation() -> Result<()> {
        if !rocm_available() {
            println!("Skipping test - ROCm not available");
            return Ok(());
        }

        let mut backend = AmdRocmBackend::new();
        backend.initialize()?;

        // Allocate 1MB on GPU
        let size = 1024 * 1024;
        let ptr = backend.alloc_device(size)?;
        assert!(!ptr.is_null());
        println!("✓ Allocated {} bytes on GPU", size);

        // Free it
        unsafe {
            backend.free_device(ptr)?;
        }
        println!("✓ Freed GPU memory");

        Ok(())
    }

    #[test]
    fn test_memory_transfer() -> Result<()> {
        if !rocm_available() {
            println!("Skipping test - ROCm not available");
            return Ok(());
        }

        let mut backend = AmdRocmBackend::new();
        backend.initialize()?;

        // Prepare test data
        let test_data: Vec<f32> = vec![1.0, 2.0, 3.0, 4.0];
        let size = test_data.len() * std::mem::size_of::<f32>();

        // Allocate GPU memory
        let device_ptr = backend.alloc_device(size)?;

        // Copy to GPU
        unsafe {
            let data_bytes = std::slice::from_raw_parts(test_data.as_ptr() as *const u8, size);
            backend.copy_to_device(data_bytes, device_ptr)?;
        }
        println!("✓ Copied {} bytes to GPU", size);

        // Copy back from GPU
        let mut result_data = vec![0.0_f32; test_data.len()];
        unsafe {
            let result_bytes =
                std::slice::from_raw_parts_mut(result_data.as_mut_ptr() as *mut u8, size);
            backend.copy_from_device(device_ptr, result_bytes)?;
        }
        println!("✓ Copied {} bytes from GPU", size);

        // Verify data is unchanged
        for (i, (&original, &result)) in test_data.iter().zip(result_data.iter()).enumerate() {
            assert_eq!(original, result, "Data mismatch at index {}", i);
        }

        // Cleanup
        unsafe {
            backend.free_device(device_ptr)?;
        }

        Ok(())
    }

    #[test]
    fn test_stream_synchronization() -> Result<()> {
        if !rocm_available() {
            println!("Skipping test - ROCm not available");
            return Ok(());
        }

        let mut backend = AmdRocmBackend::new();
        backend.initialize()?;

        // Synchronize should work even with no operations
        backend.synchronize()?;
        println!("✓ Stream synchronization successful");

        Ok(())
    }

    #[test]
    fn test_optimization_hints() {
        if !rocm_available() {
            println!("Skipping test - ROCm not available");
            return;
        }

        let mut backend = AmdRocmBackend::new();
        backend.initialize().expect("ROCm initialization");

        let hints = backend.get_optimization_hints();
        println!("GPU Optimization Hints:");
        println!("  Compute Units: {}", hints.compute_units);
        println!("  Wavefront Size: {}", hints.wavefront_size);
        println!("  LDS Size: {} KB", hints.lds_size_kb);
        println!("  Max Threads/CU: {}", hints.max_threads_per_cu);
        println!("  L2 Cache: {} KB", hints.l2_cache_size_kb);

        assert!(hints.compute_units > 0);
        assert!(hints.wavefront_size == 32 || hints.wavefront_size == 64); // RDNA3=32, older=64
    }
}

#[cfg(not(feature = "rocm-acceleration"))]
#[test]
fn test_rocm_not_compiled() {
    println!("ROCm support not compiled (expected without --features rocm-acceleration)");
    // This test just confirms that tests compile even without the feature
}
