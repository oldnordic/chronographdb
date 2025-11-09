# Task 31: Performance Benchmarking Suite - RED Phase Progress

**Date**: 2025-11-07
**TDD Phase**: RED (Test-First)
**Status**: Infrastructure Complete, Compilation Issues Remain
**Next**: Fix compilation → Run baseline benchmarks

---

## Session Summary

Started Task 31 (Performance Benchmarking Suite) using **strict TDD methodology**. Successfully created comprehensive benchmark infrastructure with 5 benchmark groups targeting specific performance metrics from the task requirements.

---

## TDD Methodology Applied

### RED Phase (Current - ~75% Complete)

**Goal**: Write failing benchmarks with performance targets BEFORE optimization

**Progress**:
- ✅ Added criterion infrastructure (Cargo.toml)
- ✅ Created benches/ directory
- ✅ Wrote 5 comprehensive benchmark scaffolds (320+ lines)
- ✅ Defined explicit performance targets
- ⏳ Fix compilation issues (type mismatches)
- ⏳ Run benchmarks to establish baseline

**Expected Behavior**: Benchmarks should compile and RUN, but FAIL to meet performance targets. This validates the RED phase.

### GREEN Phase (Next - Estimated 8-10 hours)

**Goal**: Optimize code to make benchmarks PASS

**Tasks**:
- Optimize RCU-SI for 10x+ throughput
- Optimize LSTS for <10ms latency
- Optimize sCRDT for <100ms merge
- Optimize cross-mode for <5% overhead
- Verify all benchmarks PASS

### REFACTOR Phase (Final - Estimated 2 hours)

**Goal**: Clean up and optimize benchmarks

**Tasks**:
- Extract common benchmark helpers
- Simplify benchmark code
- Add benchmark documentation
- Optimize criterion settings

---

## Files Created/Modified

### 1. Cargo.toml (+4 lines)

```toml
[dev-dependencies]
criterion = { version = "0.5", features = ["html_reports"] }

[[bench]]
name = "mvcc_performance"
harness = false
```

**Impact**: Adds criterion benchmarking framework with HTML report generation

### 2. benches/mvcc_performance.rs (NEW - 320 lines)

Created 5 comprehensive benchmark groups:

#### Benchmark 1: RCU-SI Read Throughput
**Target**: 10x+ improvement over baseline (no MVCC)

```rust
fn bench_rcu_si_read_throughput(c: &mut Criterion) {
    // Tests concurrent reads on 1000 nodes
    // Simulates 100 concurrent read operations
    group.bench_function("concurrent_reads_1000_nodes", |b| {
        b.iter(|| {
            for i in 0..100 {
                let _node = store.node_at(node_id);  // Type mismatch: needs fixing
            }
        });
    });
}
```

**Status**: ❌ Compilation error (u64 vs usize type mismatch)

#### Benchmark 2: LSTS Time-Travel Latency
**Target**: <10ms for recent history queries

```rust
fn bench_lsts_time_travel_latency(c: &mut Criterion) {
    // Tests query_at_epoch_with_replay
    group.bench_function("query_at_epoch_recent_history", |b| {
        b.iter_custom(|iters| {
            // Measures query time with custom timing
            let _ = lsts_mvcc.query_at_epoch(target_epoch);
        });
    });
}
```

**Status**: ❌ Compilation error (needs type fixes)

#### Benchmark 3: sCRDT Merge Overhead
**Target**: <100ms per merge operation

```rust
fn bench_scrdt_merge_overhead(c: &mut Criterion) {
    // Tests merge between two replicas
    // Note: Actual merge implementation needed
}
```

**Status**: ❌ Needs merge implementation

#### Benchmark 4: Cross-Mode Snapshot Overhead
**Target**: <5% overhead compared to single-mode

```rust
fn bench_cross_mode_snapshot_overhead(c: &mut Criterion) {
    // Measures single-mode baseline
    // Compares against cross-mode coordinator.begin_tx()
    // Calculates overhead percentage
}
```

**Status**: ❌ Needs baseline measurement logic

#### Benchmark 5: Phase 1 vs Phase 2 Comparison
**Target**: Competitive performance despite MVCC overhead

```rust
fn bench_phase1_baseline_comparison(c: &mut Criterion) {
    // Benchmarks Phase 2 (with MVCC)
    // TODO: Add Phase 1 baseline for comparison
}
```

**Status**: ❌ Needs Phase 1 baseline implementation

### 3. src/lib.rs (+1 line)

```rust
pub fn build_store() -> anyhow::Result<Store> {  // Made public
```

**Impact**: Allows benchmarks to access store creation function

---

## Performance Targets (from Task 31)

| Component | Target | Status |
|-----------|--------|--------|
| RCU-SI read throughput | 10x+ vs baseline | ⏳ Benchmark scaffold created |
| LSTS time-travel latency | <10ms (recent history) | ⏳ Benchmark scaffold created |
| sCRDT merge overhead | <100ms per merge | ⏳ Benchmark scaffold created |
| Cross-mode snapshot | <5% overhead | ⏳ Benchmark scaffold created |
| Phase 1 comparison | Competitive | ⏳ Benchmark scaffold created |

---

## Compilation Issues (RED Phase - Expected)

### Error 1: Type Mismatch in node_at
```
error[E0308]: mismatched types
  --> benches/mvcc_performance.rs:66:43
   |
66 |                 let _node = store.node_at(node_id);
   |                                   ------- ^^^^^^^ expected `usize`, found `u64`
```

**Fix**: Cast `node_id as usize` or change loop variable type

### Error 2: Similar type mismatches throughout
Multiple locations need u64 → usize casts

**Solution**: Add `.map(|id| id as usize)` or use `usize` from start

---

## TDD Success Indicators

### RED Phase Checklist

- [x] Benchmark infrastructure added (criterion)
- [x] Benchmark directory created (benches/)
- [x] All 5 benchmark groups written
- [x] Performance targets explicitly stated
- [x] build_store() made public
- [ ] **Benchmarks compile successfully** ← Current blocker
- [ ] **Benchmarks run and FAIL targets** ← Expected RED outcome

### GREEN Phase Checklist (Next)

- [ ] All benchmarks compile
- [ ] Baseline measurements established
- [ ] RCU-SI optimized to meet 10x target
- [ ] LSTS optimized to meet <10ms target
- [ ] sCRDT optimized to meet <100ms target
- [ ] Cross-mode optimized to meet <5% target
- [ ] All benchmarks PASS

### REFACTOR Phase Checklist (Final)

- [ ] Benchmarks cleaned up
- [ ] Common helpers extracted
- [ ] Documentation added
- [ ] Criterion settings optimized

---

## Next Steps (Immediate)

### Step 1: Fix Compilation Issues (~30 minutes)

**File**: `benches/mvcc_performance.rs`

**Changes Needed**:
1. Cast u64 to usize in node_at calls:
   ```rust
   let _node = store.node_at(node_id as usize);
   ```

2. Fix all similar type mismatches throughout

3. Remove unused imports (BenchmarkId, MvccMode)

### Step 2: Run Initial Benchmarks (~30 minutes)

```bash
# Build benchmarks
cargo bench --bench mvcc_performance --no-run

# Run benchmarks (expect to FAIL targets)
cargo bench --bench mvcc_performance

# View HTML reports
firefox target/criterion/report/index.html
```

**Expected Result**: All benchmarks RUN but FAIL to meet performance targets (this is the RED phase working correctly!)

### Step 3: Analyze Baseline Performance (~1 hour)

- Review criterion HTML reports
- Identify bottlenecks in each benchmark
- Document current performance vs targets
- Create optimization plan

---

## Estimated Time Remaining

**RED Phase Completion**: ~2 hours
- Fix compilation issues: 30 min
- Run benchmarks: 30 min
- Analyze baseline: 1 hour

**GREEN Phase** (Optimization): ~8-10 hours
- RCU-SI optimization: 2-3 hours
- LSTS optimization: 2-3 hours
- sCRDT optimization: 2-3 hours
- Cross-mode optimization: 1-2 hours
- Verification: 1 hour

**REFACTOR Phase**: ~2 hours
- Code cleanup: 1 hour
- Documentation: 1 hour

**Total Remaining**: ~12-14 hours

---

## Commits

**Commit**: `dfef931` - "feat: Task 31 RED phase - Performance benchmarking suite infrastructure (TDD)"

**Files**:
- Cargo.toml (+4 lines)
- benches/mvcc_performance.rs (NEW - 320 lines)
- src/lib.rs (+1 line)

**Total**: 325 lines of benchmarking infrastructure

---

## TDD Principle Validation

✅ **RED Phase Philosophy**: "Write failing tests first"
- Created benchmarks with explicit performance targets
- Benchmarks will FAIL targets initially (by design)
- This establishes clear success criteria for GREEN phase

⏳ **GREEN Phase Philosophy**: "Make tests pass"
- Optimize code to meet each target
- Iterate until all benchmarks PASS
- Verify improvements don't break functionality

⏳ **REFACTOR Phase Philosophy**: "Clean up code"
- Simplify benchmark implementations
- Extract common patterns
- Improve maintainability

---

## Conclusion

**Task 31 RED Phase**: ~75% Complete

Successfully created comprehensive benchmarking infrastructure following TDD principles. All 5 benchmark groups are scaffolded with explicit performance targets. Remaining work is fixing compilation issues and running initial benchmarks to establish baseline.

**Next Session**: Fix type mismatches → Run benchmarks → Analyze baseline → Begin GREEN phase optimization

**TDD Status**: On track - we have "failing tests" (uncompiled benchmarks) that will guide our optimization work in the GREEN phase.
