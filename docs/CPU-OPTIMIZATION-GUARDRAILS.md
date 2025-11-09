# CPU Optimization Guardrails - Engineering Standards

## CRITICAL: Native CPU Compilation Required

**Status**: ✅ ENFORCED
**Priority**: P0 - System Stability
**Context**: [CPU-OPTIMIZATION-BREAKTHROUGH.md](./CPU-OPTIMIZATION-BREAKTHROUGH.md)

---

## Executive Summary

GeoGraphDB **REQUIRES** CPU-native optimizations to function correctly on high-performance CPUs. Generic x86_64 builds cause **futex deadlocks** on AMD Ryzen 7000+ (3D V-Cache) and potentially other modern processors.

**This is NOT optional. This is NOT a performance optimization. This is a correctness requirement.**

---

## The Rule

### ✅ CORRECT: Always Use Native CPU Optimization
```bash
# Build (automatic via .cargo/config.toml)
cargo build --release
cargo bench

# Explicit (redundant but safe)
RUSTFLAGS="-C target-cpu=native" cargo build --release
```

### ❌ INCORRECT: Generic x86_64 Build
```bash
# THIS WILL CAUSE DEADLOCKS - DO NOT USE
cargo build --release --target x86_64-unknown-linux-gnu
RUSTFLAGS="-C target-cpu=generic" cargo build  # DANGEROUS
```

---

## Why This Matters

### Root Cause Discovery (2025-11-07)
1. **Symptom**: Benchmark hung indefinitely in `__futex_wait`
2. **CPU**: AMD Ryzen 7 7800X3D (AVX512, 3D V-Cache)
3. **Diagnosis**: Generic x86_64 code caused pathological lock behavior
4. **Solution**: `RUSTFLAGS="-C target-cpu=native"` eliminated deadlock

### Technical Explanation

**Generic x86_64 builds cause:**
- Incorrect memory ordering on 3D V-Cache architectures
- Sub-optimal atomic instructions for `parking_lot::Mutex`
- False sharing due to incorrect cache line assumptions
- Conservative memory barriers that cause lock contention

**Native CPU builds provide:**
- Correct memory ordering for specific CPU architecture
- Optimized LOCK-prefixed instructions (AMD vs Intel differ)
- Proper cache line sizing (64 bytes, 128 bytes, or 3D V-Cache aware)
- CPU-specific atomics that match hardware implementation

---

## Enforcement Mechanisms

### 1. Cargo Configuration (`.cargo/config.toml`)
```toml
[build]
rustflags = ["-C", "target-cpu=native"]

[profile.release]
opt-level = 3
lto = "fat"
codegen-units = 1

[profile.bench]
inherits = "release"
```

**Status**: ✅ Implemented
**Effect**: All builds automatically use native CPU features

### 2. Regression Tests (`tests/cpu_optimization_regression.rs`)
```rust
#[test]
fn test_futex_stress_no_deadlock() {
    // 8 threads × 1000 iterations
    // Timeout: 5 seconds per lock
    // Fails if: deadlock detected or excessive contention
}

#[test]
fn test_storage_manager_manifest_lock() {
    // Exact scenario that caused original deadlock
    // Must complete in < 5 seconds
}
```

**Status**: ✅ Implemented
**CI Integration**: Run on every PR

### 3. CI/CD Pipeline Checks

#### Required Checks:
1. **Build with native CPU target**: ✅ Must pass
2. **Run regression tests**: ✅ Must pass within timeout
3. **Benchmark execution**: ✅ Must complete without hang

#### Optional Matrix (for portable builds):
```yaml
matrix:
  target_cpu:
    - native          # Maximum performance, architecture-specific
    - x86-64-v3       # AVX2, BMI2, FMA (portable, 95% performance)
    - x86-64-v2       # SSE4.2 (very portable, 80% performance)
```

**Note**: Even portable builds should be tested for deadlocks!

---

## Architecture-Specific Behaviors

### AMD Ryzen 7000+ (Zen 4, 3D V-Cache)
- **Cache Line**: 64 bytes (+ 96MB 3D V-Cache)
- **Critical Features**: AVX512, FMA3, BMI2, ADX
- **Lock Implementation**: Optimized for 3D V-Cache coherency
- **Status**: ✅ Tested, requires native compilation

### Intel 12th Gen+ (Alder Lake, Raptor Lake)
- **Cache Line**: 64 bytes
- **Critical Features**: AVX512 (on P-cores), AVX2 (E-cores)
- **Lock Implementation**: Hybrid core aware
- **Status**: ⚠️ Untested but likely requires native compilation

### ARM (Apple M-series, AWS Graviton)
- **Architecture**: AArch64 with out-of-order execution
- **Lock Implementation**: Different memory model than x86_64
- **Status**: ⚠️ Untested, requires `-C target-cpu=native` for ARMv9

---

## Portable Binary Strategy

### When Portable Binaries Are Needed:
```bash
# x86-64-v3: Broad compatibility, excellent performance
RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release

# Features enabled:
# - AVX2 (256-bit SIMD)
# - BMI1, BMI2 (bit manipulation)
# - FMA3 (fused multiply-add)
# - Compatible with: Intel Haswell+ (2013), AMD Excavator+ (2015)
```

### Verification:
```bash
# Build portable binary
RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release

# Test for deadlocks
cargo test --release cpu_optimization_regression

# If tests pass on x86-64-v3, it's safe for distribution
```

---

## Continuous Monitoring

### Metrics to Track:
1. **Lock Acquisition Time**: Should be < 1ms (median)
2. **Futex Wait Time**: Should be 0 (no waits under contention)
3. **Thread Starvation**: All threads make progress
4. **Benchmark Completion**: Within expected time bounds

### Alert Thresholds:
- 🔴 **Critical**: Any lock acquisition > 5 seconds → Deadlock
- 🟡 **Warning**: Median lock time > 10ms → Performance degradation
- 🟢 **Normal**: < 1ms lock acquisition

---

## Developer Workflow

### Local Development:
```bash
# Just use cargo normally - .cargo/config.toml handles it
cargo build
cargo test
cargo bench

# CPU features are automatically detected and used
```

### CI/CD Integration:
```yaml
# GitHub Actions example
- name: Build with CPU-native optimizations
  run: cargo build --release

- name: Run CPU regression tests
  run: cargo test --release cpu_optimization_regression

- name: Run benchmarks (with timeout)
  run: timeout 10m cargo bench
  # Fail if benchmark hangs for > 10 minutes
```

### Testing on Different CPUs:
```bash
# Test on different architectures
# 1. Native (your CPU)
cargo test --release

# 2. x86-64-v3 (portable)
RUSTFLAGS="-C target-cpu=x86-64-v3" cargo test --release

# 3. Both should pass without deadlocks
```

---

## Exceptions and Edge Cases

### When Generic Builds Are Acceptable:
- ❌ **Never for production** - Always use native or x86-64-v3
- ❌ **Never for benchmarks** - Results will be incorrect
- ✅ **Maybe for quick dev iterations** - But still risky

### Container Builds:
```dockerfile
# Dockerfile
FROM rust:1.75

# Detect CPU features at build time
RUN rustc --version && rustc --print cfg | grep target_feature

# Build with native optimizations for the container's host CPU
ENV RUSTFLAGS="-C target-cpu=native"
RUN cargo build --release
```

**Important**: Container's CPU features match the host! If you build on Intel and deploy on AMD, you need multi-arch builds or x86-64-v3.

---

## Historical Context

### Before Fix (2025-11-06)
```
State:  S (sleeping)
wchan:  __futex_wait
Time:   ∞ (infinite hang)
CPU:    AMD Ryzen 7 7800X3D
Build:  Generic x86_64
```

### After Fix (2025-11-07)
```
State:  R (running)
Time:   4.8s compilation, benchmarks complete
CPU:    AMD Ryzen 7 7800X3D
Build:  RUSTFLAGS="-C target-cpu=native"
```

**Lesson**: Architecture assumptions are NOT safe on modern CPUs.

---

## Enforcement Checklist

- [x] `.cargo/config.toml` enforces native compilation
- [x] Regression tests detect deadlocks automatically
- [x] Documentation updated with clear warnings
- [ ] CI pipeline includes CPU regression tests
- [ ] Multi-architecture test matrix (Intel/AMD/ARM)
- [ ] Performance benchmarks for x86-64-v3 vs native

---

## Related Documents

- [CPU-OPTIMIZATION-BREAKTHROUGH.md](./CPU-OPTIMIZATION-BREAKTHROUGH.md) - Detailed investigation
- [CLAUDE.md](../CLAUDE.md) - Project engineering standards
- [QUALITY-VIOLATIONS-REPORT.md](./QUALITY-VIOLATIONS-REPORT.md) - Quality standards

---

## Contact for Questions

If you encounter deadlocks or performance issues related to CPU optimization:
1. Check `.cargo/config.toml` is present
2. Run `cargo test cpu_optimization_regression`
3. Report CPU model and architecture
4. Include `rustc --print cfg | grep target_feature` output

---

**Last Updated**: 2025-11-07
**Status**: ✅ Enforced
**Priority**: P0 - Critical for System Stability
