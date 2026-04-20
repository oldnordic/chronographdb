# Hard Truth Stress Test Report

**Multi-Entity Chaos Validation with Full Audit Trail**

## Executive Summary

| Test | Entities | Trajectory | Insert P99 | Jitter | 3σ Outliers |
|------|----------|------------|------------|--------|-------------|
| single_entity_smooth | 1 | sine | 6 µs | 250.2% | 9 |
| single_entity_chaos | 1 | random_walk | 5 µs | 194.7% | 5 |
| multi_entity_10 | 10 | brownian | 3 µs | 271.7% | 14 |
| multi_entity_100 | 100 | brownian | 3 µs | 391.3% | 18 |
| n_body_orbital | 100 | n_body | 3 µs | 751.5% | 4 |

## Hardware Configuration

- **CPU:** AMD Ryzen 7 7800X3D 8-Core Processor
- **Cores:** 8
- **OS:** CachyOS
- **Kernel:** 6.18.17-1-cachyos-lts
- **CPU Isolation:** false
- **Thermal Throttling:** false

## Statistical Formulas

- **P99:** `sorted[round(0.99 * (N-1))]`
- **Std Dev:** `sqrt(sum((x - mean)^2) / (n-1))`
- **Jitter:** `std_dev / mean`
- **Outlier Detection:** `abs(x - mean) > 3 * std_dev`

## Detailed Results

### single_entity_smooth

**Configuration:**
- Entities: 1
- Trajectory: sine
- Velocity: 50 m/s
- Telemetry: 200 Hz
- Total Points: 2000

**Insert Latency:**
- P50: 2 µs
- P99: 6 µs
- Mean: 2.1 µs
- Std Dev: 5.4 µs
- Jitter: 250.2%
- 3σ Outliers: 9
- 5σ Outliers: 5

**Contention:**
- Lock Contention Detected: true
- Ops/sec: 370795

---

### single_entity_chaos

**Configuration:**
- Entities: 1
- Trajectory: random_walk
- Velocity: 50 m/s
- Telemetry: 200 Hz
- Total Points: 2000

**Insert Latency:**
- P50: 2 µs
- P99: 5 µs
- Mean: 2.5 µs
- Std Dev: 4.9 µs
- Jitter: 194.7%
- 3σ Outliers: 5
- 5σ Outliers: 5

**Contention:**
- Lock Contention Detected: true
- Ops/sec: 328405

---

### multi_entity_10

**Configuration:**
- Entities: 10
- Trajectory: brownian
- Velocity: 25 m/s
- Telemetry: 100 Hz
- Total Points: 1000

**Insert Latency:**
- P50: 1 µs
- P99: 3 µs
- Mean: 1.2 µs
- Std Dev: 3.3 µs
- Jitter: 271.7%
- 3σ Outliers: 14
- 5σ Outliers: 12

**Contention:**
- Lock Contention Detected: true
- Ops/sec: 640107

---

### multi_entity_100

**Configuration:**
- Entities: 100
- Trajectory: brownian
- Velocity: 10 m/s
- Telemetry: 50 Hz
- Total Points: 500

**Insert Latency:**
- P50: 0 µs
- P99: 3 µs
- Mean: 0.8 µs
- Std Dev: 3.3 µs
- Jitter: 391.3%
- 3σ Outliers: 18
- 5σ Outliers: 13

**Contention:**
- Lock Contention Detected: true
- Ops/sec: 923409

---

### n_body_orbital

**Configuration:**
- Entities: 100
- Trajectory: n_body
- Velocity: 0 m/s
- Telemetry: 1 Hz
- Total Points: 10

**Insert Latency:**
- P50: 0 µs
- P99: 3 µs
- Mean: 0.7 µs
- Std Dev: 5.6 µs
- Jitter: 751.5%
- 3σ Outliers: 4
- 5σ Outliers: 4

**Contention:**
- Lock Contention Detected: true
- Ops/sec: 885622

---


## Verification

Each JSON file includes:
- Complete raw measurements
- Hardware telemetry
- Statistical formulas
- SHA-256 hash for immutability

To verify:
```bash
python3 verify_hard_truth.py hard_truth_*.json
```
