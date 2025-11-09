# GPU Acceleration Plan (Vulkan + ROCm)

## Current Implementation Snapshot
- **Feature flags**: `gpu-acceleration` gates the Vulkan path (`ash`, `gpu-allocator`, `shaderc`), while `rocm-acceleration` pulls in the HIP FFI backend (`src/acceleration/amd_rocm.rs`). Cargo currently builds both but the main `Store` only wires the ROCm backend via `gpu_backend: Option<AmdRocmBackend>` (`src/lib.rs:52`).
- **Vulkan stack**: `VulkanContext` and `ComputePipeline` manage device creation, buffer allocation, and shader dispatch (`src/acceleration/vulkan_impl.rs`, `compute_pipeline.rs`). `VulkanComputeContext` exposes helpers such as `compute_generic_gpu_impl` and `compute_distance_gpu_impl`, yet nothing feeds it with real storage data—the context is exercised only by `VulkanBackend` tests and doesn’t participate in query execution.
- **ROCm stack**: `AmdRocmBackend` defines full HIP bindings, module loading, and helper methods (`alloc_device`, `copy_to_device`, `launch_kernel`). The production engine calls it only for k-NN accelerations and a couple of cost functions (`src/lib.rs:429-520`, `src/lib.rs:669-955`), leaving spatial joins, temporal filters, and WAL pipelines untouched.
- **Shaders/examples/tests**: GLSL kernels (`shaders/`) cover generic operations, Morton encoding, distance calc, and a prototype BFS. Integration points live in `tests/integration_gpu_test.rs`, `tests/rocm_execution_tests.rs`, plus `examples/rocm_sqrt_example.rs`, but no workflow runs them with actual node/edge data or benchmark comparisons.

## Gaps Versus Task Master (IDs 76.1 – 76.5)
1. **Data Parallelization (76.1)** – No crate-level type translates `NodeRec`/`EdgeRec`/temporal fields into GPU-friendly buffers. Every call manually packs `Vec<f32>` (e.g., k-NN path) and ignores temporal metadata.
2. **SPIR-V Kernels (76.2)** – Existing shaders handle toy ops; we still need kernels that evaluate spatial radius, timestamp windows, and MVCC visibility in one pass for batch queries.
3. **Memory-Mapped GPU Integration (76.3)** – `VK_EXT_external_memory_host`/HIP pinned-memory pathways are not wired; compute nodes copy data eagerly from `StorageManager` rather than operating on mmap’d regions.
4. **Dispatcher (76.4)** – There is no abstraction that chooses GPU vs CPU per query, tracks async submissions, or reuses compiled pipelines. `VulkanBackend::execute_compute` simply doubles values on CPU even when GPU is available.
5. **Benchmark + Validation (76.5)** – Criterion benches don’t benchmark GPU variants; logs under `benchmark_*.log` contain only CPU results.

## Implementation Roadmap
1. **GPU Data Layout crate (Task 76.1)**
   - Introduce `GpuBufferLayout` utilities (e.g., `src/acceleration/gpu_layout.rs`) that flatten `NodeRec`/`EdgeRec` into SoA buffers: `positions.xyz`, `timestamps.begin/end`, `visibility`, `weights`.
   - Provide zero-copy views over `StorageManager`’s mmap by fencing lifetimes and using `bytemuck::cast_slice` for Vulkan HOST_VISIBLE staging buffers.
   - Emit descriptor metadata (binding index, stride) so shaders can assert offsets at compile time.

2. **Spatiotemporal Shader Suite (Task 76.2)**
   - Author `shaders/spatiotemporal.comp` to evaluate: spatial radius filter, begin/end timestamp predicate, MVCC visibility bits, and optionally Morton ordering for cache locality.
   - Extend `ComputePipeline` to support specialization constants for radii/epoch bounds and to upload per-query param blocks.
   - Mirror functionality in HIP kernels (`geometric_ops.co`) so ROCm and Vulkan share the same logical contract.

3. **External-Memory Integration (Task 76.3)**
   - For Vulkan: use `VK_EXT_external_memory_host` to import `StorageManager` mmaps. Guard with feature detection and fall back to staging copies when unsupported.
   - For ROCm: use `hipHostRegister`/`hipHostGetDevicePointer` to expose WAL-aligned buffers without extra copies.
   - Add synchronization hooks that listen to WAL flush events so GPU reads happen after durable writes.

4. **GPU Query Dispatcher (Task 76.4)**
   - Create a `GpuQueryDispatcher` that accepts logical query plans (k-NN, range, temporal join) and routes them to ROCm, Vulkan, or CPU fallbacks depending on hardware + feature flags.
   - Track in-flight command buffers/streams and expose async `Future` handles so CPU work overlaps with GPU kernels.

5. **Benchmarks & Validation (Task 76.5)**
   - Add `benches/gpu_vs_cpu.rs` comparing CPU vs Vulkan vs ROCm paths for k-NN, radius search, and spatiotemporal joins on synthetic 10M-node datasets.
   - Extend `tests/integration_gpu_test.rs` to assert correctness (results parity) and to skip gracefully when no GPU is detected.
   - Capture timing output to new `benchmark_gpu_*.log` artifacts referenced in docs.

## Environment & Research Notes
- **Vulkan**: Require Vulkan SDK ≥ 1.3, `VK_EXT_external_memory_host`, and validation layers in debug builds. Provide scripts to verify device capabilities (`vulkaninfo | rg externalMemoryHost`).
- **ROCm**: Target ROCm 6.x, ensure `libamdhip64.so` on LD_LIBRARY_PATH, and install HIP headers for bindgen regeneration if structs change.
- **Cross-platform constraints**: Keep code behind feature flags; default builds must continue succeeding without GPU drivers.

## Immediate Next Steps
1. Land `gpu_layout.rs` + descriptor metadata to unblock shader work (76.1).
2. Prototype the `spatiotemporal.comp` shader and hook it into `VulkanComputeContext::compute_spatiotemporal_filter()`.
3. Decide on ROCm kernel packaging (HIP fatbin vs. precompiled `.co` objects) and standardize deployment expectations in README/AGENTS.
4. Once kernels compile, integrate dispatcher into `Store` so spatial queries opportunistically invoke GPU paths when `gpu_backend` or `vulkan_backend` is initialized.

Document owners can now assign sub-tasks 76.1–76.5 confidently or start implementing the outlined components.
