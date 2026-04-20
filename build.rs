// Build script for ChronographDB
//
// Handles optional ROCm/HIP library linking when rocm-acceleration feature is enabled and
// enforces that the SIMD backend only builds on nightly compilers (portable_simd support).

use rustc_version::{version_meta, Channel};
#[cfg(feature = "rocm-acceleration")]
use std::path::Path;
#[cfg(feature = "rocm-acceleration")]
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    ensure_simd_backend_requires_nightly();

    #[cfg(feature = "rocm-acceleration")]
    {
        setup_rocm_linking();
    }
}

fn ensure_simd_backend_requires_nightly() {
    // Only enforce nightly if the simd-nightly feature is enabled
    if std::env::var_os("CARGO_FEATURE_SIMD_NIGHTLY").is_none() {
        return;
    }

    let meta = version_meta().expect("rustc version metadata available");
    if meta.channel != Channel::Nightly {
        panic!("feature \"simd-nightly\" requires nightly Rust (portable_simd). Run with `cargo +nightly ...`.");
    }
}

#[cfg(feature = "rocm-acceleration")]
fn setup_rocm_linking() {
    println!("cargo:warning=ROCm acceleration feature enabled - attempting to link HIP runtime");

    let rocm_paths = vec![
        "/opt/rocm/lib",             // Standard Linux installation
        "/opt/rocm/hip/lib",         // HIP-specific lib directory
        "/usr/lib/x86_64-linux-gnu", // Debian/Ubuntu system path
        "/usr/lib64",                // RHEL/CentOS system path
    ];

    for path in &rocm_paths {
        println!("cargo:rustc-link-search=native={path}");
    }

    #[cfg(target_os = "linux")]
    println!("cargo:rustc-link-lib=dylib=amdhip64");

    #[cfg(target_os = "windows")]
    println!("cargo:rustc-link-lib=dylib=amdhip64");

    let rocm_found = rocm_paths
        .iter()
        .any(|path| Path::new(path).join("libamdhip64.so").exists());

    if !rocm_found {
        println!("cargo:warning=ROCm runtime (libamdhip64.so) not found in standard paths");
        println!("cargo:warning=ROCm features will fail at runtime if ROCm is not installed");
        println!("cargo:warning=Install ROCm from: https://rocm.docs.amd.com/");
    } else {
        println!("cargo:warning=ROCm runtime library found - HIP support enabled");
    }

    // Attempt to compile HIP kernels if hipcc is available
    compile_hip_kernels();

    // Build hip_attrs.c with cc
    let rocm_include = std::env::var("ROCM_PATH").unwrap_or_else(|_| "/opt/rocm".to_string());

    cc::Build::new()
        .file("src/ffi/hip_attrs.c")
        .include(format!("{}/include", rocm_include))
        .define("__HIP_PLATFORM_AMD__", None)
        .flag_if_supported("-O2")
        .compile("hip_attrs");

    // Build rocprim_wrapper.cpp with hipcc if rocPRIM is available
    compile_rocprim_wrapper(&rocm_include);

    println!("cargo:rerun-if-changed=src/ffi/hip_attrs.c");
    println!("cargo:rerun-if-changed=src/acceleration/rocprim_wrapper.cpp");
    println!("cargo:rerun-if-changed=src/acceleration/rocprim_wrapper.h");
    println!("cargo:rerun-if-env-changed=ROCM_PATH");

    // Only link HIP runtime if ROCm is actually available
    // This allows compilation to succeed in CI without ROCm installed
    if rocm_found {
        println!("cargo:rustc-link-lib=amdhip64");
    }
}

#[cfg(feature = "rocm-acceleration")]
fn compile_hip_kernels() {
    use std::env;
    use std::path::PathBuf;

    // Check if we're on a system that might have hipcc
    if !std::path::Path::new("/opt/rocm").exists() {
        return;
    }

    println!("cargo:warning=ROCm detected, attempting to compile HIP kernels");

    // Create kernels directory if it doesn't exist
    std::fs::create_dir_all("kernels/hip").ok();

    // Check if hipcc is available
    if let Ok(hipcc_output) = Command::new("hipcc").arg("--version").output() {
        if !hipcc_output.status.success() {
            println!(
                "cargo:warning=hipcc not found or not executable, skipping kernel compilation"
            );
            return;
        }
    } else {
        println!("cargo:warning=hipcc not found in PATH, skipping kernel compilation");
        return;
    }

    println!("cargo:warning=hipcc found, compiling HIP kernels");

    // Get output directory
    let out_dir = env::var("OUT_DIR").unwrap();
    let out_path = PathBuf::from(&out_dir);

    // Target architecture: RDNA3 (gfx1100 for RX 7900 XT)
    let arch = "--offload-arch=gfx1100";

    // Compile geometric_ops.hip to geometric_ops.co
    if std::path::Path::new("kernels/hip/geometric_ops.hip").exists() {
        let output_path = out_path.join("geometric_ops.co");
        if Command::new("hipcc")
            .arg("--genco")
            .arg(arch)
            .arg("-o")
            .arg(&output_path)
            .arg("kernels/hip/geometric_ops.hip")
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            println!(
                "cargo:warning=Compiled geometric_ops.co to {}",
                output_path.display()
            );
            println!(
                "cargo:rustc-env=HIP_GEOMETRIC_HSACO={}",
                output_path.display()
            );

            // Also copy to kernels/hip for backward compatibility
            std::fs::copy(&output_path, "kernels/hip/geometric_ops.co").ok();
        } else {
            println!("cargo:warning=Failed to compile geometric_ops.hip");
        }
    }

    // Compile graph_ops.hip to graph_ops.co
    if std::path::Path::new("kernels/hip/graph_ops.hip").exists() {
        let output_path = out_path.join("graph_ops.co");
        if Command::new("hipcc")
            .arg("--genco")
            .arg(arch)
            .arg("-o")
            .arg(&output_path)
            .arg("kernels/hip/graph_ops.hip")
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            println!(
                "cargo:warning=Compiled graph_ops.co to {}",
                output_path.display()
            );
            println!("cargo:rustc-env=HIP_GRAPH_HSACO={}", output_path.display());

            // Also copy to kernels/hip for backward compatibility
            std::fs::copy(&output_path, "kernels/hip/graph_ops.co").ok();
        } else {
            println!("cargo:warning=Failed to compile graph_ops.hip");
        }
    }

    // Add rerun triggers
    println!("cargo:rerun-if-changed=kernels/hip/geometric_ops.hip");
    println!("cargo:rerun-if-changed=kernels/hip/graph_ops.hip");
}

#[cfg(feature = "rocm-acceleration")]
fn compile_rocprim_wrapper(rocm_path: &str) {
    // Only compile rocPRIM wrapper if ROCm is actually installed
    // Check if we're on a system that might have hipcc
    if !std::path::Path::new("/opt/rocm").exists() {
        println!(
            "cargo:warning=ROCm path not found at /opt/rocm, rocPRIM wrapper compilation skipped"
        );
        println!("cargo:warning=GPU features will use CPU fallback");
        return;
    }

    // Check if hipcc is available
    if let Ok(hipcc_output) = Command::new("hipcc").arg("--version").output() {
        if !hipcc_output.status.success() {
            println!("cargo:warning=hipcc not found or not executable, rocPRIM wrapper compilation skipped");
            return;
        }
    } else {
        println!("cargo:warning=hipcc not found in PATH, rocPRIM wrapper compilation skipped");
        return;
    }

    println!("cargo:warning=hipcc found, compiling rocPRIM wrapper");

    // Get target architecture automatically
    let arch = detect_gpu_arch().unwrap_or("gfx1100".to_string());
    println!("cargo:warning=Detected GPU architecture: {}", arch);

    // Build rocprim_wrapper.cpp using hipcc
    let mut build = cc::Build::new();

    // Configure for hipcc
    // Note: rocPRIM is a header-only template library - device code is generated
    // at runtime when templates are instantiated, so we don't need --offload-arch
    // (which would embed device code and require COMGR at load time)
    build
        .cpp(true)
        .file("src/acceleration/rocprim_wrapper.cpp")
        .include(format!("{}/include", rocm_path))
        .include(format!("{}/include/rocprim", rocm_path))
        .define("__HIP_PLATFORM_AMD__", None)
        // .flag(&format!("--offload-arch={}", arch))  // Removed - causes COMGR linking crash
        // NOTE: --offload-arch currently triggers COMGR crash on ROCm 6.1.
        // See issue #___.
        // We compile without explicit arch and rely on runtime device detection instead.
        .flag("-std=c++17")
        .flag("-fPIC")
        .flag_if_supported("-O2")
        .compiler("hipcc");

    // Attempt to compile
    // Note: try_compile returns Err on failure, but even then cc crate may emit link directives
    // We use a marker to track successful compilation
    match build.try_compile("rocprim_wrapper") {
        Ok(()) => {
            println!("cargo:warning=Successfully compiled rocPRIM wrapper");
            // Library will be automatically linked by cc crate
        }
        Err(e) => {
            println!(
                "cargo:warning=Failed to compile rocPRIM wrapper with hipcc: {}",
                e
            );
            println!("cargo:warning=This may be due to missing rocPRIM headers or incompatible ROCm version");
            println!("cargo:warning=GPU sorting will use CPU fallback");
            // Don't return error - allow build to continue without rocPRIM
        }
    }
}

#[cfg(feature = "rocm-acceleration")]
fn detect_gpu_arch() -> Option<String> {
    let output = std::process::Command::new("rocminfo").output().ok()?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        if line.contains("gfx") {
            if let Some(arch) = line.split_whitespace().find(|s| s.starts_with("gfx")) {
                return Some(arch.to_string());
            }
        }
    }
    None
}

// Stub version when ROCm is not enabled
#[cfg(not(feature = "rocm-acceleration"))]
#[allow(dead_code)]
fn compile_rocprim_wrapper(_rocm_path: &str) {
    // No-op when ROCm is not enabled
    println!(
        "cargo:warning=rocPRIM wrapper compilation skipped (rocm-acceleration feature not enabled)"
    );
}
