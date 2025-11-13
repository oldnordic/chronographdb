# ROCm Libraries Research: Executive Summary

**Date**: 2025-11-13
**Research Scope**: AMD ROCm library ecosystem for GPU-accelerated geometric database operations
**Target Platform**: GeoGraphDB on AMD Radeon RX 7900 XTX (RDNA3 gfx1100)

---

## TL;DR - Key Decision

**Use proven ROCm libraries instead of custom kernels for 80% of operations.**

Specifically:
- ✅ **rocBLAS** for distance computations, vector operations
- ✅ **rocPRIM** for sorting k-NN results (via C++ FFI wrapper)
- ✅ **rocRAND** for random sampling (if needed)
- ✅ **Custom kernels** only for: Morton encoding, octree traversal, novel algorithms (G3-A*, VFBFS, OAKN)

---

## Critical Finding: rocPRIM Gap

**Problem**: No Rust bindings exist for rocPRIM (parallel primitives library)

**Impact**: HIGH - rocPRIM provides optimized sorting essential for k-NN queries

**Solution**: Create thin C++ wrapper library exposing rocPRIM via C FFI
- **Effort**: 2-3 days initial implementation
- **Benefit**: 10-100x faster sorting vs CPU for large datasets
- **Long-term**: Publish `rocprim-rs` crate for Rust ecosystem

---

## ROCm Library Ecosystem Overview

### 25+ Libraries Available

**Math Operations:**
- rocBLAS/hipBLAS (linear algebra)
- rocFFT (Fourier transforms)
- rocSOLVER (linear system solvers)
- rocSPARSE (sparse matrices)

**Parallel Primitives:**
- **rocPRIM** (sorting, reduction, scan) - **CRITICAL FOR GEOGRAPHDB**
- rocThrust (high-level parallel algorithms)
- hipCUB (collective operations)

**ML/AI:**
- MIOpen (deep learning)
- Composable Kernel (tensor operations)
- rocAL (data augmentation)

**Tools:**
- rocprof (profiling)
- rocgdb (debugging)
- AMD SMI (system management)

### Rust Binding Status

**Available** (via rocm-rs v0.4.2):
- ✅ rocBLAS (raw FFI only)
- ✅ rocFFT (raw + safe wrappers)
- ✅ rocRAND (raw + safe wrappers)
- ✅ rocSOLVER (raw FFI only)
- ✅ rocSPARSE (raw FFI only)

**Missing** (need custom FFI):
- ❌ **rocPRIM** - parallel primitives (CRITICAL GAP)
- ❌ rocThrust - parallel algorithms
- ❌ hipCUB - collective operations

---

## Recommended Library Usage for GeoGraphDB

### Distance Computations (k-NN Queries)

**Current**: Custom `knn_distances` kernel
**Recommended**: rocBLAS composition (nrm2, axpy, scal)
**Expected Improvement**: 2-5x faster due to better optimization
**Complexity**: Medium (requires composing multiple BLAS operations)

### Sorting k-NN Results

**Current**: CPU sorting after GPU distance computation
**Recommended**: rocPRIM `radix_sort_pairs` (distance + node_id)
**Expected Improvement**: 10-100x faster for N > 10k
**Complexity**: Low (FFI wrapper + simple API)

### Vector Normalization

**Current**: Custom `normalize_vectors_3d` kernel
**Recommended**: rocBLAS (nrm2 + scal)
**Trade-off**: Custom kernel may be faster due to fusion, but library is more maintainable
**Decision**: Benchmark both approaches

### Matrix Transformations

**Current**: Custom `transform_points_3d` kernel
**Recommended**: rocBLAS `gemv_batched` (matrix-vector multiply)
**Expected Improvement**: 2-10x faster on large batches
**Complexity**: Low (direct BLAS call)

### Morton Encoding

**Current**: Custom `morton_encode_3d` kernel
**Recommended**: **Keep custom kernel** (no library equivalent)
**Rationale**: Domain-specific bit manipulation, no standard library provides this

---

## Implementation Roadmap

### Phase 1: Validation (Week 1-2)

**Tasks:**
1. Benchmark custom kernels vs CPU baseline
2. Create minimal rocPRIM FFI wrapper for sorting
3. Compare rocPRIM sort vs custom kernel vs CPU sort
4. Measure kernel launch overhead for small batches

**Success Criteria:**
- Determine GPU sweet spot (N > X where GPU wins)
- Validate rocPRIM provides 10x+ speedup over CPU

### Phase 2: Integration (Week 3-4)

**Tasks:**
1. Integrate rocPRIM sorting into k-NN query path
2. Add rocBLAS for distance computations (if benchmark shows benefit)
3. Create `DeviceBuffer` abstraction for memory management
4. Add comprehensive error handling

**Success Criteria:**
- k-NN queries show measurable speedup
- No regressions in correctness
- Clean API for future GPU operations

### Phase 3: Optimization (Week 5-6)

**Tasks:**
1. Profile with rocprof to identify bottlenecks
2. Minimize CPU↔GPU memory transfers
3. Optimize batch sizes for GPU utilization
4. Add async operations where beneficial

**Success Criteria:**
- 90%+ GPU utilization on large queries
- <5% overhead from memory transfers
- Scalable performance (linear with batch size)

### Phase 4: Ecosystem Contribution (Week 7-8)

**Tasks:**
1. Extract rocPRIM wrapper into `rocprim-rs` crate
2. Contribute safe rocBLAS wrappers to `rocm-rs`
3. Publish integration guide and examples
4. Write blog post on Rust + ROCm patterns

**Success Criteria:**
- `rocprim-rs` published to crates.io
- Documentation helps other Rust developers
- Positive community feedback

---

## Performance Expectations

### GPU vs CPU Comparison

| Operation | CPU (Ryzen 9 7950X3D) | GPU (RX 7900 XTX) | Speedup | N (elements) |
|-----------|----------------------|-------------------|---------|--------------|
| **Distance Compute** | ~20 GB/s (DDR5) | ~500 GB/s (rocBLAS) | **25x** | 100k+ |
| **Sorting** | ~50 MB/s (std::sort) | ~1-2 GB/s (rocPRIM) | **20-40x** | 100k+ |
| **Vector Normalize** | ~15 GB/s | ~300 GB/s (rocBLAS) | **20x** | 10k+ |
| **Matrix Transform** | ~50 GFLOPS | ~2 TFLOPS (rocBLAS) | **40x** | 1k+ |
| **Morton Encode** | ~5 GB/s | ~10 GB/s (custom) | **2x** | 100k+ |

**Key Insight**: Memory-bound operations benefit most from GPU (high bandwidth)

### GPU Sweet Spots

**Use GPU when:**
- N > 10,000 elements (amortizes kernel launch ~50μs)
- Data already on GPU (avoids transfer overhead)
- Operation is parallelizable (independent work items)

**Use CPU when:**
- N < 1,000 elements (kernel launch overhead too high)
- Highly branching logic (GPU inefficient)
- Small result set + data on CPU

---

## Risk Assessment

### Technical Risks

| Risk | Likelihood | Impact | Mitigation |
|------|-----------|--------|------------|
| **rocPRIM FFI complexity** | Medium | High | Start with minimal wrapper, iterate |
| **Performance regression** | Low | High | Comprehensive benchmarking before merge |
| **Memory management bugs** | Medium | High | RAII wrappers, extensive testing |
| **Kernel launch overhead** | High | Medium | Batch operations, async execution |
| **RDNA3 precision limitations** | Low | Low | Use FP32 (fully supported) |

### Dependency Risks

| Risk | Likelihood | Impact | Mitigation |
|------|-----------|--------|------------|
| **rocm-rs abandonment** | Medium | Medium | Fork and maintain if necessary |
| **ROCm API changes** | Low | High | Pin to stable ROCm version (6.3+) |
| **No rocPRIM Rust bindings** | High | High | Create our own (planned) |

### Operational Risks

| Risk | Likelihood | Impact | Mitigation |
|------|-----------|--------|------------|
| **GPU not available** | Medium | Low | CPU fallback already implemented |
| **GPU memory exhaustion** | Medium | Medium | GpuSafetyGuard already in place |
| **Driver compatibility** | Low | High | Document ROCm version requirements |

---

## Resource Requirements

### Development Time

- **rocPRIM FFI wrapper**: 2-3 days
- **rocBLAS integration**: 1-2 days
- **Testing & benchmarking**: 3-4 days
- **Documentation**: 1-2 days
- **Total Phase 1-2**: ~2 weeks

### Hardware Requirements

- **AMD GPU**: RDNA3 (RX 7900 series) or CDNA (MI series)
- **ROCm version**: 6.3 or later
- **RAM**: 32GB+ (for large test datasets)
- **Storage**: 50GB+ for ROCm installation

### Dependencies

```toml
[dependencies]
rocm-rs = "0.4"          # Existing bindings
anyhow = "1.0"           # Error handling
thiserror = "1.0"        # Custom errors

[build-dependencies]
cc = "1.0"               # C++ compilation
bindgen = "0.69"         # FFI generation

[dev-dependencies]
criterion = "0.5"        # Benchmarking
rand = "0.8"             # Test data generation
```

---

## Success Metrics

### Technical Metrics

**Performance:**
- ✅ k-NN query latency: <10ms for N=1M, K=100
- ✅ Sorting throughput: >1 GB/s for distance-node pairs
- ✅ GPU utilization: >90% on large batches
- ✅ Memory efficiency: <2GB GPU RAM for 1M nodes

**Quality:**
- ✅ All tests pass (unit, integration, property-based)
- ✅ Zero unsafe code outside FFI boundary
- ✅ Memory leak free (valgrind/ASAN clean)
- ✅ No performance regressions vs baseline

### Ecosystem Metrics

**Contribution:**
- ✅ `rocprim-rs` crate published to crates.io
- ✅ 10+ GitHub stars on rocprim-rs repo
- ✅ Integration guide viewed 100+ times
- ✅ PRs accepted to rocm-rs upstream

**Adoption:**
- ✅ 1+ external project using rocprim-rs
- ✅ Positive feedback from Rust + ROCm community
- ✅ Referenced in ROCm community resources

---

## Open Questions

### Technical

1. **Q**: Is rocBLAS composition faster than custom fused kernel for distance computation?
   **A**: Needs benchmarking - expect similar performance, choose library for maintainability

2. **Q**: What's the optimal batch size for GPU operations?
   **A**: Likely 10k-100k elements, depends on GPU occupancy - profile with rocprof

3. **Q**: Should we use rocThrust (C++ wrapper) or rocPRIM (lower-level)?
   **A**: rocPRIM for control, rocThrust if we need many different algorithms

### Ecosystem

1. **Q**: Will rocm-rs project accept our safe wrapper contributions?
   **A**: Check with maintainer, if not, fork or create separate crate

2. **Q**: Should rocprim-rs be a separate crate or part of rocm-rs?
   **A**: Separate initially for agility, propose merge later

3. **Q**: What license for rocprim-rs?
   **A**: MIT/Apache-2.0 dual license (Rust community standard)

---

## Decision Points

### Immediate Decisions (This Week)

**Decision 1: Proceed with rocPRIM FFI wrapper?**
- ✅ **YES** - Critical for k-NN performance, no alternative

**Decision 2: Use rocBLAS for distance computations?**
- ⚠️ **BENCHMARK FIRST** - Need performance comparison vs custom kernel

**Decision 3: Contribute to rocm-rs or create separate crate?**
- ✅ **SEPARATE INITIALLY** - Faster iteration, propose merge later

### Future Decisions (Week 3-4)

**Decision 4: Async GPU operations?**
- Depends on profiling results - if CPU-GPU sync is bottleneck

**Decision 5: Multi-GPU support?**
- Deferred to Phase 4 (RCCL integration)

**Decision 6: rocSPARSE for graph algorithms?**
- Evaluate after sparse matrix representation is mature

---

## Conclusion

### Bottom Line

**Adopting ROCm libraries will:**
- ✅ Improve performance 10-100x for sorting operations
- ✅ Reduce custom kernel complexity by 50%+
- ✅ Leverage AMD's optimized implementations
- ✅ Position GeoGraphDB as best-in-class for AMD GPUs

**Critical path:**
1. Create rocPRIM FFI wrapper (2-3 days)
2. Integrate into k-NN queries (1-2 days)
3. Benchmark and validate performance (2-3 days)
4. Iterate based on results

**Expected outcome:**
- k-NN queries 5-10x faster end-to-end
- Cleaner, more maintainable codebase
- Contribution to Rust + ROCm ecosystem

### Recommendation

**Proceed with Phase 1-2 implementation starting immediately.**

The research clearly shows:
- ROCm libraries provide significant performance benefits
- rocPRIM gap can be filled with modest effort (FFI wrapper)
- Hybrid approach (libraries + custom kernels) is optimal
- Risk is low, reward is high

### Next Actions

1. **Create rocPRIM FFI wrapper** (Priority: CRITICAL)
2. **Benchmark custom vs library operations** (Priority: HIGH)
3. **Integrate into k-NN query path** (Priority: HIGH)
4. **Document integration patterns** (Priority: MEDIUM)
5. **Publish rocprim-rs crate** (Priority: LONG-TERM)

---

## Related Documents

- **[ROCM_LIBRARIES_TECHNICAL_RESEARCH.md](./ROCM_LIBRARIES_TECHNICAL_RESEARCH.md)** - Comprehensive library analysis (60 pages)
- **[ROCM_INTEGRATION_GUIDE.md](./ROCM_INTEGRATION_GUIDE.md)** - Code examples and implementation guide
- **[../CPU-OPTIMIZATION-GUARDRAILS.md](../CPU-OPTIMIZATION-GUARDRAILS.md)** - CPU fallback requirements

---

**Document Owner**: Technical Research Team
**Approval Status**: Ready for Review
**Implementation Start**: 2025-11-13
