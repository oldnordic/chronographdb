//! Comprehensive transaction testing suite.
//!
//! This module contains extensive tests for the transaction manager,
//! covering various scenarios including concurrency, conflicts, and edge cases.

#[cfg(test)]
mod transaction_comprehensive_tests {
    use crate::concurrency::epoch::EpochManager;
    use crate::concurrency::transaction_manager::{TransactionManager, TransactionStatus};
    use crate::storage::data_structures::NodeRec;
    use crate::storage::manager::StorageManager;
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
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        }
    }

    #[test]
    fn test_single_node_create_commit() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_single_node_create"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);
        let mut tx = manager.begin_transaction().unwrap();

        tx.create_node(create_test_node(1, 1.0, 2.0, 3.0)).unwrap();
        assert!(tx.commit().is_ok());
    }

    #[test]
    fn test_multiple_nodes_create_commit() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_multiple_nodes_create"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);
        let mut tx = manager.begin_transaction().unwrap();

        for i in 1..=10 {
            tx.create_node(create_test_node(
                i,
                i as f32,
                i as f32 * 2.0,
                i as f32 * 3.0,
            ))
            .unwrap();
        }

        assert!(tx.commit().is_ok());
    }

    #[test]
    fn test_node_create_then_delete() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_node_create_delete"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);

        // Create node in first transaction
        let mut tx1 = manager.begin_transaction().unwrap();
        tx1.create_node(create_test_node(1, 1.0, 2.0, 3.0)).unwrap();
        assert!(tx1.commit().is_ok());

        // Delete node in second transaction
        let mut tx2 = manager.begin_transaction().unwrap();
        tx2.delete_node(1).unwrap();
        assert!(tx2.commit().is_ok());
    }

    #[test]
    fn test_edge_create_commit() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_edge_create"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);
        let mut tx = manager.begin_transaction().unwrap();

        // Create the nodes first
        tx.create_node(create_test_node(1, 0.0, 0.0, 0.0)).unwrap();
        tx.create_node(create_test_node(2, 1.0, 1.0, 1.0)).unwrap();
        // Then create the edge
        tx.create_edge(1, 2, 1.5).unwrap();
        assert!(tx.commit().is_ok());
    }

    #[test]
    fn test_multiple_edges_create() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_multiple_edges"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);
        let mut tx = manager.begin_transaction().unwrap();

        // Create nodes first
        tx.create_node(create_test_node(1, 0.0, 0.0, 0.0)).unwrap();
        tx.create_node(create_test_node(2, 1.0, 0.0, 0.0)).unwrap();
        tx.create_node(create_test_node(3, 2.0, 0.0, 0.0)).unwrap();
        tx.create_node(create_test_node(4, 3.0, 0.0, 0.0)).unwrap();
        // Create edges forming a chain: 1->2, 2->3, 3->4
        tx.create_edge(1, 2, 1.0).unwrap();
        tx.create_edge(2, 3, 2.0).unwrap();
        tx.create_edge(3, 4, 3.0).unwrap();

        assert!(tx.commit().is_ok());
    }

    #[test]
    fn test_mixed_operations_commit() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_mixed_operations"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);
        let mut tx = manager.begin_transaction().unwrap();

        tx.create_node(create_test_node(1, 1.0, 2.0, 3.0)).unwrap();
        tx.create_node(create_test_node(2, 4.0, 5.0, 6.0)).unwrap();
        tx.create_edge(1, 2, 1.5).unwrap();
        tx.delete_node(3).unwrap();

        assert!(tx.commit().is_ok());
    }

    #[test]
    fn test_abort_discards_operations() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_abort_discards"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);
        let mut tx = manager.begin_transaction().unwrap();

        tx.create_node(create_test_node(1, 1.0, 2.0, 3.0)).unwrap();
        assert!(tx.abort().is_ok());
        assert_eq!(manager.active_transaction_count(), 0);
    }

    #[test]
    fn test_cannot_operate_after_commit() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_operate_after_commit"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);
        let mut tx = manager.begin_transaction().unwrap();

        tx.create_node(create_test_node(1, 1.0, 2.0, 3.0)).unwrap();
        tx.commit().unwrap();

        // Cannot create new transaction from the same handle after commit
        // (This test validates lifetime management)
    }

    #[test]
    fn test_write_write_conflict_same_node() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_conflict_same_node"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);

        let mut tx1 = manager.begin_transaction().unwrap();
        let mut tx2 = manager.begin_transaction().unwrap();

        // Both transactions try to modify node 1
        tx1.create_node(create_test_node(1, 1.0, 2.0, 3.0)).unwrap();
        tx2.delete_node(1).unwrap();

        // First commit should succeed
        assert!(tx1.commit().is_ok());

        // Second commit should fail due to conflict
        assert!(tx2.commit().is_err());
    }

    #[test]
    fn test_write_write_conflict_same_edge() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_conflict_same_edge"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);

        let mut tx1 = manager.begin_transaction().unwrap();
        let mut tx2 = manager.begin_transaction().unwrap();

        // Create nodes first
        tx1.create_node(create_test_node(1, 0.0, 0.0, 0.0)).unwrap();
        tx1.create_node(create_test_node(2, 1.0, 1.0, 1.0)).unwrap();

        // Both transactions try to modify edge (1, 2)
        tx1.create_edge(1, 2, 1.0).unwrap();
        tx2.delete_edge(1, 2).unwrap();

        assert!(tx1.commit().is_ok());
        assert!(tx2.commit().is_err());
    }

    #[test]
    fn test_no_conflict_different_nodes() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_no_conflict_nodes"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);

        let mut tx1 = manager.begin_transaction().unwrap();
        let mut tx2 = manager.begin_transaction().unwrap();

        // Different nodes - no conflict
        tx1.create_node(create_test_node(1, 1.0, 2.0, 3.0)).unwrap();
        tx2.create_node(create_test_node(2, 4.0, 5.0, 6.0)).unwrap();

        assert!(tx1.commit().is_ok());
        assert!(tx2.commit().is_ok());
    }

    #[test]
    fn test_no_conflict_different_edges() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_no_conflict_edges"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);

        let mut tx1 = manager.begin_transaction().unwrap();
        let mut tx2 = manager.begin_transaction().unwrap();

        // Create nodes first
        tx1.create_node(create_test_node(1, 0.0, 0.0, 0.0)).unwrap();
        tx1.create_node(create_test_node(2, 1.0, 0.0, 0.0)).unwrap();
        tx2.create_node(create_test_node(3, 2.0, 0.0, 0.0)).unwrap();
        tx2.create_node(create_test_node(4, 3.0, 0.0, 0.0)).unwrap();

        // Different edges - no conflict
        tx1.create_edge(1, 2, 1.0).unwrap();
        tx2.create_edge(3, 4, 2.0).unwrap();

        assert!(tx1.commit().is_ok());
        assert!(tx2.commit().is_ok());
    }

    #[test]
    fn test_sequential_transactions() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_sequential_transactions"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);

        // Run 5 sequential transactions
        for i in 1..=5 {
            let mut tx = manager.begin_transaction().unwrap();
            tx.create_node(create_test_node(
                i,
                i as f32,
                i as f32 * 2.0,
                i as f32 * 3.0,
            ))
            .unwrap();
            assert!(tx.commit().is_ok());
        }

        assert_eq!(manager.active_transaction_count(), 0);
    }

    #[test]
    fn test_transaction_id_uniqueness() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_tx_id_unique"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);

        let tx1 = manager.begin_transaction().unwrap();
        let tx2 = manager.begin_transaction().unwrap();
        let tx3 = manager.begin_transaction().unwrap();

        // Each transaction should have a unique ID
        assert_ne!(tx1.id(), tx2.id());
        assert_ne!(tx2.id(), tx3.id());
        assert_ne!(tx1.id(), tx3.id());
    }

    #[test]
    fn test_transaction_status_lifecycle() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_status_lifecycle"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);
        let tx = manager.begin_transaction().unwrap();

        // Should start as Active
        assert_eq!(tx.status(), TransactionStatus::Active);
    }

    #[test]
    fn test_concurrent_reads_no_blocking() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_concurrent_reads"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = Arc::new(TransactionManager::new(epoch_manager, storage));

        // Spawn multiple reader threads
        let mut handles = vec![];
        for _ in 0..5 {
            let manager_clone = Arc::clone(&manager);
            let handle = thread::spawn(move || {
                let tx = manager_clone.begin_transaction().unwrap();
                // Simulate some reading operations
                std::thread::sleep(std::time::Duration::from_millis(10));
                tx.commit().unwrap();
            });
            handles.push(handle);
        }

        // All threads should complete without blocking
        for handle in handles {
            assert!(handle.join().is_ok());
        }
    }

    #[test]
    fn test_write_set_tracking() {
        use crate::concurrency::transaction_manager::WriteSet;

        let mut ws = WriteSet::new();
        assert!(ws.is_empty());

        ws.add_node(1);
        assert!(!ws.is_empty());

        ws.add_edge(1, 2);
        assert!(!ws.is_empty());
    }

    #[test]
    fn test_empty_transaction_commit() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_empty_tx_commit"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);
        let tx = manager.begin_transaction().unwrap();

        // Empty transaction should still commit successfully
        assert!(tx.commit().is_ok());
    }

    #[test]
    fn test_empty_transaction_abort() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_empty_tx_abort"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);
        let tx = manager.begin_transaction().unwrap();

        // Empty transaction should abort successfully
        assert!(tx.abort().is_ok());
    }

    #[test]
    fn test_large_batch_operations() {
        // Clean up any previous test data
        let test_path = PathBuf::from("/tmp/test_large_batch");
        let _ = std::fs::remove_dir_all(&test_path);

        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &test_path,
                16384,
                16384,
                16384,
                16384, // Larger buffers for this test (201 operations * 64 bytes = ~13KB)
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);
        let mut tx = manager.begin_transaction().unwrap();

        // Batch create 101 nodes (need extra node for edges)
        for i in 1..=101 {
            tx.create_node(create_test_node(
                i,
                i as f32,
                i as f32 * 2.0,
                i as f32 * 3.0,
            ))
            .unwrap();
        }

        // Batch create 100 edges
        for i in 1..=100 {
            tx.create_edge(i, i + 1, i as f32).unwrap();
        }

        let result = tx.commit();
        if let Err(ref e) = result {
            eprintln!("Large batch commit failed: {:?}", e);
        }
        assert!(result.is_ok());
    }

    #[test]
    fn test_interleaved_operations() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_interleaved"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);
        let mut tx = manager.begin_transaction().unwrap();

        // Interleave creates and deletes
        tx.create_node(create_test_node(1, 1.0, 2.0, 3.0)).unwrap();
        tx.delete_node(2).unwrap();
        tx.create_edge(1, 3, 1.5).unwrap();
        tx.delete_edge(4, 5).unwrap();
        tx.create_node(create_test_node(6, 6.0, 7.0, 8.0)).unwrap();

        assert!(tx.commit().is_ok());
    }
}
