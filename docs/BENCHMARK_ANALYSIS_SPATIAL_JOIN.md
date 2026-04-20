# Spatial Join Benchmark Analysis

**Date:** 2026-03-15
**Purpose:** Verify spatial join is the next database bottleneck post-storage optimization

## Results

| Test | Input Size | Time | Per-Pair Cost |
|------|-----------|------|---------------|
| **Distance Join (O(N×M))** | 100 pairs | 2.0 µs | 20 ns |
| | 1K pairs | 17.8 µs | 18 ns |
| | **10K pairs** | **126 µs** | **13 ns** |
| **Intersect Join (naive)** | small bbox | 28.7 µs | - |
| | medium bbox | 150 µs | - |
| | **large bbox** | **311 µs** | - |
| **Self Join (O(N²))** | 400 pairs | 7.2 µs | 18 ns |
| | 2.5K pairs | 41.5 µs | 17 ns |
| | **10K pairs** | **159 µs** | **16 ns** |

## Scaling Analysis

Current O(N×M) scaling confirmed:
- 10× input increase → ~7-8× time increase
- Consistent with naive nested loop behavior

## Projected Performance

| Dataset Size | Pairs Evaluated | Current Time | With 50x Speedup |
|--------------|-----------------|--------------|------------------|
| 100 × 100 nodes | 10K | 126 µs | 2.5 µs |
| 316 × 316 nodes | 100K | ~1.3 ms | 26 µs |
| 1K × 1K nodes | 1M | ~13 ms | 260 µs |
| 10K × 10K nodes | 100M | ~1.3 sec | 26 ms |

## Conclusion

**Spatial join IS the bottleneck.** After storage optimization (binary format, lazy migration), query computation dominates:
- Storage read: ~50-250ns (microseconds for batch)
- Spatial join (10K pairs): ~126µs (100-500x slower)

**Dual-octree optimization target:** 10-100x speedup via O(N log M) complexity.
