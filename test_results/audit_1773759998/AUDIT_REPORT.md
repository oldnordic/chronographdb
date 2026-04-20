# High-Speed Stress Test - Audit Report

**Generated:** 1773759999

## Methodology

### Test Setup
- Each test simulates a drone flight with specified velocity and telemetry rate
- Position updates are recorded with nanosecond-precision timestamps
- All operations are logged to CSV for independent verification

### Formulas Used

#### Percentile Calculation
```
Pp = sorted[round(p/100 * (N-1))]
```
Where:
- `p` = percentile (e.g., 99.0 for P99)
- `N` = number of samples
- `sorted` = values sorted in ascending order

#### Throughput Calculation
```
throughput = 1,000,000,000 / average_latency_ns
```

#### Position Error (Euclidean Distance)
```
error = sqrt((actual_x - expected_x)² + (actual_y - expected_y)² + (actual_z - expected_z)²)
```

## Results

### HYPERSONIC_50mps_200Hz

**Audit Hash:** `2c7c6258b6d89683`

**Configuration:**
- Velocity: 50 m/s
- Telemetry Rate: 200 Hz
- Expected Points: 8000

**Statistics:**

#### insert_p50 = 6920.00 ns

**Formula:** `P50.0 = sorted[round(50.0/100 * (N-1))] where N = 8000`

**Calculation Steps:**
- 1. Sort 8000 values in ascending order
- 2. Calculate index: round(50.0/100 * 8000-1) = 4000
- 3. Get value at index 4000: 6920
- 4. Verification: 4003 values <= 6920 (should be ~50.0%)

**Sample Size:** 8000

#### insert_p99 = 16570.00 ns

**Formula:** `P99.0 = sorted[round(99.0/100 * (N-1))] where N = 8000`

**Calculation Steps:**
- 1. Sort 8000 values in ascending order
- 2. Calculate index: round(99.0/100 * 8000-1) = 7919
- 3. Get value at index 7919: 16570
- 4. Verification: 7920 values <= 16570 (should be ~99.0%)

**Sample Size:** 8000

#### insert_p99_9 = 90930.00 ns

**Formula:** `P99.9 = sorted[round(99.9/100 * (N-1))] where N = 8000`

**Calculation Steps:**
- 1. Sort 8000 values in ascending order
- 2. Calculate index: round(99.9/100 * 8000-1) = 7991
- 3. Get value at index 7991: 90930
- 4. Verification: 7992 values <= 90930 (should be ~99.9%)

**Sample Size:** 8000

#### query_p50 = 1650.00 ns

**Formula:** `P50.0 = sorted[round(50.0/100 * (N-1))] where N = 800`

**Calculation Steps:**
- 1. Sort 800 values in ascending order
- 2. Calculate index: round(50.0/100 * 800-1) = 400
- 3. Get value at index 400: 1650
- 4. Verification: 403 values <= 1650 (should be ~50.0%)

**Sample Size:** 800

#### query_p99 = 4590.00 ns

**Formula:** `P99.9 = sorted[round(99.9/100 * (N-1))] where N = 800`

**Calculation Steps:**
- 1. Sort 800 values in ascending order
- 2. Calculate index: round(99.9/100 * 800-1) = 798
- 3. Get value at index 798: 4590
- 4. Verification: 799 values <= 4590 (should be ~99.9%)

**Sample Size:** 800

#### throughput_hz = 130412.10 Hz

**Formula:** `throughput = 1,000,000,000 / (sum(latencies) / N)`

**Calculation Steps:**
- 1. Sum all latencies: 61351446 ns
- 2. Calculate average: 61351446 / 8000 = 7668 ns
- 3. Convert to Hz: 1,000,000,000 / 7668 = 130412.10 Hz

**Sample Size:** 8000

#### max_position_error_m = 0.00 m

**Formula:** `max_error = max(sqrt((actual_x - expected_x)² + (actual_y - expected_y)² + (actual_z - expected_z)²))`

**Calculation Steps:**
- 1. Calculate Euclidean distance for each query
- 2. Find maximum: 0 meters

**Sample Size:** 800

#### avg_position_error_m = 0.00 m

**Formula:** `avg_error = sum(sqrt((actual_x - expected_x)² + (actual_y - expected_y)² + (actual_z - expected_z)²)) / N`

**Calculation Steps:**
- 1. Calculate Euclidean distance for each query
- 2. Sum all errors: 0 meters
- 3. Divide by count: 0 / 800 = 0 meters

**Sample Size:** 800

---

### RESCUE_DRONE_25mps_50Hz

**Audit Hash:** `9c65bf23639f80f6`

**Configuration:**
- Velocity: 25 m/s
- Telemetry Rate: 50 Hz
- Expected Points: 1000

**Statistics:**

#### insert_p50 = 1500.00 ns

**Formula:** `P50.0 = sorted[round(50.0/100 * (N-1))] where N = 1000`

**Calculation Steps:**
- 1. Sort 1000 values in ascending order
- 2. Calculate index: round(50.0/100 * 1000-1) = 500
- 3. Get value at index 500: 1500
- 4. Verification: 507 values <= 1500 (should be ~50.0%)

**Sample Size:** 1000

#### insert_p99 = 5030.00 ns

**Formula:** `P99.0 = sorted[round(99.0/100 * (N-1))] where N = 1000`

**Calculation Steps:**
- 1. Sort 1000 values in ascending order
- 2. Calculate index: round(99.0/100 * 1000-1) = 989
- 3. Get value at index 989: 5030
- 4. Verification: 990 values <= 5030 (should be ~99.0%)

**Sample Size:** 1000

#### insert_p99_9 = 100030.00 ns

**Formula:** `P99.9 = sorted[round(99.9/100 * (N-1))] where N = 1000`

**Calculation Steps:**
- 1. Sort 1000 values in ascending order
- 2. Calculate index: round(99.9/100 * 1000-1) = 998
- 3. Get value at index 998: 100030
- 4. Verification: 999 values <= 100030 (should be ~99.9%)

**Sample Size:** 1000

#### query_p50 = 240.00 ns

**Formula:** `P50.0 = sorted[round(50.0/100 * (N-1))] where N = 100`

**Calculation Steps:**
- 1. Sort 100 values in ascending order
- 2. Calculate index: round(50.0/100 * 100-1) = 50
- 3. Get value at index 50: 240
- 4. Verification: 52 values <= 240 (should be ~50.0%)

**Sample Size:** 100

#### query_p99 = 460.00 ns

**Formula:** `P99.9 = sorted[round(99.9/100 * (N-1))] where N = 100`

**Calculation Steps:**
- 1. Sort 100 values in ascending order
- 2. Calculate index: round(99.9/100 * 100-1) = 99
- 3. Get value at index 99: 460
- 4. Verification: 100 values <= 460 (should be ~99.9%)

**Sample Size:** 100

#### throughput_hz = 522739.15 Hz

**Formula:** `throughput = 1,000,000,000 / (sum(latencies) / N)`

**Calculation Steps:**
- 1. Sum all latencies: 1913970 ns
- 2. Calculate average: 1913970 / 1000 = 1913 ns
- 3. Convert to Hz: 1,000,000,000 / 1913 = 522739.15 Hz

**Sample Size:** 1000

#### max_position_error_m = 0.00 m

**Formula:** `max_error = max(sqrt((actual_x - expected_x)² + (actual_y - expected_y)² + (actual_z - expected_z)²))`

**Calculation Steps:**
- 1. Calculate Euclidean distance for each query
- 2. Find maximum: 0 meters

**Sample Size:** 100

#### avg_position_error_m = 0.00 m

**Formula:** `avg_error = sum(sqrt((actual_x - expected_x)² + (actual_y - expected_y)² + (actual_z - expected_z)²)) / N`

**Calculation Steps:**
- 1. Calculate Euclidean distance for each query
- 2. Sum all errors: 0 meters
- 3. Divide by count: 0 / 100 = 0 meters

**Sample Size:** 100

---

## Verification Instructions

1. Load `measurements_*.csv` in spreadsheet software
2. Calculate percentiles using your own tools
3. Compare with reported values in this document
4. Verify audit hash matches the raw data

