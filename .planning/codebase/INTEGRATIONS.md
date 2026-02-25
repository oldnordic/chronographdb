# External Integrations

**Analysis Date:** 2026-02-25

## APIs & External Services

**ROCm/HIP Runtime:**
- AMD GPU compute runtime
- SDK/Client: Direct FFI bindings in `src/acceleration/hip_bindings.rs`
- Auth: None required (local hardware access)
- Link library: `amdhip64` (dylib)
- Search paths: `/opt/rocm/lib`, `/opt/rocm/hip/lib`, `/usr/lib/x86_64-linux-gnu`, `/usr/lib64`

**rocPRIM Library:**
- AMD GPU parallel primitives (sorting, reduction)
- SDK/Client: FFI wrapper in `src/acceleration/rocprim_wrapper.cpp`, `src/acceleration/rocprim_wrapper.h`
- Safe wrapper: `src/acceleration/rocprim_safe.rs`, `src/acceleration/rocprim_ffi.rs`
- Compiled via hipcc when available (optional)

**Vulkan (Alternative GPU Backend):**
- Cross-platform GPU compute
- SDK/Client: ash 0.37 crate
- Optional feature: `gpu-acceleration`
- Shader compilation: shaderc 0.8

## Data Storage

**Databases:**
- None (embedded graph database with custom storage)

**File Storage:**
- Local filesystem via `std::fs` and memmap2
- Write-Ahead Log (WAL) in `src/storage/wal.rs`
- Memory-mapped node/edge storage in `src/storage/manager.rs`

**Caching:**
- Custom adaptive cache in `src/adaptive_cache.rs`
- In-memory spatial indexing (Octree) in `src/spatial/octree.rs`
- No external cache service

## Authentication & Identity

**Auth Provider:**
- Custom JWT-based authentication
- Implementation: `src/auth/` module
- Components:
  - Argon2 password hashing (`argon2` crate)
  - JWT token generation/validation (`jsonwebtoken` crate)
  - RBAC (Role-Based Access Control)

## Monitoring & Observability

**Error Tracking:**
- Structured error handling via `thiserror` crate
- No external error tracking service

**Logging:**
- Tracing framework (`tracing`, `tracing-subscriber`)
- Log filtering via environment variables
- Custom telemetry in `src/telemetry.rs`, `src/cluster_telemetry.rs`
- Performance metrics in `src/perf/` module

## CI/CD & Deployment

**Hosting:**
- Not applicable (library/database prototype)

**CI Pipeline:**
- GitHub Actions present (`.github/` directory)
- Workflow configuration for automated testing

## Environment Configuration

**Required env vars:**
- `ROCM_PATH` - ROCm installation path (default: `/opt/rocm`)
- Backend selection: `COMPUTE_BACKEND` or similar (see `src/acceleration/compute_backend.rs`)

**Secrets location:**
- `.env` file (exists but not in version control per `.gitignore`)
- No external secret manager

## Webhooks & Callbacks

**Incoming:**
- `src/api/` module provides public API
- Query builder in `src/api/query_builder.rs`
- Types in `src/api/types.rs`

**Outgoing:**
- None (no external service calls)

## GPU Kernel Integration

**Compiled HIP Kernels:**
- `kernels/hip/geometric_ops.co` - Geometric operations (sqrt, distance, morton encoding)
  - Kernels: `geometric_sqrt`, `geometric_distance_3d`, `morton_encode_3d`, `knn_distances`, `normalize_vectors_3d`, `transform_points_3d`
- `kernels/hip/graph_ops.co` - Graph operations
  - Kernels: `bfs_expand_frontier`, `k_hop_neighbors`, `compute_edge_weights`, `relax_edges`
- Target architecture: gfx1100 (RDNA3, AMD RX 7900 XT)

**Kernel Source Files:**
- `kernels/hip/geometric_ops.hip` - Compiled by `build.rs` to `.co`
- `kernels/hip/graph_ops.hip` - Compiled by `build.rs` to `.co`
- Build script: `build.rs` (lines 96-190 handle HIP kernel compilation)

**FFI Bridges:**
- `src/ffi/hip_attrs.c` - C attributes for HIP interop
- `src/acceleration/rocprim_wrapper.cpp` - C++ wrapper for rocPRIM
- `src/acceleration/rocprim_wrapper.h` - Header for rocPRIM wrapper

## Build-time Integration

**Conditional Features:**
- `rocm-acceleration` - Enable AMD ROCm/HIP GPU support
- `gpu-acceleration` - Enable Vulkan GPU support
- `simd-backend` - Enable SIMD CPU backend
- `simd-nightly` - Enable portable_simd (requires nightly Rust)
- `verification` / `kani-verification` - Enable Kani formal verification
- `queries-temporal` - Temporal query operators
- `spatial-joins` - Spatial join operators

**Compiler Flags:**
- Native CPU optimization enforced: `-C target-cpu=native`
- Prevents futex deadlocks on high-performance CPUs
- See `.cargo/config.toml` and `docs/CPU-OPTIMIZATION-BREAKTHROUGH.md`

---

*Integration audit: 2026-02-25*
