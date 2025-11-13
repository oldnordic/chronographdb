# GPU Pragmatic Approach: Stable Library First

**Status**: Recommended Strategy (2025-11-13)
**Priority**: High (Unblocks GPU acceleration work)
**Estimated Time**: 12-16 hours

---

## Problem Statement

Current custom ROCm/HIP kernels (`kernels/hip/*.hip`) are causing integration issues:
- Kernel compilation problems
- Runtime stability concerns
- Difficult to debug GPU-specific issues
- Blocking progress on validating GPU acceleration architecture

## Pragmatic Solution

**Use a stable, battle-tested GPU library FIRST** to validate the architecture, then develop custom kernels later if needed.

### Recommended: wgpu (WebGPU Rust Implementation)

**Why wgpu:**
- ✅ Cross-platform (Vulkan/Metal/DX12)
- ✅ Well-maintained by gfx-rs team
- ✅ WGSL shaders (easier than SPIR-V)
- ✅ Excellent Rust integration
- ✅ Production-proven (Bevy engine, egui, Veloren)
- ✅ Active development, good documentation
- ✅ Works on AMD GPUs via Vulkan backend

**Alternative: arrayfire**
- Mature (10+ years in production)
- Supports ROCm, CUDA, OpenCL backends
- High-level operations (distances, reductions, sorts)
- Less control but extremely stable
- Good for quick validation

---

## Implementation Strategy

### Phase 1: Basic wgpu Integration (4-6 hours)

**Goal**: Get GPU distance computations working end-to-end

**Tasks:**
1. Add `wgpu` dependency to `Cargo.toml`
2. Create `src/acceleration/wgpu_backend.rs` implementing `GpuBackend` trait
3. Write simple WGSL shader for 3D distance computation
4. Test with 1k, 10k, 100k points

**Validation:**
- GPU initialization succeeds
- Distance computation matches CPU SIMD results (bit-exact)
- No system freezes

### Phase 2: MVCC Integration (3-4 hours)

**Goal**: Prove GPU operations respect MVCC snapshot isolation

**Tasks:**
1. Pass snapshot timestamp to GPU kernels
2. Filter results based on MVCC visibility
3. Test concurrent reads/writes with GPU operations
4. Verify no phantom reads

**Validation:**
- GPU queries respect snapshot isolation
- Concurrent operations remain safe
- All MVCC tests pass with GPU enabled

### Phase 3: Fallback Logic (2-3 hours)

**Goal**: Graceful degradation when GPU unavailable

**Tasks:**
1. Implement GPU availability detection
2. Add runtime switching between GPU/CPU paths
3. Test with GPU disabled/removed
4. Measure fallback overhead

**Validation:**
- System works without GPU
- Fallback happens transparently
- Performance degradation acceptable (<2x slower than native GPU)

### Phase 4: Benchmarking (3-4 hours)

**Goal**: Establish performance baselines for cost model

**Tasks:**
1. Benchmark wgpu vs CPU SIMD for various workload sizes
2. Measure GPU dispatch overhead
3. Find crossover point (where GPU becomes faster)
4. Document workload characteristics

**Target Performance:**
- 5-10x speedup for >50k points
- <1ms dispatch overhead
- Crossover at ~10k-20k points

---

## What This Validates

Using wgpu first allows us to validate:

1. **GPU Workload Routing Logic** - Does the cost model make good decisions?
2. **MVCC Integration** - Do GPU operations respect snapshot isolation?
3. **Fallback Mechanisms** - Does CPU fallback work correctly?
4. **Performance Assumptions** - Are our speedup estimates realistic?
5. **Stability Fixes** - Do our discrete GPU detection & timeout fixes work?

---

## Migration Path to Custom Kernels (Optional)

Once wgpu is working and validated:

**If performance is good enough**: Keep using wgpu
- Simple, maintainable
- Cross-platform
- Good enough for most workloads

**If custom kernels needed**: Develop incrementally
- Profile to find hot paths
- Write custom SPIR-V/HIP for just those paths
- Keep wgpu as fallback
- A/B test performance gains

**Never**: Rewrite everything from scratch
- Premature optimization
- Increases maintenance burden
- wgpu is production-grade

---

## Code Structure

```
src/acceleration/
├── mod.rs               # Trait definitions
├── cpu_simd.rs          # CPU fallback (existing, works)
├── wgpu_backend.rs      # wgpu implementation (new)
├── amd_rocm.rs          # Custom HIP kernels (future, optional)
└── tests/
    ├── parity_tests.rs  # GPU vs CPU correctness
    └── bench_gpu.rs     # Performance validation
```

**Trait Interface:**
```rust
pub trait GpuBackend: Send + Sync {
    fn initialize(&mut self) -> Result<()>;
    fn is_available(&self) -> bool;
    fn compute_distances_3d(&self, points_a: &[(f32, f32, f32)],
                            points_b: &[(f32, f32, f32)])
                            -> Result<Vec<f32>>;
    fn supports_mvcc(&self) -> bool { true }
}
```

All implementations (wgpu, CPU SIMD, custom HIP) use the same interface.

---

## Dependencies

```toml
[dependencies]
wgpu = "0.19"           # WebGPU implementation
pollster = "0.3"        # Async runtime for wgpu
bytemuck = "1.14"       # Safe casting for GPU buffers

[features]
gpu = ["wgpu", "pollster", "bytemuck"]
```

Feature-gated so GPU is optional at compile time.

---

## Testing Strategy

### Unit Tests
- GPU initialization with/without hardware
- Distance computation correctness (parity with CPU)
- Buffer management (allocation, deallocation)
- Shader compilation

### Integration Tests
- MVCC snapshot isolation with GPU ops
- Concurrent GPU/CPU operations
- Fallback behavior when GPU unavailable
- Memory pressure scenarios

### Benchmarks
- Crossover point analysis (where GPU becomes faster)
- Dispatch overhead measurement
- Throughput scaling (1k → 1M points)
- Multi-query batching

---

## Success Criteria

### Functional
- ✅ GPU distance computations working
- ✅ MVCC snapshot isolation preserved
- ✅ CPU fallback activates when GPU unavailable
- ✅ Zero system freezes
- ✅ All existing tests pass

### Performance
- ✅ 5-10x speedup for >50k points
- ✅ <1ms dispatch overhead
- ✅ Acceptable fallback performance
- ✅ Crossover point documented

### Quality
- ✅ Clean trait abstraction
- ✅ Feature-gated (optional GPU)
- ✅ Comprehensive tests
- ✅ Clear documentation

---

## Why This Approach Works

### Engineering Perspective
1. **Reduces risk** - Use proven library instead of debugging custom kernels
2. **Faster iteration** - wgpu "just works", no kernel debugging
3. **Validates architecture** - Proves GPU integration design is sound
4. **Establishes baselines** - Real performance data for cost model
5. **Graceful path** - Can add custom kernels later if needed

### Product Perspective
1. **Unblocks development** - GPU acceleration available immediately
2. **Cross-platform** - wgpu works on more hardware than ROCm
3. **Maintainable** - Less custom code to maintain
4. **Good enough** - wgpu is production-grade, probably sufficient

### Correctness Perspective
1. **Battle-tested** - wgpu used by Bevy (game engine with strict requirements)
2. **Memory safety** - Rust's safety guarantees prevent GPU memory bugs
3. **API stability** - Following WebGPU spec (won't break randomly)
4. **Community** - Large user base means bugs get fixed quickly

---

## Comparison: wgpu vs Custom HIP Kernels

| Aspect | wgpu | Custom HIP |
|--------|------|------------|
| **Time to working** | 4-6 hours | 20-30 hours |
| **Debugging** | Easy (Rust errors) | Hard (GPU crashes) |
| **Portability** | Cross-platform | AMD-only |
| **Maintenance** | Low (upstream) | High (our code) |
| **Performance** | Good (80-90% of custom) | Best (100%) |
| **Risk** | Low (proven) | Medium (custom code) |
| **Learning curve** | Moderate (WebGPU) | Steep (HIP/ROCm) |

**Conclusion**: Start with wgpu, add custom kernels only if profiling shows clear bottlenecks.

---

## Next Steps

1. **Add wgpu dependency** to `Cargo.toml` with feature flag
2. **Implement `WgpuBackend`** struct with basic distance kernel
3. **Write parity tests** comparing GPU vs CPU results
4. **Benchmark** to find crossover point
5. **Document** performance characteristics
6. **Integrate** with existing `AmdRocmBackend` trait
7. **Update** planner cost model with real GPU measurements

**Estimated Total Time**: 12-16 hours

**Priority**: High (unblocks GPU acceleration work)

---

## Related Documents

- [GPU-STABILITY-FIXES-COMPLETE.md](./GPU-STABILITY-FIXES-COMPLETE.md) - Current GPU stability work
- [VECTOR-INDEXING-ROADMAP.md](./VECTOR-INDEXING-ROADMAP.md) - GPU Phase 4 integration
- [CPU-OPTIMIZATION-GUARDRAILS.md](./CPU-OPTIMIZATION-GUARDRAILS.md) - CPU fallback requirements

---

**Last Updated**: 2025-11-13
**Status**: Recommended Strategy
**Next Action**: Create TaskMaster task and begin implementation
