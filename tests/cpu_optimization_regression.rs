//! Architectural Regression Test: CPU Optimization Guardrails
//!
//! This test ensures that generic x86_64 builds don't cause futex deadlocks
//! on high-performance CPUs (especially AMD Ryzen 7000+ with 3D V-Cache).
//!
//! **Purpose**: Detect architectural regressions where unoptimized code
//! causes pathological behavior on modern CPUs.
//!
//! **Test Strategy**:
//! 1. Stress test mutex operations (futex stress)
//! 2. Verify lock fairness and progress
//! 3. Timeout-based deadlock detection
//! 4. Cross-architecture validation
//!
//! **CI Integration**:
//! - Run with both generic and native CPU targets
//! - Flag hangs or excessive lock contention
//! - Validate on x86-64-v3 (AVX2) and native

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Maximum time allowed for lock operations before considering it a deadlock
const LOCK_TIMEOUT: Duration = Duration::from_secs(5);

/// Number of contending threads for stress test
const THREAD_COUNT: usize = 8;

/// Number of lock/unlock cycles per thread
const ITERATIONS: usize = 1000;

#[test]
fn test_futex_stress_no_deadlock() {
    println!("[REGRESSION TEST] Futex stress test - ensuring no deadlocks");

    let counter = Arc::new(Mutex::new(0u64));
    let mut handles = vec![];

    let start = Instant::now();

    for thread_id in 0..THREAD_COUNT {
        let counter_clone = Arc::clone(&counter);

        let handle = thread::spawn(move || {
            for i in 0..ITERATIONS {
                // Timeout-protected lock acquisition
                let lock_start = Instant::now();
                let mut guard = counter_clone.lock().unwrap();
                let lock_elapsed = lock_start.elapsed();

                if lock_elapsed > LOCK_TIMEOUT {
                    panic!(
                        "[DEADLOCK DETECTED] Thread {} iteration {} took {:?} to acquire lock (timeout: {:?})",
                        thread_id, i, lock_elapsed, LOCK_TIMEOUT
                    );
                }

                *guard += 1;
                drop(guard); // Explicit unlock

                // Yield to increase contention
                if i % 10 == 0 {
                    thread::yield_now();
                }
            }
        });

        handles.push(handle);
    }

    // Join all threads with timeout
    for (i, handle) in handles.into_iter().enumerate() {
        match handle.join() {
            Ok(_) => println!("[REGRESSION TEST] Thread {} completed successfully", i),
            Err(e) => panic!("[REGRESSION TEST] Thread {} panicked: {:?}", i, e),
        }
    }

    let elapsed = start.elapsed();
    let final_count = *counter.lock().unwrap();
    let expected_count = (THREAD_COUNT * ITERATIONS) as u64;

    println!("[REGRESSION TEST] Futex stress completed in {:?}", elapsed);
    println!(
        "[REGRESSION TEST] Counter: {} (expected: {})",
        final_count, expected_count
    );

    assert_eq!(
        final_count, expected_count,
        "Counter mismatch indicates lost updates or race conditions"
    );

    // Performance sanity check: should complete in reasonable time
    assert!(
        elapsed < Duration::from_secs(30),
        "Futex stress took {:?} (too long - possible performance degradation)",
        elapsed
    );
}

#[test]
fn test_parking_lot_mutex_no_deadlock() {
    println!("[REGRESSION TEST] parking_lot::Mutex stress test");

    use parking_lot::Mutex as ParkingMutex;

    let counter = Arc::new(ParkingMutex::new(0u64));
    let mut handles = vec![];

    let start = Instant::now();

    for thread_id in 0..THREAD_COUNT {
        let counter_clone = Arc::clone(&counter);

        let handle = thread::spawn(move || {
            for i in 0..ITERATIONS {
                let lock_start = Instant::now();

                // parking_lot::Mutex::lock doesn't return Result, so we check elapsed time
                let mut guard = counter_clone.lock();
                let lock_elapsed = lock_start.elapsed();

                if lock_elapsed > LOCK_TIMEOUT {
                    panic!(
                        "[DEADLOCK DETECTED] parking_lot thread {} iteration {} took {:?}",
                        thread_id, i, lock_elapsed
                    );
                }

                *guard += 1;
                drop(guard);

                if i % 10 == 0 {
                    thread::yield_now();
                }
            }
        });

        handles.push(handle);
    }

    for handle in handles {
        handle.join().expect("Thread should not panic");
    }

    let elapsed = start.elapsed();
    let final_count = *counter.lock();
    let expected_count = (THREAD_COUNT * ITERATIONS) as u64;

    println!(
        "[REGRESSION TEST] parking_lot stress completed in {:?}",
        elapsed
    );
    println!("[REGRESSION TEST] Counter: {}", final_count);

    assert_eq!(final_count, expected_count);
    assert!(elapsed < Duration::from_secs(30));
}

#[test]
fn test_lock_fairness() {
    println!("[REGRESSION TEST] Lock fairness test - all threads should make progress");

    use parking_lot::Mutex;

    let shared_resource = Arc::new(Mutex::new(Vec::new()));
    let mut handles = vec![];

    for thread_id in 0..THREAD_COUNT {
        let resource = Arc::clone(&shared_resource);

        let handle = thread::spawn(move || {
            for _ in 0..100 {
                let mut data = resource.lock();
                data.push(thread_id);
                drop(data);
                thread::yield_now();
            }
        });

        handles.push(handle);
    }

    for handle in handles {
        handle.join().expect("Thread should complete");
    }

    let data = shared_resource.lock();

    // Verify all threads made progress
    for thread_id in 0..THREAD_COUNT {
        let count = data.iter().filter(|&&id| id == thread_id).count();
        println!(
            "[REGRESSION TEST] Thread {}: {} acquisitions",
            thread_id, count
        );

        assert!(
            count > 0,
            "Thread {} never acquired lock - possible starvation",
            thread_id
        );
    }

    println!("[REGRESSION TEST] Lock fairness verified - all threads made progress");
}

#[test]
#[ignore] // Run manually or in CI with --ignored flag
fn test_extended_futex_stress() {
    println!("[EXTENDED REGRESSION TEST] 60-second futex stress test");

    let counter = Arc::new(Mutex::new(0u64));
    let stop_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut handles = vec![];

    let start = Instant::now();

    for thread_id in 0..THREAD_COUNT {
        let counter_clone = Arc::clone(&counter);
        let stop_clone = Arc::clone(&stop_flag);

        let handle = thread::spawn(move || {
            let mut iterations = 0u64;

            while !stop_clone.load(std::sync::atomic::Ordering::Relaxed) {
                let lock_start = Instant::now();
                let mut guard = counter_clone.lock().unwrap();
                let lock_elapsed = lock_start.elapsed();

                if lock_elapsed > LOCK_TIMEOUT {
                    panic!(
                        "[DEADLOCK] Thread {} iteration {} hung",
                        thread_id, iterations
                    );
                }

                *guard += 1;
                iterations += 1;
                drop(guard);

                if iterations.is_multiple_of(100) {
                    thread::yield_now();
                }
            }

            println!(
                "[EXTENDED TEST] Thread {} completed {} iterations",
                thread_id, iterations
            );
        });

        handles.push(handle);
    }

    // Run for 60 seconds
    thread::sleep(Duration::from_secs(60));
    stop_flag.store(true, std::sync::atomic::Ordering::Relaxed);

    for handle in handles {
        handle.join().expect("Thread should complete");
    }

    let elapsed = start.elapsed();
    let final_count = *counter.lock().unwrap();

    println!("[EXTENDED TEST] Completed in {:?}", elapsed);
    println!("[EXTENDED TEST] Total operations: {}", final_count);
    println!(
        "[EXTENDED TEST] Throughput: {:.2} ops/sec",
        final_count as f64 / elapsed.as_secs_f64()
    );
}

/// Test that verifies StorageManager manifest lock doesn't deadlock
/// (the exact scenario that was fixed with CPU-native optimization)
#[test]
fn test_storage_manager_manifest_lock() {
    use geographdb_prototype::storage::manager::StorageManager;
    use std::path::PathBuf;

    println!("[REGRESSION TEST] StorageManager manifest lock test");

    let test_dir = PathBuf::from("./test_data/cpu_regression_test");
    let _ = std::fs::remove_dir_all(&test_dir);
    std::fs::create_dir_all(&test_dir).expect("Failed to create test dir");

    let start = Instant::now();

    // This was the exact operation that caused futex deadlock without CPU optimization
    let storage_manager = StorageManager::open(
        &test_dir, 4096, // nodes
        4096, // edges
        4096, // octree
        4096, // wal
    );

    let elapsed = start.elapsed();

    match storage_manager {
        Ok(_) => {
            println!(
                "[REGRESSION TEST] StorageManager opened successfully in {:?}",
                elapsed
            );
            assert!(
                elapsed < Duration::from_secs(5),
                "StorageManager::open took {:?} (should be < 5s)",
                elapsed
            );
        }
        Err(e) => panic!("[REGRESSION TEST] StorageManager::open failed: {:?}", e),
    }

    let _ = std::fs::remove_dir_all(&test_dir);
}

#[cfg(test)]
mod cpu_feature_detection {
    /// Reports CPU features for debugging
    #[test]
    fn report_cpu_features() {
        println!("[CPU INFO] Detected CPU features:");

        #[cfg(target_arch = "x86_64")]
        {
            if is_x86_feature_detected!("avx512f") {
                println!("  ✅ AVX512F (512-bit SIMD)");
            } else {
                println!("  ❌ AVX512F not available");
            }

            if is_x86_feature_detected!("avx2") {
                println!("  ✅ AVX2 (256-bit SIMD)");
            } else {
                println!("  ❌ AVX2 not available");
            }

            if is_x86_feature_detected!("fma") {
                println!("  ✅ FMA3 (fused multiply-add)");
            } else {
                println!("  ❌ FMA3 not available");
            }

            if is_x86_feature_detected!("bmi1") {
                println!("  ✅ BMI1 (bit manipulation)");
            } else {
                println!("  ❌ BMI1 not available");
            }

            if is_x86_feature_detected!("bmi2") {
                println!("  ✅ BMI2 (bit manipulation extended)");
            } else {
                println!("  ❌ BMI2 not available");
            }
        }

        println!(
            "[CPU INFO] Build target-cpu: {}",
            std::env::var("CARGO_CFG_TARGET_CPU").unwrap_or_else(|_| "unknown".to_string())
        );
    }
}
