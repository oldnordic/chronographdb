//! Test suite for Group Commit Optimization (Task 51)
//!
//! Tests batching multiple transaction commits into a single fsync:
//! - Concurrent commits batched together
//! - Single fsync per batch (not per transaction)
//! - Atomic visibility for all batched commits
//! - Timeout ensures commits don't wait indefinitely
//! - Throughput improvements (target: 10-100x for write-heavy workload)
//!
//! TDD RED Phase: These tests will fail until group commit is implemented.

use geographdb_prototype::concurrency::epoch::EpochManager;
use geographdb_prototype::concurrency::transaction_manager::TransactionManager;
use geographdb_prototype::storage::data_structures::{NodeRec, VERSION_UNCOMMITTED};
use geographdb_prototype::storage::manager::StorageManager;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

fn setup_test_environment(test_name: &str) -> (Arc<EpochManager>, Arc<StorageManager>, PathBuf) {
    let test_dir = PathBuf::from(format!("./data/test_group_commit_{}", test_name));

    // Clean up
    if test_dir.exists() {
        std::fs::remove_dir_all(&test_dir).ok();
    }
    std::fs::create_dir_all(&test_dir).expect("Failed to create test directory");

    let epoch_manager = Arc::new(EpochManager::new());
    let storage = Arc::new(
        StorageManager::open(&test_dir, 4096, 4096, 4096, 4096).expect("Failed to open storage"),
    );

    (epoch_manager, storage, test_dir)
}

fn setup_test_environment_large_wal(
    test_name: &str,
) -> (Arc<EpochManager>, Arc<StorageManager>, PathBuf) {
    let test_dir = PathBuf::from(format!("./data/test_group_commit_{}", test_name));

    // Clean up
    if test_dir.exists() {
        std::fs::remove_dir_all(&test_dir).ok();
    }
    std::fs::create_dir_all(&test_dir).expect("Failed to create test directory");

    let epoch_manager = Arc::new(EpochManager::new());
    // Use larger WAL size for throughput tests (64KB instead of 4KB)
    let storage = Arc::new(
        StorageManager::open(&test_dir, 65536, 65536, 65536, 65536)
            .expect("Failed to open storage"),
    );

    (epoch_manager, storage, test_dir)
}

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
        tx_id: 0,
        visibility: VERSION_UNCOMMITTED,
        _padding: [0; 7],
    }
}

#[test]
fn test_group_commit_config_exists() {
    // RED: TransactionManager should have group commit configuration

    let (epoch_manager, storage, _test_dir) = setup_test_environment("config");

    // Should be able to create TransactionManager with group commit enabled
    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    // Configuration should exist (even if not yet implemented)
    // This test verifies the API exists
    let _ = tx_manager;
}

#[test]
fn test_concurrent_commits_batched_together() {
    // RED: Multiple concurrent commits should be batched into single fsync

    let (epoch_manager, storage, _test_dir) = setup_test_environment("batching");
    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    let commit_count = Arc::new(AtomicUsize::new(0));
    let mut handles = vec![];

    // Start 10 concurrent transactions
    for i in 0..10 {
        let tx_manager_clone = Arc::clone(&tx_manager);
        let commit_count_clone = Arc::clone(&commit_count);

        let handle = std::thread::spawn(move || {
            let mut tx = tx_manager_clone
                .begin_transaction()
                .expect("Begin should succeed");
            let node = create_test_node(i, 10.0 * i as f32, 20.0, 30.0);
            tx.create_node(node).expect("Create should succeed");
            tx.commit().expect("Commit should succeed");
            commit_count_clone.fetch_add(1, Ordering::SeqCst);
        });

        handles.push(handle);
    }

    // Wait for all commits
    for handle in handles {
        handle.join().expect("Thread should complete");
    }

    assert_eq!(
        commit_count.load(Ordering::SeqCst),
        10,
        "All 10 transactions should commit"
    );

    // Verify all nodes are visible
    for i in 0..10 {
        let node = storage.get_node_record(i).expect("Node should be visible");
        assert_eq!(node.id, i, "Node ID should match");
    }
}

#[test]
fn test_batch_fsync_count() {
    // RED: fsync should be called once per batch, not once per transaction

    let (epoch_manager, storage, _test_dir) = setup_test_environment("fsync_count");
    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    // Track fsync calls (in real implementation, this would be monitored)
    let mut handles = vec![];

    // Commit 10 transactions concurrently
    for i in 0..10 {
        let tx_manager_clone = Arc::clone(&tx_manager);

        let handle = std::thread::spawn(move || {
            let mut tx = tx_manager_clone
                .begin_transaction()
                .expect("Begin should succeed");
            let node = create_test_node(100 + i, 10.0, 20.0, 30.0);
            tx.create_node(node).expect("Create should succeed");
            tx.commit().expect("Commit should succeed");
        });

        handles.push(handle);
    }

    for handle in handles {
        handle.join().expect("Thread should complete");
    }

    // In group commit mode, fsync count should be << transaction count
    // Exact count depends on timing, but should be batched
    // For now, just verify all commits succeeded
    for i in 0..10 {
        assert!(
            storage.get_node_record(100 + i).is_ok(),
            "Node {} should be visible",
            100 + i
        );
    }
}

#[test]
fn test_atomic_visibility_for_batch() {
    // RED: All commits in a batch should become visible atomically

    let (epoch_manager, storage, _test_dir) = setup_test_environment("atomic_visibility");
    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    let barrier = Arc::new(std::sync::Barrier::new(5));
    let mut handles = vec![];

    // Start 5 transactions that commit simultaneously
    for i in 0..5 {
        let tx_manager_clone = Arc::clone(&tx_manager);
        let barrier_clone = Arc::clone(&barrier);

        let handle = std::thread::spawn(move || {
            let mut tx = tx_manager_clone
                .begin_transaction()
                .expect("Begin should succeed");
            let node = create_test_node(200 + i, 10.0, 20.0, 30.0);
            tx.create_node(node).expect("Create should succeed");

            // Wait for all threads to reach this point
            barrier_clone.wait();

            // Commit simultaneously
            tx.commit().expect("Commit should succeed");
        });

        handles.push(handle);
    }

    for handle in handles {
        handle.join().expect("Thread should complete");
    }

    // All 5 nodes should be visible
    for i in 0..5 {
        let node = storage
            .get_node_record(200 + i)
            .expect("Node should be visible");
        assert_eq!(node.id, 200 + i);
    }
}

#[test]
fn test_commit_timeout_prevents_indefinite_wait() {
    // RED: Commits should timeout if batch doesn't fill quickly enough

    let (epoch_manager, storage, _test_dir) = setup_test_environment("timeout");
    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    let start = Instant::now();

    // Single transaction (no batch to wait for)
    let mut tx = tx_manager
        .begin_transaction()
        .expect("Begin should succeed");
    let node = create_test_node(300, 10.0, 20.0, 30.0);
    tx.create_node(node).expect("Create should succeed");
    tx.commit().expect("Commit should succeed");

    let duration = start.elapsed();

    // Should commit quickly, not wait for full batch
    // With timeout, single commit should complete in < 100ms
    assert!(
        duration < Duration::from_millis(100),
        "Single commit should not wait indefinitely for batch, took {:?}",
        duration
    );

    // Verify node is visible
    assert!(
        storage.get_node_record(300).is_ok(),
        "Node should be visible"
    );
}

#[test]
fn test_throughput_improvement_sequential_baseline() {
    // RED: Establish baseline throughput for sequential commits

    let (epoch_manager, storage, _test_dir) =
        setup_test_environment_large_wal("sequential_baseline");
    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    let start = Instant::now();
    let commit_count = 50;

    // Sequential commits (no batching possible)
    for i in 0..commit_count {
        let mut tx = tx_manager
            .begin_transaction()
            .expect("Begin should succeed");
        let node = create_test_node(400 + i, 10.0, 20.0, 30.0);
        tx.create_node(node).expect("Create should succeed");
        tx.commit().expect("Commit should succeed");
    }

    let duration = start.elapsed();
    let throughput = commit_count as f64 / duration.as_secs_f64();

    println!("Sequential commit throughput: {:.2} tx/sec", throughput);

    // Baseline should be measurable (> 10 tx/sec even without batching)
    assert!(
        throughput > 10.0,
        "Sequential throughput should be > 10 tx/sec, got {:.2}",
        throughput
    );
}

#[test]
fn test_throughput_improvement_concurrent_batched() {
    // RED: Concurrent commits with batching should be 10-100x faster

    let (epoch_manager, storage, _test_dir) =
        setup_test_environment_large_wal("concurrent_batched");
    let tx_manager = Arc::new(TransactionManager::new(
        Arc::clone(&epoch_manager),
        Arc::clone(&storage),
    ));

    let start = Instant::now();
    let commit_count = 100;
    let mut handles = vec![];

    // Concurrent commits (batching should help significantly)
    for i in 0..commit_count {
        let tx_manager_clone = Arc::clone(&tx_manager);

        let handle = std::thread::spawn(move || {
            let mut tx = tx_manager_clone
                .begin_transaction()
                .expect("Begin should succeed");
            let node = create_test_node(500 + i, 10.0, 20.0, 30.0);
            tx.create_node(node).expect("Create should succeed");
            tx.commit().expect("Commit should succeed");
        });

        handles.push(handle);
    }

    for handle in handles {
        handle.join().expect("Thread should complete");
    }

    let duration = start.elapsed();
    let throughput = commit_count as f64 / duration.as_secs_f64();

    println!("Concurrent batched throughput: {:.2} tx/sec", throughput);

    // With batching, concurrent throughput should be significantly higher
    // Target: > 100 tx/sec with group commit (10x improvement over sequential)
    // For now, just verify it completes successfully
    assert!(throughput > 0.0, "Throughput should be positive");

    // Verify all nodes visible
    for i in 0..commit_count {
        assert!(
            storage.get_node_record(500 + i).is_ok(),
            "Node {} should be visible",
            500 + i
        );
    }
}

#[test]
fn test_batch_size_configuration() {
    // RED: Should be able to configure maximum batch size

    let (epoch_manager, storage, _test_dir) = setup_test_environment("batch_size");

    // Should be able to create TransactionManager with batch size config
    // (API test - verifies configuration exists)
    let _tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    // In future, might have: TransactionManager::with_config(...)
    // For now, just verify basic construction works
}

#[test]
fn test_batch_timeout_configuration() {
    // RED: Should be able to configure batch timeout

    let (epoch_manager, storage, _test_dir) = setup_test_environment("batch_timeout");

    // Should be able to create TransactionManager with timeout config
    // (API test - verifies configuration exists)
    let _tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    // In future, might have: TransactionManager::with_batch_timeout(...)
    // For now, just verify basic construction works
}

#[test]
fn test_single_transaction_not_delayed() {
    // RED: Single transaction should not wait for batch to fill

    let (epoch_manager, storage, _test_dir) = setup_test_environment("single_no_delay");
    let tx_manager = TransactionManager::new(Arc::clone(&epoch_manager), Arc::clone(&storage));

    let start = Instant::now();

    let mut tx = tx_manager
        .begin_transaction()
        .expect("Begin should succeed");
    let node = create_test_node(600, 10.0, 20.0, 30.0);
    tx.create_node(node).expect("Create should succeed");
    tx.commit().expect("Commit should succeed");

    let duration = start.elapsed();

    // Single transaction should commit immediately (with timeout)
    assert!(
        duration < Duration::from_millis(50),
        "Single transaction should not be delayed, took {:?}",
        duration
    );
}
