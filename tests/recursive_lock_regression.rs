// Regression test for recursive manifest lock bug (Bug #4)
//
// This test ensures that the recursive lock bug fixed in Session 4 doesn't regress.
// The bug was: mark_dirty() held the manifest lock and called update_manifest_lengths()
// which tried to acquire the manifest lock again, causing a deadlock.
//
// In debug builds, the ManifestGuard now detects recursive locks and panics immediately.

use geographdb_prototype::storage::manager::StorageManager;
use tempfile::tempdir;

const INITIAL_FILE_SIZE: u64 = 4096;

#[test]
#[cfg(debug_assertions)]
fn test_recursive_manifest_lock_detection() {
    // This test verifies that our debug assertion guard catches recursive locks.
    // In the buggy version, this would deadlock. With our fix, it should work.

    let temp = tempdir().expect("create tempdir");
    let base_path = temp.path().join("recursive_lock_test");

    let manager = StorageManager::open(
        &base_path,
        INITIAL_FILE_SIZE,
        INITIAL_FILE_SIZE,
        INITIAL_FILE_SIZE,
        INITIAL_FILE_SIZE,
    )
    .expect("open storage manager");

    // This used to cause a recursive lock:
    // mark_dirty() → lock manifest → update_manifest_lengths() → lock manifest again
    // Now it should work because we use the _inner pattern
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // Force a mark_dirty call by writing a node
        let node_id = manager.reserve_node_slot().expect("reserve node");

        let node = geographdb_prototype::storage::data_structures::NodeRec {
            id: node_id,
            morton_code: 0,
            x: 1.0,
            y: 2.0,
            z: 3.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,         // Added for Task 38
            visibility: 1,    // VERSION_COMMITTED
            _padding: [0; 7], // Added for alignment
        };

        // This calls mark_dirty() internally, which used to have the recursive lock bug
        manager
            .write_node_at(&node)
            .expect("write node should succeed");
    }));

    // The operation should succeed (not panic)
    assert!(
        result.is_ok(),
        "write_node_at should not panic - recursive lock bug is fixed"
    );
}

#[test]
#[cfg(debug_assertions)]
fn test_no_deadlock_on_append_edge() {
    // Another code path that could trigger recursive locks
    let temp = tempdir().expect("create tempdir");
    let base_path = temp.path().join("append_edge_test");

    let manager = StorageManager::open(
        &base_path,
        INITIAL_FILE_SIZE,
        INITIAL_FILE_SIZE,
        INITIAL_FILE_SIZE,
        INITIAL_FILE_SIZE,
    )
    .expect("open storage manager");

    // Create a node first
    let node_id = manager.reserve_node_slot().expect("reserve node");
    let node = geographdb_prototype::storage::data_structures::NodeRec {
        id: node_id,
        morton_code: 0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
        edge_off: 0,
        edge_len: 0,
        flags: 0,
        begin_ts: 0,
        end_ts: 0,
        tx_id: 0,         // Added for Task 38
        visibility: 1,    // VERSION_COMMITTED
        _padding: [0; 7], // Added for alignment
    };
    manager.write_node_at(&node).expect("write node");

    // Append an edge - this also calls mark_dirty()
    let edge = geographdb_prototype::storage::data_structures::EdgeRec {
        dst: node_id,
        w: 1.5,
        flags: 0,
        begin_ts: 0,
        end_ts: 0,
        tx_id: 0,         // Added for Task 38
        visibility: 1,    // VERSION_COMMITTED
        _padding: [0; 7], // Added for alignment
    };

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        manager
            .append_edge_record(&edge)
            .expect("append edge should succeed");
    }));

    assert!(
        result.is_ok(),
        "append_edge should not panic - no recursive lock"
    );
}

#[test]
fn test_concurrent_writes_no_deadlock() {
    // Test that multiple threads can write concurrently without deadlocking
    use std::sync::Arc;
    use std::thread;

    let temp = tempdir().expect("create tempdir");
    let base_path = temp.path().join("concurrent_test");

    let manager = Arc::new(
        StorageManager::open(
            &base_path,
            INITIAL_FILE_SIZE * 10, // Larger to accommodate concurrent writes
            INITIAL_FILE_SIZE * 10,
            INITIAL_FILE_SIZE * 10,
            INITIAL_FILE_SIZE * 10,
        )
        .expect("open storage manager"),
    );

    let mut handles = vec![];

    // Spawn multiple threads that write nodes
    for i in 0..4 {
        let manager_clone = Arc::clone(&manager);
        let handle = thread::spawn(move || {
            for j in 0..5 {
                let node_id = manager_clone.reserve_node_slot().expect("reserve node");
                let node = geographdb_prototype::storage::data_structures::NodeRec {
                    id: node_id,
                    morton_code: 0,
                    x: (i * 10 + j) as f32,
                    y: (i * 10 + j) as f32,
                    z: (i * 10 + j) as f32,
                    edge_off: 0,
                    edge_len: 0,
                    flags: 0,
                    begin_ts: 0,
                    end_ts: 0,
                    tx_id: 0,         // Added for Task 38
                    visibility: 1,    // VERSION_COMMITTED
                    _padding: [0; 7], // Added for alignment
                };
                manager_clone.write_node_at(&node).expect("write node");
            }
        });
        handles.push(handle);
    }

    // Wait for all threads to complete
    for handle in handles {
        handle.join().expect("thread should complete without panic");
    }

    // If we get here, no deadlock occurred
    println!("✅ All concurrent writes completed successfully - no deadlock!");
}
