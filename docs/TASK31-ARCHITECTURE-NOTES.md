# Task 31: Performance Benchmarking - Architectural Context

**Date**: 2025-11-07
**Status**: RED Phase (Baseline Establishment)

---

## Current System Architecture (Transitional)

### Storage Layer
- **Medium**: SSD (Solid State Drive)
- **Access Method**: Memory-mapped files via `memmap2`
- **Persistence**: WAL (Write-Ahead Log) + periodic checkpointing
- **Bottleneck**: CPU ↔ SSD I/O pipeline

### Compute Layer
- **Primary**: CPU (AMD Ryzen 7 7800X3D)
  - 8 cores, 16 threads
  - Zen 4 architecture with 96MB 3D V-Cache
  - AVX-512, AVX2, FMA, BMI1/BMI2 support
- **GPU**: AMD ROCm support implemented but not yet fully integrated
  - Partial implementation in `src/acceleration/amd_rocm.rs`
  - Not used in current benchmarks

### Data Flow (Current)
```
Graph Operation
    ↓
CPU Processing (spatial algorithms, MVCC)
    ↓
Memory-Mapped Files (mmap)
    ↓
SSD Storage (persistence)
```

---

## Future Architecture (Target - Full GPU Implementation)

### Vision: GPU-Native 3D Database

**Key Principle**: **Nodes should live in GPU memory (VRAM)**

### Target Storage Layer
- **Primary Storage**: GPU VRAM (HBM3/GDDR6)
- **Secondary Storage**: SSD (for persistence only)
- **Access Method**: Direct GPU memory addressing

### Target Compute Layer
- **Primary**: GPU compute units
  - All spatial operations (octree traversal, k-NN, etc.)
  - MVCC transaction processing
  - 3D geometric algorithms (G3-A*, VFBFS, OAKN)
- **Secondary**: CPU (orchestration only)

### Target Data Flow
```
Graph Operation
    ↓
GPU Kernel Launch
    ↓
GPU VRAM (nodes live here)
    ↓
GPU Compute (spatial + graph ops)
    ↓
[Occasional] SSD flush (persistence)
```

### Expected Benefits

**1. Node Propagation**
- Nodes remain in GPU VRAM between operations
- No CPU ↔ GPU memory transfers per query
- Massively parallel spatial operations

**2. Throughput Improvement**
- Octree traversals: 1000x+ faster (parallel CU execution)
- k-NN queries: 100x+ faster (parallel distance calculations)
- MVCC operations: 10x+ faster (parallel version checks)

**3. Latency Reduction**
- Memory access: 1-2 nanoseconds (VRAM) vs 100-200 nanoseconds (system RAM)
- No disk I/O in hot path
- Cache-coherent access patterns

---

## Current Benchmark Context

### What We're Testing
The current benchmarks (Task 31) are testing the **transitional CPU/SSD architecture**, not the final GPU-native design.

### Why Node Insertion Is Slow
Current bottlenecks are **architectural**, not algorithmic:
1. **Memory-mapped file overhead**: Every node write goes through mmap → page cache → SSD
2. **WAL writes**: Each insert triggers write-ahead log I/O
3. **Octree updates**: CPU-based spatial index updates per node
4. **Sync operations**: Periodic `fsync()` calls for durability

### Important Notes
⚠️ **These benchmarks represent temporary performance**
- CPU/SSD path is transitional architecture
- Future GPU implementation will bypass most of these bottlenecks
- Current measurements establish baseline for incremental improvements

✅ **Value of Current Benchmarks**
- Identify CPU-side optimization opportunities
- Establish MVCC overhead baseline
- Test spatial algorithm correctness before GPU port
- Validate storage layer durability

---

## Performance Targets Context

### Current Targets (CPU/SSD)
From Task 31 requirements:
- RCU-SI read throughput: 10x+ improvement over baseline
- LSTS time-travel latency: <10ms for recent history
- sCRDT merge overhead: <100ms per merge
- Cross-mode snapshot overhead: <5% compared to single-mode

### Future Targets (GPU/VRAM)
Expected once full GPU implementation is complete:
- RCU-SI read throughput: 1000x+ (parallel GPU reads)
- LSTS time-travel latency: <1ms (GPU-accelerated replay)
- sCRDT merge overhead: <10ms (parallel conflict resolution)
- Spatial queries: <100μs (octree traversal on GPU)

---

## Development Path

### Phase 1: CPU/SSD (Current)
- ✅ Storage layer working (memory-mapped files + WAL)
- ✅ MVCC modes implemented (5 modes)
- ✅ Spatial algorithms working (G3-A*, VFBFS, OAKN)
- 🔄 Performance benchmarking (Task 31)

### Phase 2: CPU Optimization (Next)
- Remove performance bottlenecks in CPU path
- Optimize memory access patterns
- Improve MVCC transaction throughput
- Reduce storage layer overhead

### Phase 3: GPU Integration (Future)
- Port spatial algorithms to GPU kernels
- Implement GPU-resident node storage
- GPU-accelerated MVCC operations
- Minimize CPU ↔ GPU transfers

### Phase 4: GPU-Native (Target)
- Nodes live in VRAM by default
- All spatial operations on GPU
- SSD used only for persistence
- **This is when "nodes propagate better"**

---

## Benchmark Interpretation Guide

When analyzing Task 31 benchmark results:

**✅ Good Indicators**:
- Relative improvements between optimizations
- MVCC overhead staying <5-10%
- Spatial algorithm correctness
- Memory access pattern efficiency

**⚠️ Temporary Limitations** (will be resolved by GPU implementation):
- Absolute throughput numbers (CPU-bound)
- Node insertion speed (disk I/O-bound)
- Large dataset performance (limited by RAM)
- Concurrent query scalability (CPU core-bound)

**🎯 Focus Areas for CPU Phase**:
- Algorithmic efficiency (affects GPU too)
- Memory layout (cache-friendly patterns)
- MVCC coordination overhead (cross-architecture)
- Spatial indexing correctness (validates GPU port)

---

## Conclusion

The current benchmarks test a **transitional architecture** on SSD storage with CPU computation. Performance improvements here are valuable, but the **true potential** of this 3D-native graph database will be realized when nodes live in GPU VRAM and spatial operations run on GPU compute units.

**Current work validates correctness and establishes baseline.**
**Future work unlocks GPU-scale performance.**
