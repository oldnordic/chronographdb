// Build script for ChronographDB
//
// Handles optional ROCm/HIP library linking when rocm-acceleration feature is enabled

fn main() {
    // Check if ROCm acceleration feature is enabled
    if cfg!(feature = "rocm-acceleration") {
        println!(
            "cargo:warning=ROCm acceleration feature enabled - attempting to link HIP runtime"
        );

        // Tell cargo to look for ROCm libraries
        // Standard ROCm installation paths
        let rocm_paths = vec![
            "/opt/rocm/lib",             // Standard Linux installation
            "/opt/rocm/hip/lib",         // HIP-specific lib directory
            "/usr/lib/x86_64-linux-gnu", // Debian/Ubuntu system path
            "/usr/lib64",                // RHEL/CentOS system path
        ];

        for path in &rocm_paths {
            println!("cargo:rustc-link-search=native={path}");
        }

        // Link against AMD HIP runtime library
        // Library name: libamdhip64.so (Linux) or amdhip64.dll (Windows)
        #[cfg(target_os = "linux")]
        println!("cargo:rustc-link-lib=dylib=amdhip64");

        #[cfg(target_os = "windows")]
        println!("cargo:rustc-link-lib=dylib=amdhip64");

        // Verify ROCm installation at build time
        let rocm_found = rocm_paths
            .iter()
            .any(|path| std::path::Path::new(path).join("libamdhip64.so").exists());

        if !rocm_found {
            println!("cargo:warning=ROCm runtime (libamdhip64.so) not found in standard paths");
            println!("cargo:warning=ROCm features will fail at runtime if ROCm is not installed");
            println!("cargo:warning=Install ROCm from: https://rocm.docs.amd.com/");
        } else {
            println!("cargo:warning=ROCm runtime library found - HIP support enabled");
        }

        // Rerun if build.rs changes
        println!("cargo:rerun-if-changed=build.rs");
    }
}
