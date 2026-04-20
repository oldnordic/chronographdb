# External Integrations

**Analysis Date:** 2026-02-28
**Project:** ChronographDB (geographdb_prototype) - Experimental 3D Graph Database

## APIs & External Services

**ROCm/HIP Runtime:**
- AMD GPU compute runtime for HSA (Heterogeneous System Architecture)
- SDK/Client: Direct FFI bindings in `src/acceleration/hip_bindings.rs`
- Auth: None required (local hardware access via libamdhip64.so)
- Link library: `amdhip64` (dylib)
- Search paths: `/opt/rocm/lib`, `/opt/rocm/hip/lib`, `/usr/lib/x86_64-linux-gnu`, `/usr/lib64`
- Build-time linking in `build.rs` lines 35-93

**rocPRIM Library:**
- AMD GPU parallel primitives (radix sort, reduction)
- SDK/Client: FFI wrapper in `src/acceleration/rocprim_wrapper.cpp`, `src/acceleration/rocprim_wrapper.h`
- Safe wrapper: `src/acceleration/rocprim_safe.rs`, `src/acceleration/rocprim_ffi.rs`
- Compiled via hipcc when ROCm is available (optional)
- Functions: `rocprim_radix_sort_f32_u64`, `rocprim_radix_sort_f32_u64_desc`, `rocprim_radix_sort_u32_u64`, `rocprim_radix_sort_u32_u64_desc`

**Vulkan (Alternative GPU Backend):**
- Cross-platform GPU compute (non-AMD GPUs)
- SDK/Client: ash 0.37 crate (Vulkan API bindings)
- Optional feature: `gpu-acceleration`
- Shader compilation: shaderc 0.8
- Implementation: `src/acceleration/vulkan_backend.rs`, `src/acceleration/vulkan_compute.rs`

## Data Storage

**Databases:**
- None (embedded graph database with custom storage)

**File Storage:**
- Local filesystem via `std::fs` and memmap2 crate
- Write-Ahead Log (WAL) in `src/storage/wal.rs` - crash recovery
- Memory-mapped node/edge storage in `src/storage/manager.rs`
- Node storage: `src/storage/node_store.rs`
- Edge storage: `src/storage/edge_store.rs`

**Caching:**
- Custom adaptive cache in `src/adaptive_cache.rs`
- Three-tier cache system in `src/cache/`:
  - `l1_spatial_cache.rs` - Spatial indexing cache
  - `l2_property_cache.rs` - Property cache
  - `l3_neighbor_cache.rs` - Neighbor cache
- In-memory spatial indexing (Octree) in `src/spatial/octree.rs`
- No external cache service (Redis, memcached, etc.)

## Authentication & Identity

**Auth Provider:**
- Custom JWT-based authentication (built-in, not external service)
- Implementation: `src/auth/` module
- Components:
  - Argon2 password hashing (`argon2` crate) in `src/auth/password.rs`
  - JWT token generation/validation (`jsonwebtoken` crate) in `src/auth/jwt.rs`
  - RBAC (Role-Based Access Control) in `src/auth/rbac.rs`
  - Session management in `src/auth/session.rs`
  - User store in `src/auth/user.rs`
  - Middleware in `src/auth/middleware.rs`

**No external identity providers** (OAuth, SAML, etc.)

## Encryption & Security

**Data at Rest:**
- Custom AES-256-GCM encryption in `src/encryption/` module
- Components:
  - `cipher.rs` - AES-256-GCM encryption/decryption
  - `envelope.rs` - Envelope encryption for large data
  - `kdf.rs` - HKDF key derivation
  - `key_manager.rs` - Master key management with rotation
  - `storage.rs` - Encrypted storage operations

**TLS/SSL:**
- rustls-based TLS in `src/tls/` module (no OpenSSL)
- Components:
  - `certificate.rs` - X.509 certificate generation
  - `server.rs` - TLS server configuration
  - `client.rs` - TLS client configuration
  - `rotation.rs` - Certificate rotation and monitoring
  - `config.rs` - TLS security policies
- Uses aws-lc-rs cryptography (via rustls)

## P2P Networking

**Peer-to-Peer Spatial Networking:**
- Custom P2P protocol in `src/p2p/` module
- Components:
  - `message.rs` - P2P message types
  - `peer.rs` - Peer management
  - `routing.rs` - Spatial query routing
- Purpose: Distributed spatial queries without central servers
- Transport: Abstract (RF, acoustic, laser - implementation defined by user)

## Robotics Integration

**Robotics and Autonomous Systems:**
- Module: `src/robotics/`
- Components:
  - `occupancy_grid.rs` - 2D/3D occupancy mapping
  - `object_tracker.rs` - Kalman filter-based tracking
  - `path_planning.rs` - Dynamic path planning
  - `sensor_models.rs` - LiDAR, radar sensor models
  - `slam.rs` - Simultaneous Localization and Mapping backend

## Monitoring & Observability

**Error Tracking:**
- Structured error handling via `thiserror` crate in `src/acceleration/gpu_error.rs`
- No external error tracking service (Sentry, etc.)

**Logging:**
- Tracing framework (`tracing`, `tracing-subscriber`)
- Log filtering via environment variables (`RUST_LOG`)
- Custom telemetry in `src/telemetry/`
- Performance metrics in `src/perf/`:
  - `metrics.rs` - Performance metrics
  - `runtime.rs` - Runtime performance monitoring
- Cluster telemetry in `src/cluster_telemetry.rs`

## CI/CD & Deployment

**Hosting:**
- Not applicable (library/database prototype)

**CI Pipeline:**
- Not configured (no `.github/`, `.gitlab-ci.yml`, etc.)
- Manual testing and benchmarking

## Environment Configuration

**Required env vars:**
- `ROCM_PATH` - ROCm installation path (default: `/opt/rocm`)
- `RUST_LOG` - Tracing filter for logging
- Backend selection: `COMPUTE_BACKEND` environment variable (CPU/Vulkan/ROCm/SIMD)
  - See `src/acceleration/compute_backend.rs:344` (`env_prefers_simd_backend`)

**Secrets location:**
- `.env` file support (via dotenv, not currently used)
- No external secret manager (HashiCorp Vault, AWS Secrets Manager, etc.)
- JWT secrets passed programmatically to `AuthManager::new(jwt_secret)`

## Webhooks & Callbacks

**Incoming:**
- `src/api/` module provides public API (query builders, types)
- REST-like API in development

**Outgoing:**
- `reqwest` crate present but unused in current codebase
- No external HTTP API calls to services

## GPU Kernel Integration

**Compiled HIP Kernels:**
- `kernels/hip/geometric_ops.co` - Geometric operations HSACO binary
  - Kernels: `geometric_sqrt`, `geometric_distance_3d`, `morton_encode_3d`, `knn_distances`, `normalize_vectors_3d`, `transform_points_3d`
- `kernels/hip/graph_ops.co` - Graph operations HSACO binary
  - Kernels: `bfs_expand_frontier`, `k_hop_neighbors`, `compute_edge_weights`, `relax_edges`
- Target architecture: gfx1100 (RDNA3, AMD RX 7900 XT)
- Compiled at build time by `build.rs` lines 96-190

**Kernel Source Files:**
- `kernels/hip/geometric_ops.hip` - 140 lines of HIP kernel code
- `kernels/hip/graph_ops.hip` - 148 lines of HIP kernel code
- Build command: `hipcc --genco --offload-arch=gfx1100 -o output.co source.hip`

**FFI Bridges:**
- `src/ffi/hip_attrs.c` - C bindings for hipGetDeviceProperties, hipDeviceGetAttribute
- `src/acceleration/rocprim_wrapper.cpp` - C++ wrapper for rocPRIM templates
- `src/acceleration/rocprim_wrapper.h` - C header for FFI

**GPU Compute Backends:**
- CPU fallback: `src/acceleration/amd_cpu_fallback.rs`
- SIMD backend: `src/acceleration/simd_backend.rs`
- ROCm backend: `src/acceleration/rocm_backend.rs`
- Vulkan backend: `src/acceleration/vulkan_backend.rs`
- Compute context: `src/acceleration/compute_context.rs`

## Build-time Integration

**Conditional Features:**
- `rocm-acceleration` - Enable AMD ROCm/HIP GPU support
- `gpu-acceleration` - Enable Vulkan GPU support
- `simd-backend` - Enable SIMD CPU backend
- `simd-fused` - Enable fused spatiotemporal SIMD operations
- `nightly` - Enable portable_simd (requires nightly Rust)
- `verification` / `kani-verification` - Enable Kani formal verification
- `queries-temporal` - Temporal query operators (planned)
- `spatial-joins` - Spatial join operators (planned)

**Compiler Flags:**
- Native CPU optimization enforced: `-C target-cpu=native`
- Prevents futex deadlocks on high-performance CPUs
- See `.cargo/config.toml` and `build.rs:22` (`ensure_simd_backend_requires_nightly`)

**HIP Kernel Compilation:**
- Automatic compilation in `build.rs:96-190` (`compile_hip_kernels`)
- Requires: hipcc in PATH, `/opt/rocm` directory exists
- Skipped gracefully if ROCm not available (CPU fallback)

## Concurrency Control

**MVCC Implementations:**
- `src/concurrency/transaction_manager.rs` - Transaction management
- `src/acceleration/lsts_mvcc.rs` - LSTS MVCC (Low-latency...
- `src/acceleration/ad_mvcc.rs` - Adaptive Delta MVCC
- `src/acceleration/scrdt_mvcc.rs` - State-based CRDT MVCC
- `src/acceleration/tuple_mvcc.rs` - Tuple-level MVCC
- `src/acceleration/rcu_si.rs` - RCU with Snapshot Isolation

---

*Integration audit: 2026-02-28*
