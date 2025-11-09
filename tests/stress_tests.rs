//! Stress tests for concurrent operations.
//!
//! These tests verify system behavior under heavy concurrent load
//! with thousands of concurrent transactions and operations.

use geographdb_prototype::concurrency::epoch::EpochManager;
use geographdb_prototype::concurrency::garbage_collector::{GarbageCollector, GcConfig};
use geographdb_prototype::concurrency::transaction_manager::TransactionManager;
use geographdb_prototype::storage::data_structures::NodeRec;
use geographdb_prototype::storage::manager::StorageManager;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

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
fn test_1000_sequential_transactions() {
    let path = PathBuf::from("/tmp/test_1000_sequential");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 16384, 16384, 16384, 16384).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage);

    let start = Instant::now();

    // Run 1000 sequential transactions
    for i in 0..1000 {
        let mut tx = tx_manager.begin_transaction().unwrap();
        tx.create_node(create_test_node(
            i,
            i as f32,
            i as f32 * 2.0,
            i as f32 * 3.0,
        ))
        .unwrap();
        tx.commit().unwrap();
    }

    let elapsed = start.elapsed();
    println!("1000 sequential transactions completed in {:?}", elapsed);
    println!("Throughput: {} tx/sec", 1000.0 / elapsed.as_secs_f64());

    // Verify no active transactions remain
    assert_eq!(tx_manager.active_transaction_count(), 0);
}

#[test]
fn test_100_concurrent_transactions() {
    let path = PathBuf::from("/tmp/test_100_concurrent");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 16384, 16384, 16384, 16384).unwrap());
    let tx_manager = Arc::new(TransactionManager::new(epoch_manager, storage));

    let start = Instant::now();
    let mut handles = vec![];

    // Spawn 100 concurrent transactions
    for i in 0..100 {
        let tx_mgr = Arc::clone(&tx_manager);
        let handle = thread::spawn(move || {
            let mut tx = tx_mgr.begin_transaction().unwrap();
            tx.create_node(create_test_node(i, i as f32, i as f32, i as f32))
                .unwrap();
            tx.commit().unwrap();
        });
        handles.push(handle);
    }

    // Wait for all to complete
    for handle in handles {
        handle.join().unwrap();
    }

    let elapsed = start.elapsed();
    println!("100 concurrent transactions completed in {:?}", elapsed);
    println!("Throughput: {} tx/sec", 100.0 / elapsed.as_secs_f64());

    assert_eq!(tx_manager.active_transaction_count(), 0);
}

#[test]
fn test_high_contention_workload() {
    let path = PathBuf::from("/tmp/test_high_contention");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 16384, 16384, 16384, 16384).unwrap());
    let tx_manager = Arc::new(TransactionManager::new(epoch_manager, storage));

    let success_count = Arc::new(AtomicUsize::new(0));
    let conflict_count = Arc::new(AtomicUsize::new(0));

    let mut handles = vec![];

    // 50 threads all trying to modify the same node
    for _ in 0..50 {
        let tx_mgr = Arc::clone(&tx_manager);
        let success = Arc::clone(&success_count);
        let conflicts = Arc::clone(&conflict_count);

        let handle = thread::spawn(move || {
            let mut tx = tx_mgr.begin_transaction().unwrap();
            tx.create_node(create_test_node(1, 1.0, 1.0, 1.0)).unwrap();

            match tx.commit() {
                Ok(()) => success.fetch_add(1, Ordering::Relaxed),
                Err(_) => conflicts.fetch_add(1, Ordering::Relaxed),
            };
        });
        handles.push(handle);
    }

    for handle in handles {
        handle.join().unwrap();
    }

    let successes = success_count.load(Ordering::Relaxed);
    let conflicts = conflict_count.load(Ordering::Relaxed);

    println!(
        "High contention: {} successes, {} conflicts",
        successes, conflicts
    );

    // Only one transaction should have succeeded
    assert_eq!(successes, 1);
    assert_eq!(conflicts, 49);
}

#[test]
fn test_mixed_read_write_workload() {
    let path = PathBuf::from("/tmp/test_mixed_workload");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 16384, 16384, 16384, 16384).unwrap());
    let tx_manager = Arc::new(TransactionManager::new(epoch_manager.clone(), storage));

    // Pre-populate with some nodes
    for i in 0..10 {
        let mut tx = tx_manager.begin_transaction().unwrap();
        tx.create_node(create_test_node(i, i as f32, i as f32, i as f32))
            .unwrap();
        tx.commit().unwrap();
    }

    let mut handles = vec![];

    // 50 writer threads
    for i in 10..60 {
        let tx_mgr = Arc::clone(&tx_manager);
        let handle = thread::spawn(move || {
            let mut tx = tx_mgr.begin_transaction().unwrap();
            tx.create_node(create_test_node(i, i as f32, i as f32, i as f32))
                .unwrap();
            let _ = tx.commit();
        });
        handles.push(handle);
    }

    // 50 reader threads
    for _ in 0..50 {
        let epoch_mgr = Arc::clone(&epoch_manager);
        let handle = thread::spawn(move || {
            let snapshot_epoch = epoch_mgr.next_timestamp();
            epoch_mgr.register_reader(snapshot_epoch);

            // Simulate read work
            thread::sleep(Duration::from_millis(1));

            epoch_mgr.unregister_reader(snapshot_epoch);
        });
        handles.push(handle);
    }

    for handle in handles {
        handle.join().unwrap();
    }

    println!("Mixed workload completed: 50 writers + 50 readers");
}

#[test]
fn test_concurrent_gc_with_transactions() {
    let path = PathBuf::from("/tmp/test_concurrent_gc_tx");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 16384, 16384, 16384, 16384).unwrap());
    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));
    let gc = Arc::new(GarbageCollector::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
        GcConfig {
            interval_ms: 10,
            min_versions_threshold: 10,
            auto_gc: false,
        },
    ));

    let stop_flag = Arc::new(AtomicBool::new(false));

    // GC thread
    let gc_handle = {
        let gc = Arc::clone(&gc);
        let stop = Arc::clone(&stop_flag);
        thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let _ = gc.run_gc_cycle();
                thread::sleep(Duration::from_millis(10));
            }
        })
    };

    // Transaction threads
    let mut tx_handles = vec![];
    for i in 0..100 {
        let tx_mgr = Arc::clone(&tx_manager);
        let handle = thread::spawn(move || {
            let mut tx = tx_mgr.begin_transaction().unwrap();
            tx.create_node(create_test_node(i, i as f32, i as f32, i as f32))
                .unwrap();
            let _ = tx.commit();
        });
        tx_handles.push(handle);
    }

    // Wait for transactions
    for handle in tx_handles {
        handle.join().unwrap();
    }

    // Stop GC
    stop_flag.store(true, Ordering::Relaxed);
    gc_handle.join().unwrap();

    let stats = gc.statistics();
    println!(
        "GC ran {} cycles during concurrent transactions",
        stats.cycles_run
    );
}

#[test]
fn test_long_running_transaction() {
    let path = PathBuf::from("/tmp/test_long_running");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 16384, 16384, 16384, 16384).unwrap());
    let tx_manager = Arc::new(TransactionManager::new(epoch_manager, storage));

    // Start a long-running transaction
    let long_tx_handle = {
        let tx_mgr = Arc::clone(&tx_manager);
        thread::spawn(move || {
            let mut tx = tx_mgr.begin_transaction().unwrap();

            // Perform operations slowly
            for i in 0..10 {
                tx.create_node(create_test_node(i, i as f32, i as f32, i as f32))
                    .unwrap();
                thread::sleep(Duration::from_millis(10));
            }

            tx.commit().unwrap();
        })
    };

    // While long transaction is running, execute many short transactions
    let mut short_handles = vec![];
    for i in 10..60 {
        let tx_mgr = Arc::clone(&tx_manager);
        let handle = thread::spawn(move || {
            let mut tx = tx_mgr.begin_transaction().unwrap();
            tx.create_node(create_test_node(i, i as f32, i as f32, i as f32))
                .unwrap();
            let _ = tx.commit();
        });
        short_handles.push(handle);
    }

    // Wait for all
    long_tx_handle.join().unwrap();
    for handle in short_handles {
        handle.join().unwrap();
    }

    println!("Long-running transaction coexisted with 50 short transactions");
}

#[test]
fn test_abort_storm() {
    let path = PathBuf::from("/tmp/test_abort_storm");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 16384, 16384, 16384, 16384).unwrap());
    let tx_manager = Arc::new(TransactionManager::new(epoch_manager, storage));

    let mut handles = vec![];

    // 100 transactions that all abort
    for i in 0..100 {
        let tx_mgr = Arc::clone(&tx_manager);
        let handle = thread::spawn(move || {
            let mut tx = tx_mgr.begin_transaction().unwrap();
            tx.create_node(create_test_node(i, i as f32, i as f32, i as f32))
                .unwrap();
            tx.abort().unwrap(); // Abort everything
        });
        handles.push(handle);
    }

    for handle in handles {
        handle.join().unwrap();
    }

    println!("100 aborted transactions completed without issues");
    assert_eq!(tx_manager.active_transaction_count(), 0);
}

#[test]
fn test_rapid_transaction_churn() {
    let path = PathBuf::from("/tmp/test_rapid_churn");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 16384, 16384, 16384, 16384).unwrap());
    let tx_manager = Arc::new(TransactionManager::new(epoch_manager, storage));

    let start = Instant::now();

    // Very rapid transaction creation and completion
    for i in 0..500 {
        let mut tx = tx_manager.begin_transaction().unwrap();
        tx.create_node(create_test_node(i, i as f32, i as f32, i as f32))
            .unwrap();
        tx.commit().unwrap();

        if i % 100 == 0 {
            println!("Completed {} transactions", i);
        }
    }

    let elapsed = start.elapsed();
    println!("500 rapid transactions completed in {:?}", elapsed);
    println!("Throughput: {} tx/sec", 500.0 / elapsed.as_secs_f64());
}

#[test]
fn test_memory_stability_under_load() {
    let path = PathBuf::from("/tmp/test_memory_stability");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 32768, 32768, 32768, 32768).unwrap());
    let tx_manager = Arc::new(TransactionManager::new(
        epoch_manager.clone(),
        storage.clone(),
    ));
    let gc = Arc::new(GarbageCollector::new(
        epoch_manager,
        storage,
        GcConfig::default(),
    ));

    // Start background GC
    let gc_handle = Arc::clone(&gc).start_background_gc();

    // Run many transactions
    for i in 0..200 {
        let mut tx = tx_manager.begin_transaction().unwrap();
        tx.create_node(create_test_node(i, i as f32, i as f32, i as f32))
            .unwrap();
        tx.commit().unwrap();

        if i % 50 == 0 {
            let stats = gc.statistics();
            println!(
                "After {} transactions: GC cycles = {}, reclaimed = {} nodes",
                i, stats.cycles_run, stats.nodes_reclaimed
            );
        }
    }

    // Stop GC
    gc.stop_background_gc();
    gc_handle.join().unwrap();

    let final_stats = gc.statistics();
    println!(
        "Final GC stats: {} cycles, {} nodes reclaimed",
        final_stats.cycles_run, final_stats.nodes_reclaimed
    );
}

#[test]
fn test_bulk_operations() {
    let path = PathBuf::from("/tmp/test_bulk_operations");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 65536, 65536, 65536, 65536).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage);

    let start = Instant::now();

    // Single transaction with 1000 operations
    let mut tx = tx_manager.begin_transaction().unwrap();
    for i in 0..1000 {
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
    println!(
        "Bulk operation (1000 nodes in 1 tx) completed in {:?}",
        elapsed
    );
}
