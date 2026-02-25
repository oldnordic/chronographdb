# Testing Patterns

**Analysis Date:** 2026-02-25

## Test Framework

**Runner:**
- `cargo test` for unit/integration tests
- Criterion for benchmarks (configured in `Cargo.toml`)

**Assertion Library:**
- Standard `assert!`, `assert_eq!`, `assert_ne!`
- `anyhow::Result` return type for fallible tests

**Run Commands:**
```bash
cargo test                          # Run all tests
cargo test --test mvcc_transaction  # Run specific test file
cargo test --test spatial_join -- --nocapture  # Show print output
cargo bench                         # Run all benchmarks
```

## Test File Organization

**Location:**
- Unit tests: Co-located in source files within `#[cfg(test)]` modules
- Integration tests: `tests/` directory (45+ test files)
- Benchmarks: `benches/` directory (12 benchmark files)
- Formal verification: `src/*/kani_proofs.rs` files

**Naming:**
- Integration tests: `feature_category_tests.rs` or `feature_properties.rs`
- Property tests: `scrdt_property_tests.rs`, `lsts_property_tests.rs`
- Recovery tests: `aries_recovery_*.rs`, `crash_*.rs`
- Performance tests: `performance_regression_tests.rs`

**Structure:**
```
tests/
├── mvcc_transaction_api.rs        # Transaction API tests
├── spatial_join_properties.rs     # Property-based spatial join tests
├── scrdt_property_tests.rs        # CRDT property tests (proptest)
├── lsts_property_tests.rs         # Temporal slice property tests
├── aries_recovery_*.rs            # WAL crash recovery tests
├── crash_*.rs                     # Crash scenario tests
├── *_integration_test.rs          # Component integration tests
├── stress_tests.rs                # Concurrent load tests
└── *_properties.rs                # Property-based tests
```

## Test Structure

**Integration Test Pattern:**
```rust
use geographdb_prototype::*;

fn setup_test_storage(test_name: &str) -> Arc<StorageManager> {
    let base_path = PathBuf::from(format!("./data/test_{}", test_name));
    std::env::set_var("GEODB_BASE_PATH", base_path.to_str().unwrap());
    std::env::set_var("GEODB_RESET", "1");
    Arc::new(StorageManager::open(&base_path, 4096, 4096, 4096, 4096).expect("Failed to open storage"))
}

fn create_test_node(id: u64, x: f32, y: f32, z: f32) -> NodeRec {
    NodeRec { id, x, y, z, /* ... */ }
}

#[test]
fn test_feature_name() -> anyhow::Result<()> {
    let storage = setup_test_storage("feature_name");
    // Test logic
    Ok(())
}
```

**Setup Pattern:**
- Clean test data: `./data/test_{test_name}/`
- Environment variables: `GEODB_BASE_PATH`, `GEODB_RESET`
- Test-specific storage isolation

## Test Types

**Unit Tests:**
- Co-located in `src/*/mod.rs` within `#[cfg(test)]` modules
- Example: `src/concurrency/transaction_tests.rs`
- Fast, focused, test single functions

**Integration Tests:**
- In `tests/` directory
- Test multiple components together
- File: `tests/full_stack_integration_test.rs` (464 lines)
- File: `tests/cross_mode_coordinator_integration_test.rs` (470 lines)

**Property-Based Tests:**
- Framework: `proptest` (1.4)
- Files: `tests/scrdt_property_tests.rs`, `tests/lsts_property_tests.rs`
- Config: `#![proptest_config(ProptestConfig::with_cases(500))]`

Example from `tests/scrdt_property_tests.rs`:
```rust
proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn test_lww_merge_commutativity(
        ops_a in element_ts_vec(),
        ops_b in element_ts_vec()
    ) {
        // Test that A merge B == B merge A
        prop_assert_eq!(elements_ab, elements_ba, "LWW merge must be commutative");
    }
}
```

**Stress Tests:**
- File: `tests/stress_tests.rs`
- Tests concurrent operations under heavy load
- Example: 1000 sequential transactions, 100 concurrent transactions

**Recovery Tests:**
- Files: `tests/aries_recovery_*.rs` (5 files)
- Tests: `tests/crash_timing_scenarios.rs`, `tests/crash_concurrent_scenarios.rs`
- Validate WAL-based crash recovery

**Performance Regression Tests:**
- File: `tests/performance_regression_tests.rs` (601 lines)
- Ensure operations complete within time thresholds

## GPU Testing

**GPU Detection Tests:**
- `tests/discrete_gpu_detection.rs`: Detects GPU availability
- `tests/gpu_stability_integration.rs`: GPU stability under load

**ROCm Integration Tests:**
- `tests/rocprim_integration_tests.rs`: rocPRIM sorting library
- `tests/rocprim_correctness.rs`: Validate GPU results
- `tests/rocprim_large_dataset_test.rs`: Large dataset handling
- `tests/rocprim_manual_runner.rs`: Manual GPU kernel execution

**GPU Timeout Tests:**
- `tests/kernel_timeout.rs`: Detect and handle hanging kernels

**Pattern: GPU-Aware Testing**
```rust
#[cfg(feature = "rocm-acceleration")]
{
    // GPU-specific test
}

// Fallback for no-GPU systems
match result {
    Ok(_) => assert!(true),
    Err(e) => {
        eprintln!("GPU not available: {}", e);
        assert!(true); // Test passes if GPU unavailable
    }
}
```

## Coverage

**Requirements:**
- No formal coverage target configured
- Coverage likely varies by module

**Areas with Strong Coverage:**
- MVCC transaction management (`tests/mvcc_transaction_api.rs`, `src/concurrency/transaction_tests.rs`)
- Crash recovery (multiple `aries_recovery_*.rs` files)
- Property-based invariants (CRDT, temporal slices)

**Areas with Potential Gaps:**
- Authentication/authorization (limited visible tests)
- Encryption (limited visible tests)
- Some corner cases in GPU error paths

## Benchmarking

**Criterion Configuration:**
```toml
[dev-dependencies]
criterion = { version = "0.5", features = ["html_reports"] }

[[bench]]
name = "mvcc_performance"
harness = false
```

**Benchmark Files:**
- `benches/mvcc_performance.rs`: Transaction throughput
- `benches/spatial_join_scaling.rs`: Spatial join performance
- `benches/temporal_query_scaling.rs`: Temporal query performance
- `benches/edge_query_scaling.rs`: Edge query scalability
- `benches/compute_backends.rs`: GPU vs CPU comparison
- `benches/gpu_vs_cpu.rs`: Direct GPU/CPU comparison
- `benches/kernels_timing_bench.rs`: Individual kernel timing
- `benches/rocprim_performance.rs`: ROCm library performance

**Benchmark Pattern:**
```rust
use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion};

fn benchmark_something(c: &mut Criterion) {
    let mut group = c.benchmark_group("my_group");

    for size in [1000, 10_000, 100_000] {
        group.bench_with_input(BenchmarkId::new("bench_name", size), &size, |b, &size| {
            b.iter(|| {
                // Code to benchmark
            });
        });
    }

    group.finish();
}

criterion_group!(benches, benchmark_something);
criterion_main!(benches);
```

## Formal Verification

**Kani Proofs:**
- Framework: `kani-verifier = { version = "0.65", optional = true }`
- Feature: `kani-verification`
- Files:
  - `src/concurrency/kani_proofs.rs`: Concurrency primitive verification
  - `src/concurrency/delta_proofs.rs`: Delta buffer verification
  - `src/storage/kani_proofs.rs`: Storage primitive verification
  - `src/geometric/kani_proofs.rs`: Geometric algorithm verification

**Proof Pattern:**
```rust
#![cfg(kani)]

#[kani::proof]
fn verify_epoch_manager_timestamp_generation() {
    let manager = Arc::new(EpochManager::new());
    let t1 = manager.next_timestamp();
    let t2 = manager.next_timestamp();
    assert!(t1 <= t2);  // Monotonic timestamps
}
```

## Test Utilities

**Fault Injection:**
- `src/test_utils/faults.rs`: Crash injection for recovery testing
- `CrashPoint` enum for injection locations
- `FaultInjector` for controlled failures

**Oracle Testing:**
- `src/test_utils/oracle.rs`: Expected state verification
- `Checksum` for data integrity
- `NodeSnapshot`, `VersionOracle` for state comparison

## Async Testing

**Pattern:**
```rust
#[tokio::test]
async fn test_async_auth() -> anyhow::Result<()> {
    let auth_manager = AuthManager::new("secret")?;
    let user = auth_manager.register_user("user", "pass", "email").await?;
    Ok(())
}
```

Used for:
- Authentication operations
- TLS handshake
- Encryption operations

## Special Test Scenarios

**Crash Recovery:**
- `tests/multi_mode_crash_recovery.rs` (1189 lines)
- Tests crash recovery across different MVCC modes
- Simulates fsync failures, partial writes

**Edge Cases:**
- `tests/edge_case_tests.rs` (503 lines)
- Boundary conditions, empty inputs, overflow scenarios

**Temporal Properties:**
- `tests/spatiotemporal_properties.rs` (469 lines)
- `tests/temporal_query_basic.rs`
- Validate temporal query correctness

## Running Specific Test Categories

```bash
# Property-based tests only
cargo test --test scrdt_property_tests
cargo test --test lsts_property_tests

# Recovery tests
cargo test --test aries_recovery
cargo test --test crash_

# GPU tests
cargo test --test rocprim --features rocm-acceleration
cargo test --test gpu_

# Performance benchmarks
cargo bench --bench mvcc_performance
cargo bench --bench spatial_join_scaling
```

## Test Data Management

**Pattern:**
- Each test creates isolated directory: `./data/test_{test_name}/`
- `GEODB_RESET=1` forces clean initialization
- Tests clean up after themselves (via drop or explicit cleanup)

**Example:**
```rust
fn setup_test_storage(test_name: &str) -> Arc<StorageManager> {
    let base_path = PathBuf::from(format!("./data/test_mvcc_tx_api_{}", test_name));
    std::env::set_var("GEODB_BASE_PATH", base_path.to_str().unwrap());
    std::env::set_var("GEODB_RESET", "1");
    Arc::new(StorageManager::open(&base_path, 4096, 4096, 4096, 4096).expect("Failed to open storage"))
}
```

---

*Testing analysis: 2026-02-25*
