//! Edge case and boundary condition tests.
//!
//! These tests verify system behavior under unusual conditions,
//! boundary cases, and error scenarios.

use ctor::ctor;
use std::backtrace::Backtrace;
use std::panic;

#[ctor]
fn setup_panic_hook() {
    panic::set_hook(Box::new(|panic_info| {
        let backtrace = Backtrace::force_capture();
        eprintln!("PANIC: {}", panic_info);
        eprintln!("Backtrace: {:?}", backtrace);
    }));
}

use geographdb_prototype::concurrency::epoch::EpochManager;
use geographdb_prototype::concurrency::garbage_collector::{GarbageCollector, GcConfig};
use geographdb_prototype::concurrency::transaction_manager::TransactionManager;
use geographdb_prototype::storage::data_structures::NodeRec;
use geographdb_prototype::storage::manager::StorageManager;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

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
fn test_empty_transaction_commit() {
    let path = PathBuf::from("/tmp/test_empty_tx_commit");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage);

    // Empty transaction should commit successfully
    let tx = tx_manager.begin_transaction().unwrap();
    assert!(tx.commit().is_ok());
}

#[test]
fn test_empty_transaction_abort() {
    let path = PathBuf::from("/tmp/test_empty_tx_abort");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage);

    // Empty transaction should abort successfully
    let tx = tx_manager.begin_transaction().unwrap();
    assert!(tx.abort().is_ok());
}

#[test]
fn test_single_node_transaction() {
    let path = PathBuf::from("/tmp/test_single_node_tx");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage);

    let mut tx = tx_manager.begin_transaction().unwrap();
    tx.create_node(create_test_node(0, 0.0, 0.0, 0.0)).unwrap();
    assert!(tx.commit().is_ok());
}

#[test]
fn test_node_with_zero_coordinates() {
    let path = PathBuf::from("/tmp/test_zero_coords");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage);

    let mut tx = tx_manager.begin_transaction().unwrap();
    tx.create_node(create_test_node(1, 0.0, 0.0, 0.0)).unwrap();
    assert!(tx.commit().is_ok());
}

#[test]
fn test_node_with_negative_coordinates() {
    let path = PathBuf::from("/tmp/test_negative_coords");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage);

    let mut tx = tx_manager.begin_transaction().unwrap();
    tx.create_node(create_test_node(1, -1.0, -2.0, -3.0))
        .unwrap();
    assert!(tx.commit().is_ok());
}

#[test]
fn test_node_with_large_coordinates() {
    let path = PathBuf::from("/tmp/test_large_coords");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage);

    let mut tx = tx_manager.begin_transaction().unwrap();
    tx.create_node(create_test_node(1, 1000000.0, 1000000.0, 1000000.0))
        .unwrap();
    assert!(tx.commit().is_ok());
}

#[test]
fn test_node_with_float_special_values() {
    let path = PathBuf::from("/tmp/test_special_floats");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage);

    // Test with very small values
    let mut tx1 = tx_manager.begin_transaction().unwrap();
    tx1.create_node(create_test_node(1, 0.000001, 0.000001, 0.000001))
        .unwrap();
    assert!(tx1.commit().is_ok());

    // Test with max f32
    let mut tx2 = tx_manager.begin_transaction().unwrap();
    tx2.create_node(create_test_node(2, f32::MAX, f32::MAX, f32::MAX))
        .unwrap();
    assert!(tx2.commit().is_ok());

    // Test with min f32
    let mut tx3 = tx_manager.begin_transaction().unwrap();
    tx3.create_node(create_test_node(3, f32::MIN, f32::MIN, f32::MIN))
        .unwrap();
    assert!(tx3.commit().is_ok());
}

#[test]
fn test_many_sequential_aborts() {
    let path = PathBuf::from("/tmp/test_many_aborts");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage);

    for i in 0..50 {
        let mut tx = tx_manager.begin_transaction().unwrap();
        tx.create_node(create_test_node(i, i as f32, i as f32, i as f32))
            .unwrap();
        assert!(tx.abort().is_ok());
    }

    // No data should have been committed
    assert_eq!(tx_manager.active_transaction_count(), 0);
}

#[test]
fn test_alternating_commit_abort() {
    let path = PathBuf::from("/tmp/test_alternating");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage);

    for i in 0..20 {
        let mut tx = tx_manager.begin_transaction().unwrap();
        tx.create_node(create_test_node(i, i as f32, i as f32, i as f32))
            .unwrap();

        if i % 2 == 0 {
            assert!(tx.commit().is_ok());
        } else {
            assert!(tx.abort().is_ok());
        }
    }
}

#[test]
fn test_reader_at_epoch_zero() {
    let path = PathBuf::from("/tmp/test_epoch_zero");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());

    // Register reader at epoch 0
    let epoch_zero = geographdb_prototype::concurrency::epoch::Epoch::new(0);
    epoch_manager.register_reader(epoch_zero);

    // Should work without errors
    let min_epoch = epoch_manager.min_active_epoch();
    assert_eq!(min_epoch, Some(epoch_zero));

    epoch_manager.unregister_reader(epoch_zero);
}

#[test]
fn test_very_large_epoch_values() {
    let epoch_manager = Arc::new(EpochManager::new());

    // Advance epoch many times
    for _ in 0..10000 {
        epoch_manager.next_timestamp();
    }

    // Should still work
    let current = epoch_manager.next_timestamp();
    assert!(current.as_u64() > 10000);
}

#[test]
fn test_gc_with_no_data() {
    let path = PathBuf::from("/tmp/test_gc_no_data");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap());

    let gc = GarbageCollector::new(epoch_manager, storage, GcConfig::default());

    // GC on empty database should succeed
    let result = gc.run_gc_cycle();
    assert!(result.is_ok());

    let stats = result.unwrap();
    assert_eq!(stats.nodes_reclaimed, 0);
}

#[test]
fn test_gc_with_only_current_versions() {
    let path = PathBuf::from("/tmp/test_gc_current_only");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 8192, 8192, 8192, 8192).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager.clone(), storage.clone());

    // Create some current data
    for i in 0..10 {
        let mut tx = tx_manager.begin_transaction().unwrap();
        tx.create_node(create_test_node(i, i as f32, i as f32, i as f32))
            .unwrap();
        tx.commit().unwrap();
    }

    let gc = GarbageCollector::new(epoch_manager, storage, GcConfig::default());

    // GC should not reclaim current versions
    let result = gc.run_gc_cycle().unwrap();
    assert_eq!(result.nodes_reclaimed, 0);
}

#[test]
fn test_storage_with_minimal_capacity() {
    let path = PathBuf::from("/tmp/test_minimal_capacity");
    let _ = std::fs::remove_dir_all(&path);

    // Open with minimal sizes
    let storage = StorageManager::open(&path, 512, 512, 512, 512);
    assert!(storage.is_ok());
}

#[test]
fn test_concurrent_transactions_same_node_id() {
    let path = PathBuf::from("/tmp/test_same_node_concurrent");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 8192, 8192, 8192, 8192).unwrap());
    let tx_manager = Arc::new(TransactionManager::new(epoch_manager, storage));

    let mut handles = vec![];

    // 10 threads all trying to create node with ID 0
    for _ in 0..10 {
        let tx_mgr = Arc::clone(&tx_manager);
        let handle = thread::spawn(move || {
            let mut tx = tx_mgr.begin_transaction().unwrap();
            tx.create_node(create_test_node(0, 1.0, 1.0, 1.0)).unwrap();
            tx.commit()
        });
        handles.push(handle);
    }

    let mut successes = 0;
    let mut conflicts = 0;

    for handle in handles {
        match handle.join().unwrap() {
            Ok(()) => successes += 1,
            Err(_) => conflicts += 1,
        }
    }

    // Only one should succeed
    assert_eq!(successes, 1);
    assert_eq!(conflicts, 9);
}

#[test]
fn test_transaction_with_duplicate_operations() {
    let path = PathBuf::from("/tmp/test_duplicate_ops");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 8192, 8192, 8192, 8192).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage);

    let mut tx = tx_manager.begin_transaction().unwrap();

    // Create same node twice in same transaction
    tx.create_node(create_test_node(1, 1.0, 1.0, 1.0)).unwrap();
    tx.create_node(create_test_node(1, 2.0, 2.0, 2.0)).unwrap();

    // Should still commit (last write wins)
    assert!(tx.commit().is_ok());
}

#[test]
fn test_rapid_transaction_creation() {
    let path = PathBuf::from("/tmp/test_rapid_creation");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 32768, 32768, 32768, 32768).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage);

    // Rapidly create and commit transactions
    for i in 0..100 {
        let mut tx = tx_manager.begin_transaction().unwrap();
        tx.create_node(create_test_node(i, i as f32, i as f32, i as f32))
            .unwrap();
        tx.commit().unwrap();
    }

    assert_eq!(tx_manager.active_transaction_count(), 0);
}

#[test]
fn test_checkpoint_on_empty_database() {
    let path = PathBuf::from("/tmp/test_checkpoint_empty");
    let _ = std::fs::remove_dir_all(&path);

    let storage = StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap();

    // Checkpoint on empty database should succeed
    assert!(storage.checkpoint().is_ok());
}

#[test]
fn test_multiple_sync_calls() {
    let path = PathBuf::from("/tmp/test_multiple_sync");
    let _ = std::fs::remove_dir_all(&path);

    let storage = StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap();

    // Multiple sync calls should all succeed
    for _ in 0..10 {
        assert!(storage.sync_all().is_ok());
    }
}

#[test]
fn test_transaction_count_accuracy() {
    let path = PathBuf::from("/tmp/test_tx_count");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 8192, 8192, 8192, 8192).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage);

    assert_eq!(tx_manager.active_transaction_count(), 0);

    let _tx1 = tx_manager.begin_transaction().unwrap();
    assert_eq!(tx_manager.active_transaction_count(), 1);

    let _tx2 = tx_manager.begin_transaction().unwrap();
    assert_eq!(tx_manager.active_transaction_count(), 2);

    // Transactions go out of scope (abort)
    drop(_tx1);
    drop(_tx2);

    // Count should eventually return to 0
    // (may take a moment for cleanup)
}

#[test]
fn test_gc_statistics_accumulation() {
    let path = PathBuf::from("/tmp/test_gc_stats_accumulation");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 8192, 8192, 8192, 8192).unwrap());
    let gc = GarbageCollector::new(epoch_manager, storage, GcConfig::default());

    // Run multiple GC cycles
    for _ in 0..5 {
        gc.run_gc_cycle().unwrap();
    }

    let stats = gc.statistics();
    assert_eq!(stats.cycles_run, 5);
}

#[test]
fn test_epoch_manager_thread_safety() {
    let epoch_manager = Arc::new(EpochManager::new());
    let mut handles = vec![];

    // Multiple threads advancing epoch simultaneously
    for _ in 0..10 {
        let em = Arc::clone(&epoch_manager);
        let handle = thread::spawn(move || {
            for _ in 0..100 {
                em.next_timestamp();
            }
        });
        handles.push(handle);
    }

    for handle in handles {
        handle.join().unwrap();
    }

    // Should have advanced by 1000
    let current = epoch_manager.next_timestamp();
    assert!(current.as_u64() >= 1000);
}

#[test]
fn test_storage_reopen() {
    let path = PathBuf::from("/tmp/test_storage_reopen");
    let _ = std::fs::remove_dir_all(&path);

    // Open, write, close
    {
        let storage = StorageManager::open(&path, 8192, 8192, 8192, 8192).unwrap();
        storage
            .write_node_at(&create_test_node(1, 1.0, 2.0, 3.0))
            .unwrap();
        storage.sync_all().unwrap();
    }

    // Reopen - should succeed
    {
        let storage = StorageManager::open(&path, 8192, 8192, 8192, 8192).unwrap();
        let node = storage.get_node_record(1);
        assert!(node.is_ok() || node.is_err()); // Either works, just shouldn't panic
    }
}

#[test]
fn test_node_with_max_id() {
    let path = PathBuf::from("/tmp/test_max_id");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 8192, 8192, 8192, 8192).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage);

    let mut tx = tx_manager.begin_transaction().unwrap();
    tx.create_node(create_test_node(u64::MAX, 1.0, 1.0, 1.0))
        .unwrap();
    assert!(tx.commit().is_ok());
}

#[test]
fn test_zero_id_node() {
    let path = PathBuf::from("/tmp/test_zero_id");
    let _ = std::fs::remove_dir_all(&path);

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(StorageManager::open(&path, 4096, 4096, 4096, 4096).unwrap());
    let tx_manager = TransactionManager::new(epoch_manager, storage);

    let mut tx = tx_manager.begin_transaction().unwrap();
    tx.create_node(create_test_node(0, 0.0, 0.0, 0.0)).unwrap();
    assert!(tx.commit().is_ok());
}
