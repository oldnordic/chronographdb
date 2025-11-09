//! Integration tests for garbage collection.
//!
//! These tests verify GC behavior under various scenarios including
//! concurrent transactions, memory pressure, and long-running workloads.

#[cfg(test)]
mod gc_integration_tests {
    use crate::concurrency::epoch::{Epoch, EpochManager};
    use crate::concurrency::garbage_collector::{
        GarbageCollector, GcConfig, VersionChainEntry, VersionChainManager,
    };
    use crate::concurrency::transaction_manager::TransactionManager;
    use crate::storage::data_structures::NodeRec;
    use crate::storage::manager::StorageManager;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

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
    fn test_gc_with_active_readers() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_gc_with_readers"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let gc = GarbageCollector::new(
            Arc::clone(&epoch_manager),
            Arc::clone(&storage),
            GcConfig::default(),
        );

        // Advance epoch manager to epoch 5
        for _ in 0..5 {
            epoch_manager.next_timestamp();
        }

        // Register an active reader at epoch 5
        let reader_epoch = Epoch::new(5);
        epoch_manager.register_reader(reader_epoch);

        // Safe epoch should be 5 (the active reader's epoch)
        let safe = gc.calculate_safe_epoch();
        assert_eq!(safe, reader_epoch);

        // Unregister the reader and advance epoch
        epoch_manager.unregister_reader(reader_epoch);
        let current_epoch = epoch_manager.next_timestamp();

        // Safe epoch should now be current (greater than reader_epoch)
        let safe_after = gc.calculate_safe_epoch();
        assert!(safe_after >= current_epoch);
    }

    #[test]
    fn test_gc_with_multiple_readers() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_gc_multiple_readers"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let gc = GarbageCollector::new(epoch_manager.clone(), storage, GcConfig::default());

        // Register readers at different epochs
        epoch_manager.register_reader(Epoch::new(10));
        epoch_manager.register_reader(Epoch::new(15));
        epoch_manager.register_reader(Epoch::new(20));

        // Safe epoch should be minimum (10)
        let safe = gc.calculate_safe_epoch();
        assert_eq!(safe, Epoch::new(10));
    }

    #[test]
    fn test_gc_statistics_tracking() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(&PathBuf::from("/tmp/test_gc_stats"), 4096, 4096, 4096, 4096)
                .unwrap(),
        );

        let gc = GarbageCollector::new(epoch_manager, storage, GcConfig::default());

        // Initial stats should be zero
        let stats = gc.statistics();
        assert_eq!(stats.cycles_run, 0);
        assert_eq!(stats.nodes_reclaimed, 0);

        // Run a GC cycle
        gc.run_gc_cycle().unwrap();

        // Cycles should increment
        let stats_after = gc.statistics();
        assert_eq!(stats_after.cycles_run, 1);
    }

    #[test]
    fn test_gc_with_concurrent_transactions() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_gc_concurrent_tx"),
                8192,
                8192,
                8192,
                8192,
            )
            .unwrap(),
        );

        let gc = Arc::new(GarbageCollector::new(
            Arc::clone(&epoch_manager),
            Arc::clone(&storage),
            GcConfig {
                interval_ms: 100,
                min_versions_threshold: 10,
                auto_gc: false,
            },
        ));

        let tx_manager = Arc::new(TransactionManager::new(
            Arc::clone(&epoch_manager),
            Arc::clone(&storage),
        ));

        // Run transactions while GC is active
        let tx_handle = {
            let tx_mgr = Arc::clone(&tx_manager);
            thread::spawn(move || {
                for i in 0..10 {
                    let mut tx = tx_mgr.begin_transaction().unwrap();
                    tx.create_node(create_test_node(i, i as f32, i as f32, i as f32))
                        .unwrap();
                    tx.commit().unwrap();
                }
            })
        };

        // Run GC cycles
        let gc_handle = {
            let gc = Arc::clone(&gc);
            thread::spawn(move || {
                for _ in 0..5 {
                    gc.run_gc_cycle().unwrap();
                    thread::sleep(Duration::from_millis(50));
                }
            })
        };

        // Wait for both to complete
        tx_handle.join().unwrap();
        gc_handle.join().unwrap();

        // Both should complete without errors
        let stats = gc.statistics();
        assert!(stats.cycles_run >= 5);
    }

    #[test]
    fn test_gc_memory_pressure_estimation() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_gc_pressure"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let gc = GarbageCollector::new(epoch_manager, storage, GcConfig::default());

        // Initially, memory pressure should be low
        let pressure = gc.estimate_memory_pressure();
        assert!(pressure >= 0.0 && pressure <= 1.0);
    }

    #[test]
    fn test_gc_safe_to_reclaim_check() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_gc_safe_reclaim"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let gc = GarbageCollector::new(epoch_manager.clone(), storage, GcConfig::default());

        // Register reader at epoch 10
        epoch_manager.register_reader(Epoch::new(10));

        // Recalculate safe epoch
        gc.calculate_safe_epoch();

        // Version ending before epoch 10 should be reclaimable
        assert!(gc.is_safe_to_reclaim(5));
        assert!(gc.is_safe_to_reclaim(9));

        // Version ending at or after epoch 10 should NOT be reclaimable
        assert!(!gc.is_safe_to_reclaim(10));
        assert!(!gc.is_safe_to_reclaim(15));

        // Current version (end_ts == 0) should NOT be reclaimable
        assert!(!gc.is_safe_to_reclaim(0));
    }

    #[test]
    fn test_version_chain_with_gc() {
        let manager = VersionChainManager::new();

        // Add versions for entity 1
        manager.add_version(
            1,
            VersionChainEntry {
                begin_ts: Epoch::new(10),
                end_ts: Epoch::new(20),
                storage_offset: 0,
                size_bytes: 64,
            },
        );

        manager.add_version(
            1,
            VersionChainEntry {
                begin_ts: Epoch::new(20),
                end_ts: Epoch::new(30),
                storage_offset: 64,
                size_bytes: 64,
            },
        );

        manager.add_version(
            1,
            VersionChainEntry {
                begin_ts: Epoch::new(30),
                end_ts: Epoch::new(0), // Current
                storage_offset: 128,
                size_bytes: 64,
            },
        );

        assert_eq!(manager.version_count(1), 3);

        // GC with safe epoch 25 should remove first version
        let removed = manager.gc_versions(1, Epoch::new(25));
        assert_eq!(removed, 1);
        assert_eq!(manager.version_count(1), 2);

        // GC with safe epoch 35 should remove second version
        let removed = manager.gc_versions(1, Epoch::new(35));
        assert_eq!(removed, 1);
        assert_eq!(manager.version_count(1), 1);

        // Last version is current, should not be removed
        let removed = manager.gc_versions(1, Epoch::new(100));
        assert_eq!(removed, 0);
        assert_eq!(manager.version_count(1), 1);
    }

    #[test]
    fn test_version_chain_time_travel_query() {
        let manager = VersionChainManager::new();

        // Add versions for entity 1
        manager.add_version(
            1,
            VersionChainEntry {
                begin_ts: Epoch::new(10),
                end_ts: Epoch::new(20),
                storage_offset: 100,
                size_bytes: 64,
            },
        );

        manager.add_version(
            1,
            VersionChainEntry {
                begin_ts: Epoch::new(20),
                end_ts: Epoch::new(30),
                storage_offset: 200,
                size_bytes: 64,
            },
        );

        manager.add_version(
            1,
            VersionChainEntry {
                begin_ts: Epoch::new(30),
                end_ts: Epoch::new(0),
                storage_offset: 300,
                size_bytes: 64,
            },
        );

        // Query at epoch 15 should see first version
        let v15 = manager.get_visible_version(1, Epoch::new(15)).unwrap();
        assert_eq!(v15.storage_offset, 100);

        // Query at epoch 25 should see second version
        let v25 = manager.get_visible_version(1, Epoch::new(25)).unwrap();
        assert_eq!(v25.storage_offset, 200);

        // Query at epoch 35 should see third version
        let v35 = manager.get_visible_version(1, Epoch::new(35)).unwrap();
        assert_eq!(v35.storage_offset, 300);
    }

    #[test]
    fn test_gc_background_thread_lifecycle() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_gc_background"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let gc = Arc::new(GarbageCollector::new(
            epoch_manager,
            storage,
            GcConfig {
                interval_ms: 50,
                min_versions_threshold: 10,
                auto_gc: true,
            },
        ));

        // Start background GC
        let handle = Arc::clone(&gc).start_background_gc();

        // Let it run for a bit
        thread::sleep(Duration::from_millis(200));

        // Stop background GC
        gc.stop_background_gc();

        // Wait for thread to finish
        handle.join().unwrap();

        // Should have run multiple cycles
        let stats = gc.statistics();
        assert!(stats.cycles_run >= 2);
    }

    #[test]
    fn test_gc_statistics_reset() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(&PathBuf::from("/tmp/test_gc_reset"), 4096, 4096, 4096, 4096)
                .unwrap(),
        );

        let gc = GarbageCollector::new(epoch_manager, storage, GcConfig::default());

        // Run some GC cycles
        gc.run_gc_cycle().unwrap();
        gc.run_gc_cycle().unwrap();

        let stats = gc.statistics();
        assert_eq!(stats.cycles_run, 2);

        // Reset statistics
        gc.reset_statistics();

        let stats_after = gc.statistics();
        assert_eq!(stats_after.cycles_run, 0);
    }

    #[test]
    fn test_gc_with_long_running_reader() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_gc_long_reader"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let gc = Arc::new(GarbageCollector::new(
            Arc::clone(&epoch_manager),
            Arc::clone(&storage),
            GcConfig::default(),
        ));

        // Register a long-running reader at epoch 5
        let reader_epoch = Epoch::new(5);
        epoch_manager.register_reader(reader_epoch);

        // Advance time with new timestamps
        for _ in 0..10 {
            epoch_manager.next_timestamp();
        }

        // Safe epoch should still be 5 (pinned by the reader)
        let safe = gc.calculate_safe_epoch();
        assert_eq!(safe, reader_epoch);

        // This means versions ending before epoch 5 can be GC'd,
        // but versions 5+ cannot be (they might be visible to the reader)
        assert!(gc.is_safe_to_reclaim(4));
        assert!(!gc.is_safe_to_reclaim(5));
        assert!(!gc.is_safe_to_reclaim(6));
    }

    #[test]
    fn test_gc_handles_no_active_readers() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_gc_no_readers"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let gc = GarbageCollector::new(epoch_manager.clone(), storage, GcConfig::default());

        // Advance time
        let current = epoch_manager.next_timestamp();

        // With no active readers, safe epoch should be current or later
        let safe = gc.calculate_safe_epoch();
        assert!(safe >= current);
    }

    #[test]
    fn test_version_chain_manager_multiple_entities() {
        let manager = VersionChainManager::new();

        // Add versions for multiple entities
        for entity_id in 1..=5 {
            manager.add_version(
                entity_id,
                VersionChainEntry {
                    begin_ts: Epoch::new(10),
                    end_ts: Epoch::new(20),
                    storage_offset: entity_id * 100,
                    size_bytes: 64,
                },
            );

            manager.add_version(
                entity_id,
                VersionChainEntry {
                    begin_ts: Epoch::new(20),
                    end_ts: Epoch::new(0),
                    storage_offset: entity_id * 100 + 64,
                    size_bytes: 64,
                },
            );
        }

        assert_eq!(manager.entity_count(), 5);

        // Each entity should have 2 versions
        for entity_id in 1..=5 {
            assert_eq!(manager.version_count(entity_id), 2);
        }

        // GC old versions
        for entity_id in 1..=5 {
            let removed = manager.gc_versions(entity_id, Epoch::new(25));
            assert_eq!(removed, 1);
        }

        // Each entity should now have 1 version
        for entity_id in 1..=5 {
            assert_eq!(manager.version_count(entity_id), 1);
        }
    }
}
