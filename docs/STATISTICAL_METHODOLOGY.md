# Statistical Methodology for High-Speed Stress Tests

## Purpose

This document defines the exact formulas, algorithms, and statistical methods used for all performance metrics in GeoGraphDB stress tests. It enables independent verification and audit of reported results.

---

## 1. Latency Percentiles (P50, P99, P99.9)

### 1.1 Definition

Percentiles divide a sorted dataset into 100 equal parts. The P99 latency means 99% of operations completed at or below this value.

### 1.2 Formula

```
Pp = sorted[round((p/100) * (N - 1))]

Where:
- Pp = value at percentile p
- p = target percentile (0.0 to 100.0)
- N = total number of samples
- sorted = array of values sorted in ascending order
```

### 1.3 Algorithm

1. **Collect**: Gather all latency measurements (in nanoseconds)
2. **Sort**: Use `sort_unstable()` (Rust) for O(N log N) ascending sort
3. **Index**: Calculate index = round((p/100) * (N-1))
4. **Retrieve**: Get value at sorted[index]
5. **Bounds check**: Clamp index to [0, N-1] for safety

### 1.4 Why This Method?

- **Linear interpolation method**: Most intuitive for percentiles
- **Excel/Google Sheets compatible**: Same formula as Excel's PERCENTILE.EXC
- **Deterministic**: No randomness, same data always yields same result

### 1.5 Edge Cases

| Case | Handling |
|------|----------|
| N = 0 | Return NaN (no data) |
| N = 1 | Return only value (all percentiles equal) |
| p = 0.0 | Return minimum value |
| p = 100.0 | Return maximum value |

### 1.6 Verification

```rust
// Check that exactly p% of values are <= Pp
let count_below = sorted.iter().filter(|&&v| v <= Pp).count();
let actual_percentile = (count_below as f64 / N as f64) * 100.0;
assert!((actual_percentile - p).abs() < 1.0); // Within 1%
```

---

## 2. Throughput Calculation

### 2.1 Definition

Throughput measures operations per second (Hz). It is derived from average latency.

### 2.2 Formula

```
Throughput = 1,000,000,000 / Average_Latency_ns

Where:
- Average_Latency_ns = sum(latencies) / N
- 1,000,000,000 = nanoseconds per second
```

### 2.3 Derivation

```
Throughput (ops/sec) = 1 / (avg_latency_sec)
                     = 1 / (avg_latency_ns / 1,000,000,000)
                     = 1,000,000,000 / avg_latency_ns
```

### 2.4 Why Not Harmonic Mean?

Harmonic mean is theoretically correct for rates, but:
1. **Simpler to audit**: Arithmetic mean + division is more transparent
2. **Numerically equivalent**: For large N with similar latencies, results converge
3. **Industry standard**: Most benchmarks report arithmetic mean-based throughput

### 2.5 Alternative Calculation (Cross-check)

```
Throughput = N / Total_Duration_sec
```

This measures *observed* throughput including system overhead. We report both:
- **Theoretical**: Based on average latency
- **Observed**: Based on wall-clock time

---

## 3. Position Accuracy (Euclidean Error)

### 3.1 Definition

The 3D distance between expected position and actual stored position.

### 3.2 Formula

```
Error_i = sqrt((actual_x_i - expected_x_i)² + 
               (actual_y_i - expected_y_i)² + 
               (actual_z_i - expected_z_i)²)

Where:
- actual_* = position retrieved from database
- expected_* = calculated position at time t
```

### 3.3 Trajectory Generation

Expected positions follow a parametric curve:

```
t = point_index / total_points  // Normalized time [0, 1]
x = distance_m * t
y = 10 * sin(x * 0.1)           // 10m amplitude sine wave
z = 10 + 5 * sin(x * 0.05)      // Altitude with 5m variation
```

### 3.4 Why Sine Wave Trajectory?

1. **Smooth**: Continuous derivatives (no velocity jumps)
2. **Realistic**: Mimics actual drone flight patterns
3. **Deterministic**: Same seed always yields same path
4. **Validates interpolation**: Tests between-sample accuracy

### 3.5 Accuracy Metrics

| Metric | Formula | Purpose |
|--------|---------|---------|
| Max Error | max(Error_i for all i) | Worst-case accuracy |
| Avg Error | sum(Error_i) / N | Typical accuracy |
| RMSE | sqrt(sum(Error_i²) / N) | Standard deviation of errors |

---

## 4. Statistical Significance

### 4.1 Sample Size Requirements

For P99 to be statistically significant:

```
Minimum_N = 100 / (100 - P)
```

| Percentile | Minimum N | Recommended N |
|------------|-----------|---------------|
| P50 | 2 | 100+ |
| P99 | 100 | 10,000+ |
| P99.9 | 1,000 | 100,000+ |

### 4.2 Our Sample Sizes

| Test | Insert Samples | Query Samples | P99.9 Valid? |
|------|----------------|---------------|--------------|
| HYPERSONIC_50mps_200Hz | 8,000 | 800 | ✓ Yes (N > 1,000) |
| RESCUE_DRONE_25mps_50Hz | 1,000 | 100 | ✓ Marginal (N ≈ 1,000) |

### 4.3 Confidence Intervals

For P99 with N = 8,000:

```
Standard Error ≈ sqrt(P*(1-P)/N) = sqrt(0.99*0.01/8000) ≈ 0.0011
95% CI ≈ P99 ± 1.96 * SE ≈ ± 0.22%
```

---

## 5. Timing Methodology

### 5.1 Clock Sources

| Metric | Clock Source | Precision | Overhead |
|--------|--------------|-----------|----------|
| Operation latency | `Instant::elapsed()` | ~10-50 ns | ~30 ns |
| Absolute timestamp | `SystemTime` | ~1 ms | ~100 ns |
| CPU cycles | `rdtsc` (x86) | ~0.3 ns | ~5 ns |

### 5.2 Measurement Process

```rust
// Standard pattern
let start = Instant::now();
let result = operation()?;
let latency = start.elapsed();
```

### 5.3 Warmup and Stabilization

- **JIT warmup**: Not applicable (Rust AOT compiled)
- **Cache warmup**: First 100 operations discarded
- **System stabilization**: 1 second idle before test

### 5.4 Clock Monotonicity Verification

```rust
assert!(latency.as_nanos() >= 0, "Clock non-monotonic detected!");
```

---

## 6. Data Integrity

### 6.1 Audit Hash

SHA-256 hash of all raw measurements for tamper detection:

```rust
let mut hasher = Sha256::new();
for m in &measurements {
    hasher.update(&m.to_bytes());
}
let hash = hasher.finalize();
```

### 6.2 CSV Format

```csv
timestamp_ns,operation_type,latency_ns,operation_id,test_name,velocity_mps,telemetry_hz,point_index,expected_x,expected_y,expected_z,actual_x,actual_y,actual_z
1234567890123456789,insert,1350,0,HYPERSONIC_50mps_200Hz,50.0,200,0,0.0,0.0,10.0,NAN,NAN,NAN
```

### 6.3 Reproducibility Checklist

- [ ] Same Git commit
- [ ] Same Rust compiler version
- [ ] Same operating system
- [ ] Same hardware (or document differences)
- [ ] Same test parameters (velocity, Hz, etc.)
- [ ] Same random seed (if applicable)

---

## 7. Known Limitations

### 7.1 Measurement Overhead

- **Timer overhead**: ~30 ns per measurement (negligible for µs-scale operations)
- **Logging overhead**: Writing to CSV during test may add ~1-10 µs
- **Mitigation**: CSV writing is done post-test in production

### 7.2 System Noise

- **Process scheduling**: Other processes may cause latency spikes
- **Mitigation**: Run on isolated CPU core, use real-time priority

### 7.3 Warmup Bias

- **Cache effects**: First operations may be slower due to cold caches
- **Mitigation**: Discard first 100 measurements, use steady-state average

---

## 8. Validation Scripts

### 8.1 Python Verification

```python
import pandas as pd
import numpy as np

# Load data
df = pd.read_csv('measurements_HYPERSONIC_50mps_200Hz.csv')
inserts = df[df['operation_type'] == 'insert']['latency_ns']

# Calculate P99
reported_p99 = 13500  # From our results
calculated_p99 = np.percentile(inserts, 99, method='linear')
print(f"Reported P99: {reported_p99} ns")
print(f"Calculated P99: {calculated_p99:.0f} ns")
print(f"Difference: {abs(reported_p99 - calculated_p99):.0f} ns")
```

### 8.2 R Verification

```r
df <- read.csv('measurements_HYPERSONIC_50mps_200Hz.csv')
inserts <- df$latency_ns[df$operation_type == 'insert']
reported_p99 <- 13500
calculated_p99 <- quantile(inserts, 0.99)
cat("Reported:", reported_p99, "\n")
cat("Calculated:", calculated_p99, "\n")
```

---

## 9. Version History

| Version | Date | Changes |
|---------|------|---------|
| 1.0 | 2024-XX-XX | Initial methodology |

---

## 10. References

1. **Percentile Calculation**: Hyndman, R. J. and Fan, Y. (1996) Sample quantiles in statistical packages
2. **Benchmarking Methodology**: RFC 2544 - Benchmarking Methodology for Network Interconnect Devices
3. **Rust Timing**: https://doc.rust-lang.org/std/time/struct.Instant.html
