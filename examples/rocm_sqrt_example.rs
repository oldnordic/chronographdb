//! Complete ROCm GPU Execution Example
//!
//! This example demonstrates REAL AMD GPU execution using the ROCm backend.
//!
//! **Requirements**:
//! - AMD GPU (RDNA2/RDNA3)
//! - ROCm runtime installed
//! - Compiled kernel: `hipcc --genco -o kernels/hip/geometric_ops.co kernels/hip/geometric_ops.hip`
//!
//! **Build**: `cargo run --example rocm_sqrt_example --features rocm-acceleration`

use geographdb_prototype::acceleration::amd_rocm::AmdRocmBackend;
use anyhow::Result;
use std::ffi::c_void;

fn main() -> Result<()> {
    println!("=== ROCm GPU Execution Example ===\n");

    // Step 1: Initialize ROCm backend
    println!("Step 1: Initializing ROCm backend...");
    let mut backend = AmdRocmBackend::new();

    match backend.initialize() {
        Ok(_) => println!("✓ ROCm initialized successfully\n"),
        Err(e) => {
            eprintln!("✗ ROCm initialization failed: {}", e);
            eprintln!("This is expected if you don't have:");
            eprintln!("  - AMD GPU hardware");
            eprintln!("  - ROCm runtime installed");
            eprintln!("\nInstall ROCm: https://rocm.docs.amd.com/");
            return Ok(());
        }
    }

    // Step 2: Load compiled kernel module
    println!("Step 2: Loading GPU kernel module...");
    let module_path = "kernels/hip/geometric_ops.co";

    let module = match backend.load_module(module_path) {
        Ok(m) => {
            println!("✓ Module loaded: {}\n", module_path);
            m
        }
        Err(e) => {
            eprintln!("✗ Failed to load module: {}", e);
            eprintln!("\nYou need to compile the kernel first:");
            eprintln!("  cd kernels/hip");
            eprintln!("  hipcc --genco -o geometric_ops.co geometric_ops.hip");
            return Ok(());
        }
    };

    // Step 3: Get kernel function
    println!("Step 3: Getting kernel function...");
    let kernel = backend.get_kernel(module, "geometric_sqrt")?;
    println!("✓ Kernel function retrieved: geometric_sqrt\n");

    // Step 4: Prepare test data
    println!("Step 4: Preparing test data...");
    let test_data = vec![4.0_f32, 9.0, 16.0, 25.0, 36.0, 49.0, 64.0, 81.0];
    let data_size = test_data.len() * std::mem::size_of::<f32>();

    println!("Input data: {:?}", test_data);
    println!("Data size: {} bytes\n", data_size);

    // Step 5: Allocate GPU memory
    println!("Step 5: Allocating GPU memory...");
    let device_ptr = backend.alloc_device(data_size)?;
    println!("✓ Allocated {} bytes on GPU\n", data_size);

    // Step 6: Copy data to GPU
    println!("Step 6: Copying data to GPU...");
    let data_bytes = unsafe {
        std::slice::from_raw_parts(
            test_data.as_ptr() as *const u8,
            data_size,
        )
    };
    backend.copy_to_device(data_bytes, device_ptr)?;
    println!("✓ Data copied to GPU (Host → Device)\n");

    // Step 7: Launch kernel
    println!("Step 7: Launching GPU kernel...");

    let n = test_data.len() as i32;
    let block_size = 256u32;
    let grid_size = ((n as u32 + block_size - 1) / block_size).max(1);

    println!("Grid size: {}, Block size: {}", grid_size, block_size);

    // Kernel parameters: geometric_sqrt(float* data, int n)
    let mut n_param = n;
    let kernel_params = vec![
        device_ptr as *mut c_void,
        &mut n_param as *mut i32 as *mut c_void,
    ];

    backend.launch_kernel(
        kernel,
        (grid_size, 1, 1),
        (block_size, 1, 1),
        &kernel_params,
    )?;
    println!("✓ Kernel launched on GPU\n");

    // Step 8: Synchronize - wait for GPU to complete
    println!("Step 8: Waiting for GPU to complete...");
    backend.synchronize()?;
    println!("✓ GPU execution complete\n");

    // Step 9: Copy results back from GPU
    println!("Step 9: Copying results from GPU...");
    let mut result_data = vec![0.0_f32; test_data.len()];
    let result_bytes = unsafe {
        std::slice::from_raw_parts_mut(
            result_data.as_mut_ptr() as *mut u8,
            data_size,
        )
    };
    backend.copy_from_device(device_ptr, result_bytes)?;
    println!("✓ Results copied from GPU (Device → Host)\n");

    // Step 10: Free GPU memory
    println!("Step 10: Freeing GPU memory...");
    backend.free_device(device_ptr)?;
    println!("✓ GPU memory freed\n");

    // Verify results
    println!("=== Results ===");
    println!("Input:  {:?}", test_data);
    println!("Output: {:?}", result_data);
    println!("\nExpected: [2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0]");

    let expected = vec![2.0_f32, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0];
    let mut all_correct = true;
    for (i, (&result, &expect)) in result_data.iter().zip(expected.iter()).enumerate() {
        let diff = (result - expect).abs();
        if diff > 0.001 {
            println!("✗ Mismatch at index {}: got {}, expected {}", i, result, expect);
            all_correct = false;
        }
    }

    if all_correct {
        println!("\n✓✓✓ ALL RESULTS CORRECT! GPU execution successful! ✓✓✓");
    } else {
        println!("\n✗ Some results incorrect");
    }

    Ok(())
}
