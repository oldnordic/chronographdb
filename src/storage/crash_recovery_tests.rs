// Comprehensive Crash Recovery Tests
//
// Tests WAL replay correctness under various crash scenarios:
// - Crashes during write operations
// - Partial writes (torn pages)
// - Corruption detection
// - Checkpoint recovery
// - Multi-threaded crash scenarios

#[cfg(test)]
mod tests {
    use crate::storage::data_structures::{NodeRec, EdgeRec, WAL_ENTRY_NODE_CREATE};
    use crate::storage::wal::{Wal, WalBuilder, create_node_entry, create_edge_entry, delete_node_entry};
    use tempfile::TempDir;
    use std::fs::{File, OpenOptions};
    use std::io::{Write, Seek, SeekFrom};
    use std::sync::Arc;
    use std::thread;

    fn create_test_node(id: u64) -> NodeRec {
        NodeRec {
            id,
            morton_code: 0,
            x: id as f32,
            y: id as f32 * 2.0,
            z: id as f32 * 3.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: id,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        }
    }

    fn create_test_edge(dst: u64, weight: f32) -> EdgeRec {
        EdgeRec {
            dst,
            w: weight,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        }
    }

    #[test]
    fn test_crash_recovery_basic() {
        let temp_dir = TempDir::new().unwrap();
        let wal_path = temp_dir.path().join("test.wal");

        // Phase 1: Write entries and "crash" (drop WAL)
        {
            let wal = Wal::open(&wal_path, 10).unwrap();

            for i in 0..100 {
                let node = create_test_node(i);
                let entry = create_node_entry(&node, i);
                wal.append(entry).unwrap();
            }

            wal.flush().unwrap();
            // WAL dropped here (simulating crash after flush)
        }

        // Phase 2: Recovery - reopen and replay
        {
            let wal = Wal::open(&wal_path, 10).unwrap();
            let entries = wal.replay().unwrap();

            assert_eq!(entries.len(), 100);
            for (i, entry) in entries.iter().enumerate() {
                assert_eq!(entry.node_id, i as u64);
                assert_eq!(entry.x, i as f32);
                assert_eq!(entry.entry_type, WAL_ENTRY_NODE_CREATE);
            }
        }
    }

    #[test]
    fn test_crash_recovery_no_flush() {
        let temp_dir = TempDir::new().unwrap();
        let wal_path = temp_dir.path().join("no_flush.wal");

        // Phase 1: Write entries but DON'T flush (simulating crash before flush)
        {
            let wal = Wal::open(&wal_path, 100).unwrap(); // Large batch size

            for i in 0..50 {
                let node = create_test_node(i);
                let entry = create_node_entry(&node, i);
                wal.append(entry).unwrap();
            }

            // Drop without flush
        }

        // Phase 2: Recovery - entries not flushed should be lost
        {
            let wal = Wal::open(&wal_path, 10).unwrap();
            let entries = wal.replay().unwrap();

            // No entries should be recovered (never flushed)
            assert_eq!(entries.len(), 0);
        }
    }

    #[test]
    fn test_crash_recovery_partial_batch() {
        let temp_dir = TempDir::new().unwrap();
        let wal_path = temp_dir.path().join("partial_batch.wal");

        // Phase 1: Flush one batch, leave another unflushed
        {
            let wal = Wal::open(&wal_path, 10).unwrap();

            // First batch (will be auto-flushed)
            for i in 0..10 {
                let node = create_test_node(i);
                let entry = create_node_entry(&node, i);
                wal.append(entry).unwrap();
            }

            // Second partial batch (not flushed)
            for i in 10..15 {
                let node = create_test_node(i);
                let entry = create_node_entry(&node, i);
                wal.append(entry).unwrap();
            }

            // Drop without final flush
        }

        // Phase 2: Recovery - only first batch should be recovered
        {
            let wal = Wal::open(&wal_path, 10).unwrap();
            let entries = wal.replay().unwrap();

            assert_eq!(entries.len(), 10); // Only first batch
        }
    }

    #[test]
    fn test_crash_recovery_corrupted_entry() {
        let temp_dir = TempDir::new().unwrap();
        let wal_path = temp_dir.path().join("corrupted.wal");

        // Phase 1: Write valid entries
        {
            let wal = Wal::open(&wal_path, 10).unwrap();

            for i in 0..20 {
                let node = create_test_node(i);
                let entry = create_node_entry(&node, i);
                wal.append(entry).unwrap();
            }

            wal.flush().unwrap();
        }

        // Phase 2: Corrupt an entry in the middle
        {
            let mut file = OpenOptions::new()
                .write(true)
                .open(&wal_path)
                .unwrap();

            // Seek past header and corrupt 10th entry
            let header_size = std::mem::size_of::<crate::storage::wal::WalFileHeader>();
            let entry_size = std::mem::size_of::<crate::storage::wal::WalEntryWithCrc>();
            let corrupt_offset = header_size + (10 * entry_size);

            file.seek(SeekFrom::Start(corrupt_offset as u64)).unwrap();

            // Write garbage data
            let garbage = vec![0xFFu8; 32];
            file.write_all(&garbage).unwrap();
            file.sync_all().unwrap();
        }

        // Phase 3: Recovery - should stop at corrupted entry
        {
            let wal = Wal::open(&wal_path, 10).unwrap();
            let entries = wal.replay().unwrap();

            // Should recover entries before corruption
            assert!(entries.len() <= 10);
        }
    }

    #[test]
    fn test_crash_recovery_truncate_checkpoint() {
        let temp_dir = TempDir::new().unwrap();
        let wal_path = temp_dir.path().join("checkpoint.wal");

        // Phase 1: Write entries
        {
            let wal = Wal::open(&wal_path, 10).unwrap();

            for i in 0..50 {
                let node = create_test_node(i);
                let entry = create_node_entry(&node, i);
                wal.append(entry).unwrap();
            }

            wal.flush().unwrap();

            // Simulate checkpoint
            wal.truncate_after_checkpoint(50).unwrap();
        }

        // Phase 2: Write more entries after checkpoint
        {
            let wal = Wal::open(&wal_path, 10).unwrap();
            assert_eq!(wal.entry_count(), 0); // Truncated

            for i in 50..60 {
                let node = create_test_node(i);
                let entry = create_node_entry(&node, i);
                wal.append(entry).unwrap();
            }

            wal.flush().unwrap();
        }

        // Phase 3: Recovery - only entries after checkpoint
        {
            let wal = Wal::open(&wal_path, 10).unwrap();
            let entries = wal.replay().unwrap();

            assert_eq!(entries.len(), 10);
            assert_eq!(entries[0].node_id, 50);
        }
    }

    #[test]
    fn test_crash_recovery_interleaved_operations() {
        let temp_dir = TempDir::new().unwrap();
        let wal_path = temp_dir.path().join("interleaved.wal");

        // Write mix of node creates, edge creates, and deletes
        {
            let wal = Wal::open(&wal_path, 10).unwrap();

            for i in 0..20 {
                // Create node
                let node = create_test_node(i);
                wal.append(create_node_entry(&node, i * 3)).unwrap();

                // Create edge
                let edge = create_test_edge(i + 1, i as f32);
                wal.append(create_edge_entry(i, &edge, i * 3 + 1)).unwrap();

                // Delete previous node
                if i > 0 {
                    wal.append(delete_node_entry(i - 1, i * 3 + 2)).unwrap();
                }
            }

            wal.flush().unwrap();
        }

        // Recovery
        {
            let wal = Wal::open(&wal_path, 10).unwrap();
            let entries = wal.replay().unwrap();

            // 20 creates + 20 edges + 19 deletes = 59 entries
            assert_eq!(entries.len(), 59);
        }
    }

    #[test]
    fn test_crash_recovery_empty_wal() {
        let temp_dir = TempDir::new().unwrap();
        let wal_path = temp_dir.path().join("empty.wal");

        // Create empty WAL
        {
            let _wal = Wal::open(&wal_path, 10).unwrap();
            // Drop without writing anything
        }

        // Recovery of empty WAL
        {
            let wal = Wal::open(&wal_path, 10).unwrap();
            let entries = wal.replay().unwrap();

            assert_eq!(entries.len(), 0);
        }
    }

    #[test]
    fn test_crash_recovery_large_wal() {
        let temp_dir = TempDir::new().unwrap();
        let wal_path = temp_dir.path().join("large.wal");

        const ENTRY_COUNT: u64 = 10_000;

        // Write large number of entries
        {
            let wal = Wal::open(&wal_path, 100).unwrap();

            for i in 0..ENTRY_COUNT {
                let node = create_test_node(i);
                let entry = create_node_entry(&node, i);
                wal.append(entry).unwrap();

                // Flush every 1000 entries
                if (i + 1) % 1000 == 0 {
                    wal.flush().unwrap();
                }
            }

            wal.flush().unwrap();
        }

        // Recovery
        {
            let wal = Wal::open(&wal_path, 100).unwrap();
            let entries = wal.replay().unwrap();

            assert_eq!(entries.len(), ENTRY_COUNT as usize);

            // Verify first and last entries
            assert_eq!(entries[0].node_id, 0);
            assert_eq!(entries[ENTRY_COUNT as usize - 1].node_id, ENTRY_COUNT - 1);
        }
    }

    #[test]
    fn test_crash_recovery_concurrent_writers() {
        let temp_dir = TempDir::new().unwrap();
        let wal_path = temp_dir.path().join("concurrent.wal");

        // Multiple threads write concurrently
        {
            let wal = Arc::new(Wal::open(&wal_path, 50).unwrap());
            let mut handles = vec![];

            for thread_id in 0..10 {
                let wal_clone = Arc::clone(&wal);
                let handle = thread::spawn(move || {
                    for i in 0..100 {
                        let node_id = thread_id * 1000 + i;
                        let node = create_test_node(node_id);
                        let entry = create_node_entry(&node, node_id);
                        wal_clone.append(entry).unwrap();
                    }
                });
                handles.push(handle);
            }

            for handle in handles {
                handle.join().unwrap();
            }

            wal.flush().unwrap();
        }

        // Recovery
        {
            let wal = Wal::open(&wal_path, 50).unwrap();
            let entries = wal.replay().unwrap();

            // 10 threads * 100 entries = 1000 total
            assert_eq!(entries.len(), 1000);
        }
    }

    #[test]
    fn test_crash_recovery_multiple_flushes() {
        let temp_dir = TempDir::new().unwrap();
        let wal_path = temp_dir.path().join("multi_flush.wal");

        // Write and flush multiple times
        {
            let wal = Wal::open(&wal_path, 100).unwrap();

            for batch in 0..5 {
                for i in 0..20 {
                    let node_id = batch * 20 + i;
                    let node = create_test_node(node_id);
                    let entry = create_node_entry(&node, node_id);
                    wal.append(entry).unwrap();
                }
                wal.flush().unwrap();
            }
        }

        // Recovery
        {
            let wal = Wal::open(&wal_path, 100).unwrap();
            let entries = wal.replay().unwrap();

            assert_eq!(entries.len(), 100); // 5 batches * 20 entries
        }
    }

    #[test]
    fn test_crash_recovery_reopen_during_writes() {
        let temp_dir = TempDir::new().unwrap();
        let wal_path = temp_dir.path().join("reopen.wal");

        // Write some entries
        {
            let wal = Wal::open(&wal_path, 10).unwrap();

            for i in 0..30 {
                let node = create_test_node(i);
                let entry = create_node_entry(&node, i);
                wal.append(entry).unwrap();
            }

            wal.flush().unwrap();
        }

        // Reopen and write more
        {
            let wal = Wal::open(&wal_path, 10).unwrap();
            assert_eq!(wal.entry_count(), 30); // Previous entries preserved

            for i in 30..50 {
                let node = create_test_node(i);
                let entry = create_node_entry(&node, i);
                wal.append(entry).unwrap();
            }

            wal.flush().unwrap();
        }

        // Recovery
        {
            let wal = Wal::open(&wal_path, 10).unwrap();
            let entries = wal.replay().unwrap();

            assert_eq!(entries.len(), 50);
        }
    }

    #[test]
    fn test_crash_recovery_fsync_durability() {
        let temp_dir = TempDir::new().unwrap();
        let wal_path = temp_dir.path().join("fsync.wal");

        // Write entries with explicit flushes
        {
            let wal = Wal::open(&wal_path, 100).unwrap();

            for i in 0..10 {
                let node = create_test_node(i);
                let entry = create_node_entry(&node, i);
                wal.append(entry).unwrap();
                wal.flush().unwrap(); // Flush each entry individually
            }
        }

        // All entries should be durable
        {
            let wal = Wal::open(&wal_path, 100).unwrap();
            let entries = wal.replay().unwrap();

            assert_eq!(entries.len(), 10);
        }
    }

    #[test]
    fn test_crash_recovery_header_integrity() {
        let temp_dir = TempDir::new().unwrap();
        let wal_path = temp_dir.path().join("header.wal");

        // Create WAL with entries
        {
            let wal = Wal::open(&wal_path, 10).unwrap();

            for i in 0..25 {
                let node = create_test_node(i);
                let entry = create_node_entry(&node, i);
                wal.append(entry).unwrap();
            }

            wal.flush().unwrap();
        }

        // Verify header is correct on reopen
        {
            let wal = Wal::open(&wal_path, 10).unwrap();
            assert_eq!(wal.entry_count(), 25);

            let entries = wal.replay().unwrap();
            assert_eq!(entries.len(), 25);
        }
    }
}
