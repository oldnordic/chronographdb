//! Test suite for WAL Transaction Boundary Support (Task 46)
//!
//! Tests the WAL schema extension for transaction boundaries:
//! - WalEntry has tx_id and lsn fields
//! - WAL_ENTRY_BEGIN_TX, COMMIT_TX, ABORT_TX entry types exist
//! - WAL append logic handles new entry types
//! - WalEntry serialization preserves new fields
//!
//! TDD RED Phase: These tests will fail until implementation is complete.

use bytemuck::{bytes_of, from_bytes, Pod, Zeroable};
use geographdb_prototype::storage::data_structures::{
    WalEntry, WAL_ENTRY_ABORT_TX, WAL_ENTRY_BEGIN_TX, WAL_ENTRY_COMMIT_TX, WAL_ENTRY_NODE_CREATE,
};
use geographdb_prototype::storage::wal::Wal;
use std::path::PathBuf;

fn setup_test_wal(test_name: &str) -> (PathBuf, Wal) {
    let test_dir = PathBuf::from(format!("./data/test_wal_tx_{}", test_name));

    // Clean up any existing test directory
    if test_dir.exists() {
        std::fs::remove_dir_all(&test_dir).expect("Failed to remove old test directory");
    }

    std::fs::create_dir_all(&test_dir).expect("Failed to create test directory");

    let wal_path = test_dir.join("test.wal");
    let wal = Wal::open(&wal_path, 10).expect("Failed to open WAL");

    (test_dir, wal)
}

#[test]
fn test_wal_entry_has_tx_id_field() {
    // RED: WalEntry should have tx_id field

    let entry = WalEntry::zeroed();

    // Verify tx_id field exists by accessing it
    let _tx_id: u64 = entry.tx_id;

    // Verify tx_id can be set
    let mut entry = WalEntry::zeroed();
    entry.tx_id = 42;
    assert_eq!(entry.tx_id, 42, "tx_id field should be settable");
}

#[test]
fn test_wal_entry_has_lsn_field() {
    // RED: WalEntry should have lsn (Log Sequence Number) field

    let entry = WalEntry::zeroed();

    // Verify lsn field exists by accessing it
    let _lsn: u64 = entry.lsn;

    // Verify lsn can be set
    let mut entry = WalEntry::zeroed();
    entry.lsn = 12345;
    assert_eq!(entry.lsn, 12345, "lsn field should be settable");
}

#[test]
fn test_wal_entry_pod_compatibility() {
    // RED: WalEntry with new fields must still be Pod + Zeroable

    // Verify Pod trait (zero-copy serialization)
    let entry = WalEntry {
        timestamp: 1000,
        node_id: 1,
        edge_dst: 2,
        x: 10.0,
        y: 20.0,
        z: 30.0,
        edge_w: 1.5,
        entry_type: WAL_ENTRY_NODE_CREATE,
        tx_id: 42,
        lsn: 12345,
        _padding: [0; 7],
    };

    // Should be able to convert to bytes and back
    let bytes = bytes_of(&entry);
    let reconstructed: &WalEntry = from_bytes(bytes);

    assert_eq!(
        reconstructed.tx_id, 42,
        "tx_id should survive serialization"
    );
    assert_eq!(reconstructed.lsn, 12345, "lsn should survive serialization");
    assert_eq!(
        reconstructed.timestamp, 1000,
        "timestamp should survive serialization"
    );
}

#[test]
fn test_begin_tx_entry_type_exists() {
    // RED: WAL_ENTRY_BEGIN_TX constant should exist

    let entry_type: u8 = WAL_ENTRY_BEGIN_TX;
    assert!(entry_type > 0, "WAL_ENTRY_BEGIN_TX should be defined");

    // Verify it's distinct from existing types
    assert_ne!(
        entry_type, WAL_ENTRY_NODE_CREATE,
        "BEGIN_TX should be distinct from NODE_CREATE"
    );
}

#[test]
fn test_commit_tx_entry_type_exists() {
    // RED: WAL_ENTRY_COMMIT_TX constant should exist

    let entry_type: u8 = WAL_ENTRY_COMMIT_TX;
    assert!(entry_type > 0, "WAL_ENTRY_COMMIT_TX should be defined");

    // Verify it's distinct from BEGIN_TX
    assert_ne!(
        entry_type, WAL_ENTRY_BEGIN_TX,
        "COMMIT_TX should be distinct from BEGIN_TX"
    );
}

#[test]
fn test_abort_tx_entry_type_exists() {
    // RED: WAL_ENTRY_ABORT_TX constant should exist

    let entry_type: u8 = WAL_ENTRY_ABORT_TX;
    assert!(entry_type > 0, "WAL_ENTRY_ABORT_TX should be defined");

    // Verify it's distinct from other TX entry types
    assert_ne!(
        entry_type, WAL_ENTRY_BEGIN_TX,
        "ABORT_TX should be distinct from BEGIN_TX"
    );
    assert_ne!(
        entry_type, WAL_ENTRY_COMMIT_TX,
        "ABORT_TX should be distinct from COMMIT_TX"
    );
}

#[test]
fn test_wal_append_begin_tx_entry() {
    // RED: WAL should accept BEGIN_TX entries

    let (_test_dir, wal) = setup_test_wal("append_begin_tx");

    let begin_entry = WalEntry {
        timestamp: 1000,
        node_id: 0,
        edge_dst: 0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
        edge_w: 0.0,
        entry_type: WAL_ENTRY_BEGIN_TX,
        tx_id: 42,
        lsn: 1,
        _padding: [0; 7],
    };

    let result = wal.append(begin_entry);
    assert!(result.is_ok(), "WAL should accept BEGIN_TX entries");

    // Flush to ensure write
    wal.flush().expect("Flush should succeed");
}

#[test]
fn test_wal_append_commit_tx_entry() {
    // RED: WAL should accept COMMIT_TX entries

    let (_test_dir, wal) = setup_test_wal("append_commit_tx");

    let commit_entry = WalEntry {
        timestamp: 2000,
        node_id: 0,
        edge_dst: 0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
        edge_w: 0.0,
        entry_type: WAL_ENTRY_COMMIT_TX,
        tx_id: 42,
        lsn: 100,
        _padding: [0; 7],
    };

    let result = wal.append(commit_entry);
    assert!(result.is_ok(), "WAL should accept COMMIT_TX entries");

    wal.flush().expect("Flush should succeed");
}

#[test]
fn test_wal_append_abort_tx_entry() {
    // RED: WAL should accept ABORT_TX entries

    let (_test_dir, wal) = setup_test_wal("append_abort_tx");

    let abort_entry = WalEntry {
        timestamp: 3000,
        node_id: 0,
        edge_dst: 0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
        edge_w: 0.0,
        entry_type: WAL_ENTRY_ABORT_TX,
        tx_id: 42,
        lsn: 200,
        _padding: [0; 7],
    };

    let result = wal.append(abort_entry);
    assert!(result.is_ok(), "WAL should accept ABORT_TX entries");

    wal.flush().expect("Flush should succeed");
}

#[test]
fn test_wal_transaction_sequence() {
    // RED: WAL should handle complete transaction sequence (BEGIN → operations → COMMIT)

    let (_test_dir, wal) = setup_test_wal("tx_sequence");

    let tx_id = 42;
    let mut lsn = 1;

    // BEGIN transaction
    let begin_entry = WalEntry {
        timestamp: 1000,
        node_id: 0,
        edge_dst: 0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
        edge_w: 0.0,
        entry_type: WAL_ENTRY_BEGIN_TX,
        tx_id,
        lsn,
        _padding: [0; 7],
    };
    wal.append(begin_entry).expect("BEGIN_TX should succeed");
    lsn += 1;

    // Node operation
    let node_entry = WalEntry {
        timestamp: 1001,
        node_id: 1,
        edge_dst: 0,
        x: 10.0,
        y: 20.0,
        z: 30.0,
        edge_w: 0.0,
        entry_type: WAL_ENTRY_NODE_CREATE,
        tx_id,
        lsn,
        _padding: [0; 7],
    };
    wal.append(node_entry).expect("NODE_CREATE should succeed");
    lsn += 1;

    // COMMIT transaction
    let commit_entry = WalEntry {
        timestamp: 1002,
        node_id: 0,
        edge_dst: 0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
        edge_w: 0.0,
        entry_type: WAL_ENTRY_COMMIT_TX,
        tx_id,
        lsn,
        _padding: [0; 7],
    };
    wal.append(commit_entry).expect("COMMIT_TX should succeed");

    wal.flush().expect("Flush should succeed");
}

#[test]
fn test_wal_replay_preserves_tx_boundaries() {
    // RED: WAL replay should preserve tx_id and lsn across write/read cycle

    let (_test_dir, wal) = setup_test_wal("replay_tx");

    // Write transaction sequence
    let tx_id = 42;
    let begin_entry = WalEntry {
        timestamp: 1000,
        node_id: 0,
        edge_dst: 0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
        edge_w: 0.0,
        entry_type: WAL_ENTRY_BEGIN_TX,
        tx_id,
        lsn: 1,
        _padding: [0; 7],
    };
    wal.append(begin_entry).expect("Append should succeed");
    wal.flush().expect("Flush should succeed");

    // Replay WAL
    let replayed_entries = wal.replay().expect("Replay should succeed");

    // Verify tx_id and lsn preserved
    assert_eq!(replayed_entries.len(), 1, "Should replay 1 entry");
    assert_eq!(
        replayed_entries[0].tx_id, tx_id,
        "tx_id should be preserved in replay"
    );
    assert_eq!(
        replayed_entries[0].lsn, 1,
        "lsn should be preserved in replay"
    );
    assert_eq!(
        replayed_entries[0].entry_type, WAL_ENTRY_BEGIN_TX,
        "entry_type should be preserved"
    );
}
