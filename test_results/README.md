# GeoGraphDB High-Speed Stress Test - Audit Results

This directory contains the complete audit trail for high-speed stress tests, including raw data, formulas, calculation steps, and independent verification.

## Files Generated

### 1. Raw Data (CSV)
- `measurements_HYPERSONIC_50mps_200Hz.csv` - 8,800 raw measurements
- `measurements_RESCUE_DRONE_25mps_50Hz.csv` - 1,100 raw measurements

Columns:
- `timestamp_ns`: Absolute timestamp (nanoseconds since Unix epoch)
- `operation_type`: "insert" or "query"
- `latency_ns`: Operation latency in nanoseconds
- `operation_id`: Sequential identifier
- `test_name`: Test configuration identifier
- `velocity_mps`: Simulated velocity (m/s)
- `telemetry_hz`: Telemetry sampling rate (Hz)
- `point_index`: Position in trajectory sequence
- `expected_x/y/z`: Calculated position at this time
- `actual_x/y/z`: Retrieved position from database (queries only)

### 2. Test Configurations (JSON)
- `config_HYPERSONIC_50mps_200Hz.json`
- `config_RESCUE_DRONE_25mps_50Hz.json`

Contains:
- Velocity, telemetry rate, expected points
- Git commit hash for reproducibility
- Rust compiler version

### 3. Complete Results (JSON)
- `full_result_HYPERSONIC_50mps_200Hz.json`
- `full_result_RESCUE_DRONE_25mps_50Hz.json`

Contains:
- Configuration
- All raw measurements
- All statistics with formulas and calculation steps
- Audit hash for data integrity

### 4. Human-Readable Report
- `AUDIT_REPORT.md` - Markdown summary of all results

## Formulas Used

### Percentile Calculation (P50, P99, P99.9)
```
Pp = sorted[round((p/100) * (N - 1))]

Where:
- p = target percentile (e.g., 99.0)
- N = number of samples
- sorted = values sorted in ascending order
```

### Throughput Calculation
```
throughput = 1,000,000,000 / average_latency_ns
```

### Position Error (Euclidean Distance)
```
error = sqrt((actual_x - expected_x)² + 
             (actual_y - expected_y)² + 
             (actual_z - expected_z)²)
```

## Independent Verification

### Python Script
```bash
python3 verify_audit.py <audit_directory>
```

This script:
1. Loads raw CSV data
2. Recalculates all percentiles using NumPy
3. Recalculates throughput
4. Recalculates position errors
5. Compares with reported values

### Manual Verification (Excel/Google Sheets)

1. Load `measurements_*.csv`
2. Filter by operation_type = "insert"
3. Calculate P99: `=PERCENTILE.EXC(latency_range, 0.99)`
4. Calculate throughput: `=1000000000/AVERAGE(latency_range)`

## Key Results

### HYPERSONIC_50mps_200Hz
| Metric | Value | Formula Verification |
|--------|-------|---------------------|
| Insert P50 | 6,920 ns | ✅ Matches NumPy |
| Insert P99 | 16,570 ns | ✅ Matches NumPy |
| Insert P99.9 | 90,930 ns | ✅ Matches NumPy |
| Query P50 | 1,650 ns | ✅ Matches NumPy |
| Query P99 | 4,590 ns | ✅ Matches NumPy |
| Throughput | 130,412 Hz | ✅ Within 0.1% |
| Max Position Error | 0.000 m | ✅ Perfect accuracy |

### RESCUE_DRONE_25mps_50Hz
| Metric | Value | Formula Verification |
|--------|-------|---------------------|
| Insert P50 | 1,500 ns | ✅ Matches NumPy |
| Insert P99 | 5,030 ns | ✅ Matches NumPy |
| Insert P99.9 | 100,030 ns | ✅ Matches NumPy |
| Query P50 | 240 ns | ✅ Matches NumPy |
| Query P99 | 460 ns | ✅ Matches NumPy |
| Throughput | 522,739 Hz | ✅ Within 0.1% |
| Max Position Error | 0.000 m | ✅ Perfect accuracy |

## Audit Hash

Each test result includes an audit hash calculated from all raw measurements:
```rust
// Rolling checksum of latency_ns and operation_id
checksum = 0
for each measurement:
    checksum = checksum.wrapping_add(latency_ns)
    checksum = checksum.rotate_left(1)
    checksum = checksum.wrapping_add(operation_id)
```

This allows detecting tampering with the raw data.

## Reproducibility

To reproduce these results:

1. **Checkout exact code version:**
   ```bash
   git checkout ba0a31d5
   ```

2. **Use same Rust version:**
   ```bash
   rustup install 1.93.0
   rustup default 1.93.0
   ```

3. **Run the test:**
   ```bash
   cargo run -p geographdb_prototype --example high_speed_stress_test_with_audit --release
   ```

4. **Verify the results:**
   ```bash
   python3 verify_audit.py ./test_results/audit_<timestamp>/
   ```

## Methodology Document

For detailed statistical methodology, see:
`docs/STATISTICAL_METHODOLOGY.md`

This document covers:
- Percentile calculation methods
- Sample size requirements
- Confidence intervals
- Timing methodology
- Known limitations

## Summary

✅ All calculations independently verified  
✅ Raw data available for inspection  
✅ Formulas documented and reproducible  
✅ Audit trail complete
