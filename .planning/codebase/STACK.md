# Technology Stack

**Analysis Date:** 2026-02-25

## Languages

**Primary:**
- Rust 2021 Edition - All source code in `src/`, `tests/`, `benches/`

**Secondary:**
- C/C++ - ROCm/HIP FFI bindings in `src/ffi/hip_attrs.c`, `src/acceleration/rocprim_wrapper.cpp`
- HIP (GPU kernels) - `kernels/hip/*.hip` compiled to `.co` files

## Runtime

**Environment:**
- Linux (ROCm/HIP GPU acceleration requires Linux)
- Target: x86_64-unknown-linux-gnu

**Package Manager:**
- Cargo (Rust built-in)
- Lockfile: `Cargo.lock` (present, 75K+ lines)

## Frameworks

**Core:**
- Tokio 1.40 - Async runtime with "full" features
- glam 0.27 - 3D vector math for geometric operations

**Testing:**
- Criterion 0.5 - Benchmarking framework with HTML reports
- proptest 1.4 - Property-based testing
- loom 0.7 - Concurrent model checking
- serial_test 3.0 - Serial test execution
- float-cmp 0.9 - Floating point comparison
- tempfile 3.10 - Temporary file handling

**Build/Dev:**
- cc 1.0 - C/C++ compilation for FFI bridges
- rustc_version 0.4 - Build-time Rust version detection
- clap 4.0 - CLI argument parsing

## Key Dependencies

**Concurrency & Data Structures:**
- crossbeam 0.8 - Lock-free data structures and concurrency primitives
- parking_lot 0.12 - High-performance mutexes and RW locks
- smallvec 1.11 - Stack-allocated small vectors
- crossbeam-epoch (via crossbeam) - Epoch-based memory reclamation

**Spatial & Geometric:**
- glam 0.27 - 3D vector types (Vec3)
- morton-encoding 2.0.1 - Z-order curve encoding
- priority-queue 2.0 - A* algorithm priority queue
- fxhash 0.2.1 - Fast hash map for pathfinding

**Storage & I/O:**
- memmap2 0.9 - Memory-mapped file I/O
- crc32fast 1.4 - CRC32 checksums for WAL integrity
- nix 0.29 - Unix fsync operations

**Authentication & Security:**
- argon2 0.5 - Password hashing
- jsonwebtoken 9.3 - JWT token validation
- uuid 1.10 - UUID generation (v4, serde feature)
- aes-gcm 0.10 - AES-256-GCM encryption at rest
- hkdf 0.12 - Key derivation
- sha2 0.10 - SHA-256 hashing
- rustls 0.23 - Modern TLS with aws-lc-rs crypto
- tokio-rustls 0.26 - Tokio TLS integration
- rcgen 0.14 - X.509 certificate generation
- rustls-pemfile 2.2 - PEM file parsing
- rustls-native-certs 0.8 - System CA certificates
- base64 0.22 - PEM encoding

**Error Handling & Logging:**
- anyhow 1.0 - Error context
- thiserror 2.0.17 - Structured error types
- tracing 0.1 - Structured logging
- tracing-subscriber 0.3 - Log filtering/formatting

**GPU Acceleration (Optional):**
- ash 0.37 (optional) - Vulkan GPU compute
- gpu-allocator 0.26 (optional) - GPU memory allocation
- shaderc 0.8 (optional) - SPIR-V shader compilation
- rocPRIM (external, via FFI) - AMD GPU parallel primitives

**Formal Verification (Optional):**
- kani-verifier 0.65 (optional) - Kani formal verification

**Utilities:**
- statrs 0.16 - Statistical analysis
- sysinfo 0.30 - System resource detection
- num_cpus 1.13 - CPU count for thread pools
- once_cell 1.19 - One-time initialization
- bytemuck 1.13 - Zero-copy struct casting (Pod derive)
- serde 1.0 - Serialization framework
- serde_json 1.0 - JSON serialization
- rand 0.8 - Random number generation
- futures 0.3 - Async utilities

## Configuration

**Environment:**
- `.env` file present for environment variables
- ROCM_PATH environment variable for ROCm installation detection
- Backend selection via environment variable (CPU/Vulkan/ROCm)

**Build:**
- `.cargo/config.toml` - Per-project cargo configuration
- `build.rs` - Build script for ROCm linking and kernel compilation
- CPU-native optimizations enforced (`target-cpu=native`) to prevent futex deadlocks
- LTO enabled in release profile

## Platform Requirements

**Development:**
- Rust toolchain (stable or nightly for `simd-nightly` feature)
- ROCm 6.1+ (for GPU acceleration)
- hipcc compiler (for HIP kernels)
- Linux (ROCm is Linux-only)

**Production:**
- Linux x86_64
- AMD GPU with RDNA3 architecture (gfx1100 target) for HIP kernels
- POSIX-compliant filesystem (fsync, directory sync)

---

*Stack analysis: 2026-02-25*
