//! Performance regression tests.
//!
//! These tests establish performance baselines and ensure that future
//! changes don't introduce performance regressions.

use geographdb_prototype::concurrency::epoch::EpochManager;
use geographdb_prototype::concurrency::garbage_collector::{GarbageCollector, GcConfig};
use geographdb_prototype::concurrency::transaction_manager::TransactionManager;
use geographdb_prototype::storage::data_structures::NodeRec;
use geographdb_prototype::storage::manager::StorageManager;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Instant;

fn create_test_node(id: u64, x: f32, y: f32, z: f32) -> NodeRec {
    NodeRec {
        id,
        morton_code: 0,
        x,
        y,
        z,
        edge_off: 0,
        edge_len: 0,
        flags: 0,
        begin_ts: 0,
        end_ts: 0,
        tx_id: 0,         // Added for Task 38
        visibility: 1,    // VERSION_COMMITTED
        _padding: [0; 7], // Added for alignment
    }
}

#[test]
fn test_baseline_sequential_transaction_throughput() {
    let path = PathBuf::from("/tmp/test_sequential_throughput");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 32768, 32768, 32768, 32768).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage);

    let iterations = 1000;
    let start = Instant::now();

    for i in 0..iterations {
        let mut tx = tx_manager.begin_transaction().unwrap();
        tx.create_node(create_test_node(i as u64, i as f32, i as f32, i as f32))
            .unwrap();
        tx.commit().unwrap();
    }

    let elapsed = start.elapsed();
    let throughput = iterations as f64 / elapsed.as_secs_f64();

    println!(
        "Sequential transaction throughput: {:.2} tx/sec",
        throughput
    );
    println!(
        "Average latency: {:.3} ms/tx",
        elapsed.as_secs_f64() * 1000.0 / iterations as f64
    );

    // Baseline assertion: should handle at least 100 tx/sec
    assert!(
        throughput >= 100.0,
        "Throughput regression detected: {:.2} tx/sec (expected >= 100)",
        throughput
    );
}

#[test]
fn test_concurrent_transaction_scalability() {
    let path = PathBuf::from("/tmp/test_concurrent_scalability");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 65536, 65536, 65536, 65536).unwrap());
    let tx_manager = Arc::new(TransactionManager::new(epoch_manager, storage));

    let threads = 8;
    let tx_per_thread = 100;
    let total_tx = threads * tx_per_thread;

    let start = Instant::now();
    let mut handles = vec![];

    for thread_id in 0..threads {
        let tx_mgr = Arc::clone(&tx_manager);
        let handle = thread::spawn(move || {
            for i in 0..tx_per_thread {
                let node_id = thread_id * tx_per_thread + i;
                let mut tx = tx_mgr.begin_transaction().unwrap();
                tx.create_node(create_test_node(
                    node_id,
                    node_id as f32,
                    node_id as f32,
                    node_id as f32,
                ))
                .unwrap();
                let _ = tx.commit();
            }
        });
        handles.push(handle);
    }

    for handle in handles {
        handle.join().unwrap();
    }

    let elapsed = start.elapsed();
    let throughput = total_tx as f64 / elapsed.as_secs_f64();

    println!(
        "Concurrent throughput ({} threads): {:.2} tx/sec",
        threads, throughput
    );
    println!(
        "Average latency: {:.3} ms/tx",
        elapsed.as_secs_f64() * 1000.0 / total_tx as f64
    );

    // With 8 threads, should achieve better throughput than sequential
    // Baseline: at least 300 tx/sec with 8 threads
    assert!(
        throughput >= 300.0,
        "Concurrent throughput regression: {:.2} tx/sec (expected >= 300)",
        throughput
    );
}

#[test]
fn test_reader_snapshot_overhead() {
    let path = PathBuf::from("/tmp/test_snapshot_overhead");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());

    let iterations = 10000;
    let start = Instant::now();

    for _ in 0..iterations {
        let epoch = epoch_manager.next_timestamp();
        epoch_manager.register_reader(epoch);
        epoch_manager.unregister_reader(epoch);
    }

    let elapsed = start.elapsed();
    let ns_per_op = elapsed.as_nanos() / iterations;

    println!("Snapshot register/unregister overhead: {} ns/op", ns_per_op);

    // Should be very fast - under 1 microsecond per operation
    assert!(
        ns_per_op < 1000,
        "Snapshot overhead regression: {} ns/op (expected < 1000)",
        ns_per_op
    );
}

#[test]
fn test_transaction_begin_commit_latency() {
    let path = PathBuf::from("/tmp/test_tx_latency");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 16384, 16384, 16384, 16384).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage);

    let iterations = 1000;
    let mut latencies = Vec::with_capacity(iterations);

    for i in 0..iterations {
        let start = Instant::now();
        let mut tx = tx_manager.begin_transaction().unwrap();
        tx.create_node(create_test_node(i as u64, i as f32, i as f32, i as f32))
            .unwrap();
        tx.commit().unwrap();
        latencies.push(start.elapsed().as_micros());
    }

    // Calculate percentiles
    latencies.sort_unstable();
    let p50 = latencies[iterations / 2];
    let p95 = latencies[iterations * 95 / 100];
    let p99 = latencies[iterations * 99 / 100];

    println!("Transaction latency percentiles:");
    println!("  P50: {} μs", p50);
    println!("  P95: {} μs", p95);
    println!("  P99: {} μs", p99);

    // Baseline assertions
    assert!(
        p50 < 10000,
        "P50 latency regression: {} μs (expected < 10ms)",
        p50
    );
    assert!(
        p99 < 50000,
        "P99 latency regression: {} μs (expected < 50ms)",
        p99
    );
}

#[test]
fn test_gc_cycle_performance() {
    let path = PathBuf::from("/tmp/test_gc_performance");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 32768, 32768, 32768, 32768).unwrap());
    let tx_manager = Arc::new(TransactionManager::new(
        epoch_manager.clone(),
        storage.clone(),
    ));

    // Create some data
    for i in 0..500 {
        let mut tx = tx_manager.begin_transaction().unwrap();
        tx.create_node(create_test_node(i as u64, i as f32, i as f32, i as f32))
            .unwrap();
        tx.commit().unwrap();
    }

    let gc = GarbageCollector::new(epoch_manager, storage, GcConfig::default());

    // Measure GC cycle time
    let iterations = 10;
    let start = Instant::now();

    for _ in 0..iterations {
        gc.run_gc_cycle().unwrap();
    }

    let elapsed = start.elapsed();
    let avg_cycle_time = elapsed.as_millis() / iterations;

    println!("Average GC cycle time: {} ms", avg_cycle_time);

    // GC should be fast - under 100ms per cycle
    assert!(
        avg_cycle_time < 100,
        "GC cycle time regression: {} ms (expected < 100)",
        avg_cycle_time
    );
}

#[test]
fn test_write_throughput_under_memory_pressure() {
    let path = PathBuf::from("/tmp/test_memory_pressure");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 65536, 65536, 65536, 65536).unwrap());
    let tx_manager = Arc::new(TransactionManager::new(
        epoch_manager.clone(),
        storage.clone(),
    ));
    let gc = Arc::new(GarbageCollector::new(
        epoch_manager,
        storage,
        GcConfig {
            interval_ms: 100,
            min_versions_threshold: 50,
            auto_gc: true,
        },
    ));

    // Start background GC
    let gc_handle = Arc::clone(&gc).start_background_gc();

    let iterations = 500;
    let start = Instant::now();

    for i in 0..iterations {
        let mut tx = tx_manager.begin_transaction().unwrap();
        tx.create_node(create_test_node(i as u64, i as f32, i as f32, i as f32))
            .unwrap();
        tx.commit().unwrap();
    }

    let elapsed = start.elapsed();
    let throughput = iterations as f64 / elapsed.as_secs_f64();

    // Stop GC
    gc.stop_background_gc();
    gc_handle.join().unwrap();

    let stats = gc.statistics();
    println!("Throughput with background GC: {:.2} tx/sec", throughput);
    println!("GC cycles during workload: {}", stats.cycles_run);

    // Should maintain reasonable throughput even with GC running
    assert!(
        throughput >= 80.0,
        "Throughput under GC regression: {:.2} tx/sec (expected >= 80)",
        throughput
    );
}

#[test]
fn test_read_write_mixed_performance() {
    let path = PathBuf::from("/tmp/test_mixed_performance");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 32768, 32768, 32768, 32768).unwrap());
    let tx_manager = Arc::new(TransactionManager::new(
        epoch_manager.clone(),
        storage.clone(),
    ));

    // Pre-populate with data
    for i in 0..100 {
        let mut tx = tx_manager.begin_transaction().unwrap();
        tx.create_node(create_test_node(i as u64, i as f32, i as f32, i as f32))
            .unwrap();
        tx.commit().unwrap();
    }

    let writes_done = Arc::new(AtomicUsize::new(0));
    let reads_done = Arc::new(AtomicUsize::new(0));

    let start = Instant::now();
    let mut handles = vec![];

    // 4 writer threads
    for i in 100..140 {
        let tx_mgr = Arc::clone(&tx_manager);
        let counter = Arc::clone(&writes_done);
        let handle = thread::spawn(move || {
            let mut tx = tx_mgr.begin_transaction().unwrap();
            tx.create_node(create_test_node(i as u64, i as f32, i as f32, i as f32))
                .unwrap();
            let _ = tx.commit();
            counter.fetch_add(1, Ordering::Relaxed);
        });
        handles.push(handle);
    }

    // 8 reader threads
    for _ in 0..8 {
        let epoch_mgr = Arc::clone(&epoch_manager);
        let storage_ref = Arc::clone(&storage);
        let counter = Arc::clone(&reads_done);
        let handle = thread::spawn(move || {
            let snapshot = epoch_mgr.next_timestamp();
            epoch_mgr.register_reader(snapshot);

            for i in 0..100 {
                let _ = storage_ref.get_node_record(i);
            }

            epoch_mgr.unregister_reader(snapshot);
            counter.fetch_add(1, Ordering::Relaxed);
        });
        handles.push(handle);
    }

    for handle in handles {
        handle.join().unwrap();
    }

    let elapsed = start.elapsed();
    let total_ops =
        writes_done.load(Ordering::Relaxed) + (reads_done.load(Ordering::Relaxed) * 100);
    let ops_per_sec = total_ops as f64 / elapsed.as_secs_f64();

    println!("Mixed workload performance:");
    println!("  Total operations: {}", total_ops);
    println!("  Throughput: {:.2} ops/sec", ops_per_sec);
    println!(
        "  Writers completed: {}",
        writes_done.load(Ordering::Relaxed)
    );
    println!(
        "  Readers completed: {}",
        reads_done.load(Ordering::Relaxed)
    );

    // Should handle mixed workload efficiently
    assert!(
        ops_per_sec >= 1000.0,
        "Mixed workload regression: {:.2} ops/sec (expected >= 1000)",
        ops_per_sec
    );
}

#[test]
fn test_bulk_insert_performance() {
    let path = PathBuf::from("/tmp/test_bulk_insert");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 131072, 131072, 131072, 131072).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage);

    let bulk_size = 5000;
    let start = Instant::now();

    let mut tx = tx_manager.begin_transaction().unwrap();
    for i in 0..bulk_size {
        tx.create_node(create_test_node(
            i,
            i as f32,
            i as f32 * 2.0,
            i as f32 * 3.0,
        ))
        .unwrap();
    }
    tx.commit().unwrap();

    let elapsed = start.elapsed();
    let throughput = bulk_size as f64 / elapsed.as_secs_f64();

    println!("Bulk insert performance:");
    println!("  Nodes inserted: {}", bulk_size);
    println!("  Time: {:?}", elapsed);
    println!("  Throughput: {:.2} nodes/sec", throughput);

    // Bulk operations should be fast
    assert!(
        throughput >= 1000.0,
        "Bulk insert regression: {:.2} nodes/sec (expected >= 1000)",
        throughput
    );
}

#[test]
fn test_transaction_conflict_rate() {
    let path = PathBuf::from("/tmp/test_conflict_rate");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 16384, 16384, 16384, 16384).unwrap());
    let tx_manager = Arc::new(TransactionManager::new(epoch_manager, storage));

    let threads = 20;
    let attempts_per_thread = 10;
    let success_count = Arc::new(AtomicUsize::new(0));
    let conflict_count = Arc::new(AtomicUsize::new(0));

    let start = Instant::now();
    let mut handles = vec![];

    // All threads try to modify the same node - should cause conflicts
    for _ in 0..threads {
        let tx_mgr = Arc::clone(&tx_manager);
        let successes = Arc::clone(&success_count);
        let conflicts = Arc::clone(&conflict_count);

        let handle = thread::spawn(move || {
            for _ in 0..attempts_per_thread {
                let mut tx = tx_mgr.begin_transaction().unwrap();
                tx.create_node(create_test_node(0, 1.0, 1.0, 1.0)).unwrap();

                match tx.commit() {
                    Ok(()) => {
                        successes.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(_) => {
                        conflicts.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        });
        handles.push(handle);
    }

    for handle in handles {
        handle.join().unwrap();
    }

    let elapsed = start.elapsed();
    let total = threads * attempts_per_thread;
    let successes = success_count.load(Ordering::Relaxed);
    let conflicts = conflict_count.load(Ordering::Relaxed);
    let conflict_rate = conflicts as f64 / total as f64 * 100.0;

    println!("Conflict detection performance:");
    println!("  Total attempts: {}", total);
    println!("  Successful: {}", successes);
    println!("  Conflicts: {}", conflicts);
    println!("  Conflict rate: {:.1}%", conflict_rate);
    println!("  Time: {:?}", elapsed);

    // Conflict detection should be working (high conflict rate expected)
    assert!(
        conflict_rate > 50.0,
        "Conflict detection not working properly"
    );
    // But should complete quickly
    assert!(elapsed.as_secs() < 5, "Conflict resolution taking too long");
}

#[test]
fn test_storage_sync_performance() {
    let path = PathBuf::from("/tmp/test_sync_performance");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 32768, 32768, 32768, 32768).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage.clone());

    // Write some data
    for i in 0..100 {
        let mut tx = tx_manager.begin_transaction().unwrap();
        tx.create_node(create_test_node(i as u64, i as f32, i as f32, i as f32))
            .unwrap();
        tx.commit().unwrap();
    }

    // Measure sync time
    let iterations = 10;
    let start = Instant::now();

    for _ in 0..iterations {
        storage.sync_all().unwrap();
    }

    let elapsed = start.elapsed();
    let avg_sync_time = elapsed.as_millis() / iterations;

    println!("Storage sync performance:");
    println!("  Average sync time: {} ms", avg_sync_time);

    // Sync should be reasonably fast
    assert!(
        avg_sync_time < 500,
        "Sync performance regression: {} ms (expected < 500)",
        avg_sync_time
    );
}

#[test]
fn test_checkpoint_performance() {
    let path = PathBuf::from("/tmp/test_checkpoint_performance");
    let _ = std::fs::remove_dir_all(&path);

    let storage = StorageManager::open(&path, 32768, 32768, 32768, 32768).unwrap();

    // Write data
    for i in 0..200 {
        storage
            .write_node_at(&create_test_node(i, i as f32, i as f32, i as f32))
            .unwrap();
    }

    // Measure checkpoint time
    let start = Instant::now();
    storage.checkpoint().unwrap();
    let elapsed = start.elapsed();

    println!("Checkpoint performance:");
    println!("  Nodes: 200");
    println!("  Checkpoint time: {:?}", elapsed);

    // Checkpoint should complete quickly
    assert!(
        elapsed.as_secs() < 2,
        "Checkpoint performance regression: {:?} (expected < 2s)",
        elapsed
    );
}

#[test]
fn test_active_transaction_tracking_overhead() {
    let path = PathBuf::from("/tmp/test_tracking_overhead");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 16384, 16384, 16384, 16384).unwrap());
    let tx_manager = Arc::new(TransactionManager::new(epoch_manager, storage));

    let iterations = 1000;
    let start = Instant::now();

    // Just begin and abort transactions quickly
    for i in 0..iterations {
        let mut tx = tx_manager.begin_transaction().unwrap();
        tx.create_node(create_test_node(i as u64, i as f32, i as f32, i as f32))
            .unwrap();
        tx.abort().unwrap();
    }

    let elapsed = start.elapsed();
    let throughput = iterations as f64 / elapsed.as_secs_f64();

    println!("Transaction tracking overhead:");
    println!("  Begin+abort throughput: {:.2} tx/sec", throughput);

    // Transaction tracking should have minimal overhead
    assert!(
        throughput >= 500.0,
        "Transaction tracking overhead regression: {:.2} tx/sec (expected >= 500)",
        throughput
    );
}
