//! Tests for Discrete GPU Detection
//!
//! These tests verify that the AMD ROCm backend can:
//! 1. Correctly identify discrete GPUs vs integrated GPUs
//! 2. Reject integrated GPUs for GPU-accelerated work
//! 3. Make conservative decisions about GPU usage
//!
//! Following TDD principles: Tests written FIRST, then implementation.

use geographdb_prototype::acceleration::amd_rocm::AmdRocmBackend;

#[test]
fn test_gpu_backend_initialization() {
    // Test that backend can be created (may or may not have GPU)
    let mut backend = AmdRocmBackend::new();

    // Backend creation always succeeds
    assert!(!backend.is_gpu_ready()); // Not initialized yet

    // Try to initialize
    match backend.initialize() {
        Ok(_) => {
            println!("✓ GPU initialization succeeded");

            // If initialization succeeded, should be GPU-ready
            assert!(backend.is_gpu_ready());
        }
        Err(e) => {
            println!("✓ GPU initialization failed (expected if no GPU): {}", e);

            // If initialization failed, should NOT be GPU-ready
            assert!(!backend.is_gpu_ready());
        }
    }
}

#[test]
fn test_detect_discrete_vs_integrated_gpu() {
    let mut backend = AmdRocmBackend::new();

    if backend.initialize().is_ok() {
            // GPU initialized successfully
            let is_discrete = backend.is_discrete_gpu();
            let is_integrated = backend.is_integrated_gpu();

            // Should be exactly one (XOR logic)
            assert!(
                (is_discrete && !is_integrated) || (!is_discrete && is_integrated),
                "GPU should be either discrete OR integrated, not both"
            );

            // Get device info for logging
            let device_name = backend.get_device_name();
            let cu_count = backend.get_compute_unit_count();

            if is_discrete {
                println!("✓ Detected DISCRETE GPU: {} ({} CUs)", device_name, cu_count);

                // Discrete GPUs typically have >= 24 compute units
                assert!(
                    cu_count >= 24,
                    "Discrete GPU should have >= 24 CUs, got {}",
                    cu_count
                );
            } else {
                println!("✓ Detected INTEGRATED GPU: {} ({} CUs)", device_name, cu_count);

                // Integrated GPUs typically have < 24 compute units
                assert!(
                    cu_count < 24,
                    "Integrated GPU should have < 24 CUs, got {}",
                    cu_count
                );
            }
    } else {
        println!("⚠ No GPU available for testing (this is OK)");
    }
}

#[test]
fn test_reject_integrated_gpu_for_work() {
    let mut backend = AmdRocmBackend::new();

    if backend.initialize().is_ok() {
            if backend.is_integrated_gpu() {
                // Integrated GPU should NEVER be used for GPU work
                println!("✓ Integrated GPU detected - testing rejection");

                // Small workload: should use CPU
                assert!(
                    !backend.should_use_gpu_for_work(1_000),
                    "Small workload should use CPU on iGPU"
                );

                // Medium workload: should use CPU
                assert!(
                    !backend.should_use_gpu_for_work(50_000),
                    "Medium workload should use CPU on iGPU"
                );

                // Large workload: should STILL use CPU (iGPU unreliable)
                assert!(
                    !backend.should_use_gpu_for_work(1_000_000),
                    "Large workload should use CPU on iGPU"
                );

                println!("✓ All workloads correctly rejected on iGPU");
            } else {
                println!("✓ Discrete GPU detected - should accept work");

                // Discrete GPU should accept large workloads
                assert!(
                    backend.should_use_gpu_for_work(100_000),
                    "Large workload should use GPU on discrete GPU"
                );
            }
    }
}

#[test]
fn test_conservative_gpu_usage_thresholds() {
    let mut backend = AmdRocmBackend::new();

    if backend.initialize().is_ok() && backend.is_discrete_gpu() {
            println!("✓ Testing conservative GPU usage thresholds");

            // Very small workload: should use CPU
            assert!(
                !backend.should_use_gpu_for_work(100),
                "Tiny workload (100 elements) should use CPU"
            );

            assert!(
                !backend.should_use_gpu_for_work(1_000),
                "Small workload (1K elements) should use CPU"
            );

            assert!(
                !backend.should_use_gpu_for_work(10_000),
                "Medium workload (10K elements) should use CPU"
            );

            // Threshold crossing: 50K elements
            // Below threshold: CPU
            assert!(
                !backend.should_use_gpu_for_work(49_999),
                "Just below threshold (49,999 elements) should use CPU"
            );

            // At/above threshold: GPU
            assert!(
                backend.should_use_gpu_for_work(50_000),
                "At threshold (50K elements) should use GPU"
            );

            assert!(
                backend.should_use_gpu_for_work(100_000),
                "Above threshold (100K elements) should use GPU"
            );

            assert!(
                backend.should_use_gpu_for_work(1_000_000),
                "Large workload (1M elements) should use GPU"
            );

            println!("✓ GPU threshold working correctly (50K elements)");
    }
}

#[test]
fn test_no_gpu_available_fallback() {
    let backend = AmdRocmBackend::new();

    // If backend created but not initialized
    if !backend.is_gpu_ready() {
            println!("✓ Testing CPU fallback when no GPU available");

            // Should NEVER use GPU when not ready
            assert!(
                !backend.should_use_gpu_for_work(1_000_000),
                "Should not use GPU when GPU not ready"
            );

            // is_discrete_gpu should return false
            assert!(
                !backend.is_discrete_gpu(),
                "Should report not-discrete when GPU not ready"
            );

            // is_integrated_gpu should return false
            assert!(
                !backend.is_integrated_gpu(),
                "Should report not-integrated when GPU not ready"
            );

            println!("✓ CPU fallback working correctly");
    }
}

#[test]
fn test_device_info_retrieval() {
    let mut backend = AmdRocmBackend::new();

    if backend.initialize().is_ok() {
            // Test device info getters
            let name = backend.get_device_name();
            let cu_count = backend.get_compute_unit_count();
            let warp_size = backend.get_warp_size();

            // Device name should not be empty
            assert!(
                !name.is_empty(),
                "Device name should not be empty"
            );

            // CU count should be positive
            assert!(
                cu_count > 0,
                "Compute unit count should be positive, got {}",
                cu_count
            );

            // Warp size should be 32 or 64 (typical for AMD)
            assert!(
                warp_size == 32 || warp_size == 64,
                "Warp size should be 32 or 64, got {}",
                warp_size
            );

            println!("✓ Device: {} | CUs: {} | Warp: {}", name, cu_count, warp_size);
    }
}
