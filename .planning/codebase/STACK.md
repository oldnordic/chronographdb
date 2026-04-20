# Technology Stack

**Analysis Date:** 2026-02-28
**Project:** ChronographDB (geographdb_prototype) - Experimental 3D Graph Database

## Languages

**Primary:**
- Rust 2021 Edition - All core database functionality, storage, concurrency, acceleration

**Secondary:**
- C++17 - ROCm/HIP kernel wrappers (`src/acceleration/rocprim_wrapper.cpp`)
- C - HIP attribute queries (`src/ffi/hip_attrs.c`)
- HIP (Heterogeneous-compute Interface for Portability) - GPU kernels (`kernels/hip/*.hip`)

**Tertiary:**
- Python - Examples and visualization scripts (`examples/*.py`)
- Shell - Benchmark scripts (`bench_*.sh`)

## Runtime

**Environment:**
- Linux (tested on Arch Linux)
- ROCm 6.0+ (for GPU acceleration)
- Target: x86_64-unknown-linux-gnu with AVX2 support minimum

**Package Manager:**
- Cargo (Rust package manager)
- Lockfile: `Cargo.lock` (present, 93KB)

**Build Requirements:**
- Rust stable (default) or nightly (for SIMD backend feature)
- hipcc compiler (for ROCm kernels, optional)
- cc crate for C/C++ compilation

## Frameworks

**Core:**
- glam 0.27 - 3D vector math library with serde support
- morton-encoding 2.0.1 - Z-order curve spatial encoding
- tokio 1.40 - Async runtime (full features)

**Concurrency:**
- parking_lot 0.12 - High-performance synchronization primitives
- crossbeam 0.8 - Lock-free data structures
- smallvec 1.11 - Stack-allocated vectors for optimization

**Spatial/Geometric:**
- glam 0.27 - 3D vector types (Vec3), matrix operations

**Testing:**
- criterion 0.5 - Benchmarking with HTML reports
- proptest 1.4 - Property-based testing
- loom 0.7 - Concurrency model testing
- serial_test 3.0 - Serialized test execution
- tempfile 3.10 - Temporary file management

**Build/Dev:**
- rustc_version 0.4 - Runtime Rust version detection
- cc 1.0 - C/C++ compilation

## Key Dependencies

**Critical:**
- memmap2 0.9 - Memory-mapped file I/O for storage layer
- anyhow 1.0 - Error handling
- bytemuck 1.13 - Zero-copy type casting (zerocopy structs)
- thiserror 2.0.17 - Structured error types

**Infrastructure:**
- sysinfo 0.30 - System resource detection
- num_cpus 1.13 - CPU count for thread pool sizing
- statrs 0.16 - Statistical analysis for anomaly detection
- crc32fast 1.4 - CRC32 checksums for WAL integrity
- nix 0.29 - Unix fsync operations (via `src/storage/wal.rs`)
- once_cell 1.19 - Static initialization

**Data Structures:**
- priority-queue 2.0 - A* algorithm priority queue
- fxhash 0.2.1 - Fast hash map for cost tracking in pathfinding

**Authentication/Security:**
- argon2 0.5 - Password hashing (Argon2id)
- jsonwebtoken 9.3 - JWT token generation/validation
- uuid 1.10 - UUID generation for JWT JTI
- rustls 0.23 - Modern TLS with aws-lc-rs crypto
- tokio-rustls 0.26 - Tokio TLS integration
- rcgen 0.14 - X.509 certificate generation
- aes-gcm 0.10 - AES-256-GCM encryption
- hkdf 0.12 - HMAC-based key derivation
- sha2 0.10 - SHA-256 for HKDF
- base64 0.22 - PEM encoding

**Serialization:**
- serde 1.0 - Serialization framework (derive feature)
- serde_json 1.0 - JSON serialization
- bincode 1.3 - Binary serialization for P2P messages

**Async:**
- tokio 1.40 - Async runtime (full features)
- futures 0.3 - Futures utilities
- reqwest 0.12 - HTTP client (json feature)

**Verification (Optional):**
- kani-verifier 0.65 - Formal verification (optional feature)

**GPU (Optional):**
- ash 0.37 - Vulkan compute (gpu-acceleration feature)
- gpu-allocator 0.26 - Vulkan memory management
- shaderc 0.8 - Vulkan shader compilation
- ROCm/HIP - FFI linking to libamdhip64.so (rocm-acceleration feature)

**Tracing/Logging:**
- tracing 0.1 - Structured diagnostics
- tracing-subscriber 0.3 - Log formatting and filtering

## Configuration

**Environment:**
- Cargo profiles: dev, release, bench
- `.cargo/config.toml` - Target-specific CPU flags
- Feature flags for acceleration backend selection

**Key Config Files:**
- `.cargo/config.toml` - CPU optimization settings (`target-cpu=native`)
- `build.rs` - ROCm linking, kernel compilation, version checks
- `Cargo.toml` - Feature flags and dependency management

**Build Config:**
- Release profile: opt-level=3, fat LTO, single codegen-unit
- Bench profile: inherits release with debug symbols
- Native CPU optimizations enforced to prevent futex deadlocks

## Platform Requirements

**Development:**
- x86_64 Linux with AVX2 support minimum
- 4GB RAM minimum
- Cargo with Rust 1.75+ (1.81+ for SIMD backend)

**For GPU Acceleration:**
- AMD GPU with ROCm support (tested on RX 7900 XT - gfx1100)
- ROCm 6.0+ installed at `/opt/rocm`
- hipcc compiler in PATH
- 16GB RAM recommended
- rocPRIM headers for GPU sorting

**Optional External Tools:**
- rocminfo - GPU architecture detection
- sqlite3 - For code graph queries (development tooling)
- magellan, llmgrep, mirage - Code intelligence tools

## Feature Flags

**Acceleration:**
- `rocm-acceleration` - Enable AMD ROCm/HIP GPU support
- `gpu-acceleration` - Enable Vulkan compute (alternative to ROCm)
- `simd-backend` - Enable portable SIMD backend
- `simd-fused` - Enable fused spatiotemporal SIMD operations
- `nightly` - Nightly Rust features for SIMD

**Verification:**
- `verification` / `kani-verification` - Enable Kani formal verification

**Phasing (Planned):**
- `queries-temporal` - Temporal query operators (Phase B)
- `spatial-joins` - Spatial join operators (Phase B)

## GPU Kernel Compilation

**HIP Kernels (compiled by build.rs):**
- `kernels/hip/geometric_ops.hip` - Geometric operations (sqrt, distance, morton encoding)
- `kernels/hip/graph_ops.hip` - Graph operations (BFS, k-hop, edge weights)
- Output: `.co` files (HSACO binary format)
- Target architecture: gfx1100 (RDNA3) with `--offload-arch` flag
- Compiled with: `hipcc --genco`

**C Wrappers:**
- `src/ffi/hip_attrs.c` - GPU attribute queries (built to `libhip_attrs.a`)
- `src/acceleration/rocprim_wrapper.cpp` - rocPRIM FFI (built to `librocprim_wrapper.a`)

## Code Generation Targets

**Rustc Flags:**
- `-C target-cpu=native` (enforced via `.cargo/config.toml`)
- `-C opt-level=3` (release profile)
- `-C lto=fat` (release profile)
- `-C codegen-units=1` (release profile)

**SIMD:**
- `#![feature(portable_simd)]` when `simd-backend` enabled
- Nightly compiler required for SIMD operations

---

*Stack analysis: 2026-02-28*
*Project: ChronographDB / geographdb_prototype*
