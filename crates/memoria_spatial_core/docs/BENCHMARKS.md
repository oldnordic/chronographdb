# Benchmarks

Performance characteristics of `memoria_spatial_core`.

## Measurement Environment

- **Hardware**: AMD Ryzen, 64GB RAM
- **Compiler**: Rust 1.75+ (release mode)
- **Date**: 2026-03-11
- **Evidence**: See `results/bench/` in parent workspace

## Chunk/Locality Microbenchmarks

Measured via `benchmark_percentile_harness` (1M nodes):

| Operation | P50 | P90 | P95 | P99 | Notes |
|-----------|-----|-----|-----|-----|-------|
| Chunk assignment | 20 ns | 20 ns | 20 ns | 20 ns | Deterministic |
| Node→chunk lookup | 50 ns | 120 ns | 130 ns | 260 ns | HashMap |
| Single chunk retrieval | 30 ns | 40 ns | 40 ns | 40 ns | Slice access |
| Physical layout retrieval | 30 ns | 40 ns | 40 ns | 40 ns | Direct slice |
| Node data retrieval | 30 ns | 40 ns | 40 ns | 40 ns | Contiguous |

### Neighborhood Queries (3×3×3)

| Node Count | P50 | P99 | Working Set |
|------------|-----|-----|-------------|
| 10K | 0.58 µs | 0.61 µs | ~0.01% of nodes |
| 100K | 4.0 µs | 5.8 µs | ~0.001% of nodes |
| 1M | 20.4 µs | 38.6 µs | ~0.0008% of nodes |

**Data reduction**: 125,000× vs full scan @ 1M nodes.

## Build Performance

Measured via `benchmark_percentile_harness`:

| Operation | 10K | 100K | 1M | Complexity |
|-----------|-----|------|-----|------------|
| Chunk index build | 0.67 ms | 6.2 ms | 87.3 ms | O(n) |
| Physical layout build | 0.005 ms | 0.039 ms | 0.39 ms | O(n) |
| Node data build | 0.15 ms | 1.5 ms | 15.3 ms | O(n) |
| **Full reopen** | **0.83 ms** | **7.7 ms** | **~103 ms** | **O(n)** |

### Post-Optimization Improvement

| Metric | Before | After | Improvement |
|--------|--------|-------|-------------|
| 10K reopen | 16 ms | 0.83 ms | **19×** |
| 100K reopen | 1608 ms | 7.7 ms | **209×** |
| Complexity | O(n²) | O(n) | Linear now |

**Root cause**: Removed O(n²) node lookup in `from_physical_layout()`.

## Memory Residency

Measured via `memoria_readiness_measure`:

| Node Count | Chunks | Memory | Bytes/Node |
|------------|--------|--------|------------|
| 1K | 1,000 | 0.13 MB | 132.5 |
| 10K | 10,000 | 1.07 MB | 112.3 |
| 100K | 100,000 | 9.18 MB | 96.2 |
| 1M | 262,144 | 60.17 MB | 63.1 |

**Trend**: Bytes/node decreases with scale due to HashMap efficiency.

### Structure Breakdown (100K nodes)

| Structure | Memory | Per Node |
|-----------|--------|----------|
| ChunkIndex | ~9.2 MB | ~96 bytes |
| ChunkPhysicalLayout | ~0.8 MB | ~8 bytes |
| ChunkNodeData | ~2.4 MB | ~24 bytes |

## KV Contention (For Reference)

Measured via `benchmark_closure_harness`:

| Configuration | P50 | P99 | Throughput |
|---------------|-----|-----|------------|
| Single-thread baseline | 9.8 µs | 12.7 µs | 1.02M ops/s |
| 4-thread (same sequence) | 128 µs | 191 µs | 312K ops/s |
| Contention factor | 13× | 15× | — |

**Note**: KV store is not part of this crate; measured for context only.

## Write Path

Measured via `benchmark_closure_harness`:

| Operation | P50 | P99 | Throughput |
|-----------|-----|-----|------------|
| Chunk-aware insert (per node) | 63 ns | 79 ns | 15.9M ops/s |

## Locality Effectiveness

### Clustered vs Uniform Distribution (100K nodes)

| Pattern | Chunks | Avg/Chunk | Query Latency |
|---------|--------|-----------|---------------|
| Clustered (4×4×4) | 64 | 1,562 | 2.9 µs |
| Uniform (4096³) | 100,000 | 1 | 0.49 µs |

**Tradeoff**: Clustered reduces chunks touched; uniform has lower per-chunk overhead.

### Chunk Size Impact (100K nodes)

| Chunk Size | Chunks | Memory | Query |
|------------|--------|--------|-------|
| 16 | 100,000 | 9.18 MB | 0.46 µs |
| 32 | 100,000 | 9.18 MB | 0.46 µs |
| 64 | 100,000 | 9.18 MB | 0.50 µs |
| 128 | 30,997 | 5.21 MB | 0.64 µs |
| 256 | 3,915 | 3.38 MB | 0.62 µs |

**Default**: 64 units provides good balance.

## Running Benchmarks

```bash
# From workspace root:

# Chunk/locality microbenchmarks
cargo run --example benchmark_percentile_harness --release

# Memory residency
cargo run --example memoria_readiness_measure --release

# Full closure (KV, reopen, write path)
cargo run --example benchmark_closure_harness --release

# From this crate:
cargo test --release  # Unit tests
cargo check           # Quick compile check
```

## Caveats

1. **Hardware dependent**: Your results will vary
2. **Release mode matters**: Debug builds are 10-100× slower
3. **Noise**: Microbenchmarks have inherent variance
4. **Mmap limits**: Some benchmarks may hit mmap limits in constrained envs

## Evidence Files

Saved results in workspace `results/bench/`:

- `benchmark_percentile_harness_output_2026-03-11.txt` — Chunk/locality
- `memoria_readiness_measure_output_2026-03-11.txt` — Memory/residency
- `benchmark_closure_harness_output.txt` — KV, reopen, write path
- `reopen_diagnosis_output.txt` — Optimization analysis
- `REOPEN_OPTIMIZATION_REPORT.md` — Technical report
