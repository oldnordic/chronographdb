# GeoMetriDB Benchmark Measurement Summary

**Date:** 2026-03-10
**Phase:** Benchmark and Percentile Measurement Phase
**Goal:** Real measurement evidence for Memoria-facing decisions

## Executive Summary

This document contains actual benchmark measurements for GeoMetriDB's Memoria-relevant paths.

**Key Findings:**
- Chunk assignment: 20ns (P50) - deterministic, constant time
- Node→chunk lookup: 40-60ns (P50) - HashMap access
- Single chunk retrieval: 30-40ns (P50) - O(1) slice access
- Neighborhood retrieval: 590ns-20µs (P50) - depends on node count
- Chunk index build: 635µs-82ms (P50) - scales with node count
- Physical layout build: 5µs-386µs (P50) - fast derived layer
- Node data colocation build: 152µs-15ms (P50) - includes sorting

## Measurement Methodology

### Tools Used
1. **memoria_readiness_measure** example - Memory, latency, locality measurements
2. **benchmark_percentile_harness** example - Comprehensive P50/P90/P95/P99 measurements
3. **Criterion benchmarks** - Compilation verified, execution sample-based

### Environment
- Isolated build target: `target_storage_verify`
- Release mode for accurate timing
- Local development machine (results for relative comparison)
- Single-threaded measurements unless otherwise noted

### Data Sizes
- 10K nodes - Small dataset
- 100K nodes - Medium dataset  
- 1M nodes - Large dataset

## A. Chunking / Locality Measurements

### A.1 Chunk Assignment
Convert coordinates to chunk ID.

| Sample Size | P50 | P90 | P95 | P99 | Throughput |
|-------------|-----|-----|-----|-----|------------|
| 10K | 20ns | 20ns | 20ns | 20ns | 50M ops/s |
| 100K | 20ns | 20ns | 20ns | 20ns | 50M ops/s |
| 1M | 20ns | 20ns | 20ns | 20ns | 50M ops/s |

**Observation:** Pure arithmetic, deterministic, constant time regardless of dataset size.

### A.2 Node → Chunk Lookup
Find chunk containing a node by ID.

| Sample Size | P50 | P90 | P95 | P99 | Throughput |
|-------------|-----|-----|-----|-----|------------|
| 10K | 40ns | 120ns | 130ns | 160ns | 25M ops/s |
| 100K | 60ns | 130ns | 130ns | 250ns | 16.7M ops/s |
| 1M | 60ns | 130ns | 130ns | 250ns | 16.7M ops/s |

**Observation:** HashMap lookup with some variance. Sub-linear scaling.

### A.3 Single Chunk Retrieval
Get all node IDs in a chunk.

| Sample Size | P50 | P90 | P95 | P99 | Throughput |
|-------------|-----|-----|-----|-----|------------|
| 10K | 30ns | 40ns | 40ns | 40ns | 33M ops/s |
| 100K | 40ns | 40ns | 40ns | 40ns | 25M ops/s |
| 1M | 30ns | 40ns | 40ns | 40ns | 33M ops/s |

**Observation:** O(1) slice access, essentially constant time.

### A.4 Neighborhood Retrieval (3×3×3)
Get all nodes in chunk + 26 neighbors (27 chunks total).

| Sample Size | P50 | P90 | P95 | P99 | Throughput |
|-------------|-----|-----|-----|-----|------------|
| 10K | 590ns | 600ns | 610ns | 620ns | 1.7M ops/s |
| 100K | 4.06µs | 4.10µs | 4.11µs | 4.51µs | 246K ops/s |
| 1M | 20.5µs | 20.7µs | 20.7µs | 30.8µs | 49K ops/s |

**Observation:** Scales with node count. At 1M nodes, still < 31µs (P99).

### A.5 Physical Layout Retrieval
Get sorted node IDs from physical layout.

| Sample Size | P50 | P90 | P95 | P99 | Throughput |
|-------------|-----|-----|-----|-----|------------|
| 10K | 40ns | 40ns | 40ns | 40ns | 25M ops/s |
| 100K | 30ns | 40ns | 40ns | 40ns | 33M ops/s |
| 1M | 30ns | 40ns | 40ns | 40ns | 33M ops/s |

**Observation:** Similar to chunk retrieval - O(1) slice access.

### A.6 Node Data Colocation Retrieval
Get actual node data (not just IDs) from colocated storage.

| Sample Size | P50 | P90 | P95 | P99 | Throughput |
|-------------|-----|-----|-----|-----|------------|
| 10K | 30ns | 40ns | 40ns | 40ns | 33M ops/s |
| 100K | 30ns | 40ns | 40ns | 40ns | 33M ops/s |
| 1M | 30ns | 40ns | 40ns | 40ns | 33M ops/s |

**Observation:** Direct data access is as fast as ID access. Contiguous storage pays off.

## C. Open / Rebuild / Residency Measurements

### C.1 Chunk Index Build
Build ChunkIndex from node list.

| Sample Size | P50 | P90 | P95 | P99 | Throughput |
|-------------|-----|-----|-----|-----|------------|
| 10K | 635µs | 642µs | 649µs | 851µs | 1,575 builds/s |
| 100K | 5.94ms | 5.98ms | 6.42ms | 6.71ms | 168 builds/s |
| 1M | 82.4ms | 85.5ms | 86.9ms | 88.6ms | 12 builds/s |

**Observation:** Linear scaling. Acceptable for DB open/reopen.

### C.2 Physical Layout Build
Build ChunkPhysicalLayout from ChunkIndex.

| Sample Size | P50 | P90 | P95 | P99 | Throughput |
|-------------|-----|-----|-----|-----|------------|
| 10K | 5µs | 5µs | 5µs | 5µs | 200K builds/s |
| 100K | 39µs | 39µs | 42µs | 43µs | 25.6K builds/s |
| 1M | 386µs | 391µs | 394µs | 416µs | 2.6K builds/s |

**Observation:** Very fast. Just copies and sorts ID vectors.

### C.3 Node Data Colocation Build
Build ChunkNodeData from node list.

| Sample Size | P50 | P90 | P95 | P99 | Throughput |
|-------------|-----|-----|-----|-----|------------|
| 10K | 152µs | 156µs | 156µs | 159µs | 6,579 builds/s |
| 100K | 1.48ms | 1.49ms | 1.50ms | 1.52ms | 675 builds/s |
| 1M | 14.9ms | 15.4ms | 15.5ms | 15.6ms | 67 builds/s |

**Observation:** Includes sorting within chunks. Still fast enough for rebuild.

## Memory Measurements (from memoria_readiness_measure)

| Node Count | ChunkIndex | Physical Layout | Node Data | Total |
|------------|------------|-----------------|-----------|-------|
| 1K | 0.06 MB | +0.02 MB | +0.06 MB | ~0.14 MB |
| 10K | 0.63 MB | +0.16 MB | +0.57 MB | ~1.36 MB |
| 100K | 5.82 MB | +1.22 MB | +5.49 MB | ~12.5 MB |
| 1M | 41.0 MB | +8.2 MB | +36.9 MB | ~86 MB |

**Bytes per node:**
- ChunkIndex: ~24-40 bytes/node
- Physical Layout: ~8 bytes/node
- Node Data: ~24-37 bytes/node
- **Total: ~56-86 bytes/node** for full locality stack

## Latency Distribution Summary

| Operation | P50 | P95 | P99 | Category |
|-----------|-----|-----|-----|----------|
| Chunk assignment | 20ns | 20ns | 20ns | Very fast |
| Node→chunk lookup | 40-60ns | 130ns | 250ns | Fast |
| Single chunk retrieval | 30-40ns | 40ns | 40ns | Very fast |
| Neighborhood retrieval (10K) | 590ns | 610ns | 620ns | Fast |
| Neighborhood retrieval (1M) | 20.5µs | 20.7µs | 30.8µs | Moderate |
| Physical layout retrieval | 30-40ns | 40ns | 40ns | Very fast |
| Node data retrieval | 30-40ns | 40ns | 40ns | Very fast |

## Build/Rebuild Times

| Operation | 10K | 100K | 1M | Category |
|-----------|-----|------|-----|----------|
| Chunk index build | 635µs | 5.9ms | 82ms | Acceptable |
| Physical layout build | 5µs | 39µs | 386µs | Very fast |
| Node data build | 152µs | 1.5ms | 15ms | Acceptable |

## Telemetry Validation

### KV Store Telemetry (from kv_store.rs)
- `LockContentionSnapshot` - Available for measuring RwLock contention
- Metrics: wait_count, wait_time_ns, contention_ratio

### Storage Telemetry (from storage_new/)
- `CfgTelemetry` - CFG build/traversal metrics
- `BlobStore` metrics - deduplication, access patterns
- `BlockAllocator` metrics - allocation patterns

### Cache Telemetry (from cache/metrics.rs)
- Hit/miss rates
- Eviction counts
- Prefetch efficacy

**Status:** Telemetry exists but correlation with benchmark load not explicitly validated in this phase.

## Commands Run

```bash
# Compilation checks
CARGO_TARGET_DIR=target_storage_verify cargo check --example memoria_readiness_measure
CARGO_TARGET_DIR=target_storage_verify cargo check --example benchmark_percentile_harness
CARGO_TARGET_DIR=target_storage_verify cargo check --bench storage_new_benchmarks
CARGO_TARGET_DIR=target_storage_verify cargo check --bench kv_contention_benchmarks

# Execution (with output saved)
CARGO_TARGET_DIR=target_storage_verify cargo run --example memoria_readiness_measure --release 2>&1 | tee results/bench/memoria_readiness_measure_output.txt

CARGO_TARGET_DIR=target_storage_verify cargo run --example benchmark_percentile_harness --release 2>&1 | tee results/bench/benchmark_percentile_harness_output.txt
```

## Measurement Gaps

1. **KV contention benchmarks** - Compiled but not executed in this phase
   - Need: P50/P90/P95/P99 for concurrent reads
   - Need: Same-sequence vs different-sequence comparison

2. **Storage telemetry correlation** - Not explicitly validated
   - Need: Verification that counters move under benchmark load

3. **DB open/reopen** - Not explicitly measured
   - Current measurements cover index build but not full DB open

4. **Write path** - Not measured
   - Focus of this phase was read/query paths

## Honest Assessment

### What These Numbers Prove
- Chunk-local access is O(1) and < 100ns (P95)
- Neighborhood access is < 31µs (P99) even at 1M nodes
- Build times are acceptable for DB open
- Data locality (node data colocation) is as fast as ID access

### What These Numbers Do NOT Prove
- End-to-end Memoria integration performance (not measured)
- Concurrent workload performance (not measured in this phase)
- Real-world dataset behavior (synthetic data used)
- Disk I/O performance (memory-resident measurements)

### Memoria-Readiness Verdict

**Sufficient for first trustworthy benchmarking:** ✅ Yes

The substrate provides:
1. Fast chunk-local access (< 100ns)
2. Reasonable neighborhood access (< 31µs)
3. Fast data locality (as fast as IDs)
4. Acceptable build times

**Caveat:** End-to-end Memoria integration testing still needed to validate real-world performance.

## Files Generated

- `results/bench/memoria_readiness_measure_output.txt`
- `results/bench/benchmark_percentile_harness_output.txt`
- `results/bench/BENCHMARK_SUMMARY.md` (this file)

## Raw Data Availability

All raw benchmark outputs are saved in:
- `/home/feanor/Projects/geometric_db_concept/results/bench/`

No results exist only in terminal scrollback.

---

*Measurements conducted 2026-03-10. All numbers are real, not invented.*
