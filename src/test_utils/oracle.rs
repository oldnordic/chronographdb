//! Data integrity oracles for recovery testing
//!
//! Provides snapshot oracles, version tracking, and checksums to verify
//! correctness of recovery operations.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Snapshot oracle - stores pre-crash state for post-recovery comparison
#[derive(Clone)]
pub struct SnapshotOracle {
    /// Snapshot of committed node IDs and their data
    snapshots: Arc<Mutex<HashMap<String, NodeSnapshot>>>,
}

/// Snapshot of a node's state at a specific point in time
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NodeSnapshot {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub visibility: u8,
    pub tx_id: u64,
    pub timestamp: u64,
}

impl SnapshotOracle {
    /// Create a new snapshot oracle
    pub fn new() -> Self {
        Self {
            snapshots: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Record a snapshot with a label
    pub fn record_snapshot(&self, label: &str, nodes: Vec<NodeSnapshot>) {
        let mut snapshots = self.snapshots.lock().unwrap();
        snapshots.insert(
            label.to_string(),
            NodeSnapshot {
                id: 0, // Placeholder for collection
                x: 0.0,
                y: 0.0,
                z: 0.0,
                visibility: 0,
                tx_id: 0,
                timestamp: 0,
            },
        );

        // Store each node individually with label prefix
        for node in nodes {
            let key = format!("{}_{}", label, node.id);
            snapshots.insert(key, node);
        }
    }

    /// Get snapshot by label
    pub fn get_snapshot(&self, label: &str) -> Vec<NodeSnapshot> {
        let snapshots = self.snapshots.lock().unwrap();
        let mut result = Vec::new();

        for (key, snapshot) in snapshots.iter() {
            if key.starts_with(label) && key != label {
                result.push(snapshot.clone());
            }
        }

        result.sort_by_key(|n| n.id);
        result
    }

    /// Compare two snapshots for equality
    pub fn compare_snapshots(&self, label1: &str, label2: &str) -> bool {
        let snap1 = self.get_snapshot(label1);
        let snap2 = self.get_snapshot(label2);

        if snap1.len() != snap2.len() {
            return false;
        }

        snap1 == snap2
    }

    /// Clear all snapshots
    pub fn clear(&self) {
        let mut snapshots = self.snapshots.lock().unwrap();
        snapshots.clear();
    }
}

impl Default for SnapshotOracle {
    fn default() -> Self {
        Self::new()
    }
}

/// Version oracle - tracks per-key version counters
#[derive(Clone)]
pub struct VersionOracle {
    /// Map of key → (value, version_counter)
    versions: Arc<Mutex<HashMap<u64, (String, u64)>>>,
}

impl VersionOracle {
    /// Create a new version oracle
    pub fn new() -> Self {
        Self {
            versions: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Record a version for a key
    pub fn record_version(&self, key: u64, value: String, version: u64) {
        let mut versions = self.versions.lock().unwrap();
        versions.insert(key, (value, version));
    }

    /// Get version for a key
    pub fn get_version(&self, key: u64) -> Option<(String, u64)> {
        let versions = self.versions.lock().unwrap();
        versions.get(&key).cloned()
    }

    /// Verify version is monotonically increasing
    pub fn verify_monotonic(&self, key: u64, new_version: u64) -> bool {
        let versions = self.versions.lock().unwrap();
        if let Some((_, old_version)) = versions.get(&key) {
            new_version > *old_version
        } else {
            true // First version is always valid
        }
    }

    /// Clear all versions
    pub fn clear(&self) {
        let mut versions = self.versions.lock().unwrap();
        versions.clear();
    }
}

impl Default for VersionOracle {
    fn default() -> Self {
        Self::new()
    }
}

/// Checksum calculator for data integrity verification
pub struct Checksum;

impl Checksum {
    /// Calculate page checksum (payload || page_lsn)
    pub fn page_checksum(payload: &[u8], page_lsn: u64) -> u64 {
        let mut hasher = crc32fast::Hasher::new();
        hasher.update(payload);
        hasher.update(&page_lsn.to_le_bytes());
        hasher.finalize() as u64
    }

    /// Calculate record checksum (type || tx_id || lsn || payload)
    pub fn record_checksum(entry_type: u8, tx_id: u64, lsn: u64, payload: &[u8]) -> u64 {
        let mut hasher = crc32fast::Hasher::new();
        hasher.update(&[entry_type]);
        hasher.update(&tx_id.to_le_bytes());
        hasher.update(&lsn.to_le_bytes());
        hasher.update(payload);
        hasher.finalize() as u64
    }

    /// Calculate simple data checksum
    pub fn data_checksum(data: &[u8]) -> u64 {
        let hasher = crc32fast::Hasher::new();
        hasher.finalize() as u64 | (crc32fast::hash(data) as u64)
    }

    /// Verify checksums match
    pub fn verify(checksum1: u64, checksum2: u64) -> bool {
        checksum1 == checksum2
    }
}

/// Test environment with oracle support
pub struct TestEnv {
    pub snapshot_oracle: SnapshotOracle,
    pub version_oracle: VersionOracle,
}

impl TestEnv {
    /// Create a new test environment
    pub fn new() -> Self {
        Self {
            snapshot_oracle: SnapshotOracle::new(),
            version_oracle: VersionOracle::new(),
        }
    }

    /// Reset oracles
    pub fn reset(&self) {
        self.snapshot_oracle.clear();
        self.version_oracle.clear();
    }
}

impl Default for TestEnv {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_snapshot_oracle() {
        let oracle = SnapshotOracle::new();

        let nodes = vec![
            NodeSnapshot {
                id: 1,
                x: 10.0,
                y: 20.0,
                z: 30.0,
                visibility: 1,
                tx_id: 100,
                timestamp: 1000,
            },
            NodeSnapshot {
                id: 2,
                x: 15.0,
                y: 25.0,
                z: 35.0,
                visibility: 1,
                tx_id: 101,
                timestamp: 1001,
            },
        ];

        oracle.record_snapshot("pre_crash", nodes.clone());
        let retrieved = oracle.get_snapshot("pre_crash");

        assert_eq!(retrieved.len(), 2);
        assert_eq!(retrieved[0].id, 1);
        assert_eq!(retrieved[1].id, 2);
    }

    #[test]
    fn test_version_oracle() {
        let oracle = VersionOracle::new();

        oracle.record_version(1, "v1".to_string(), 1);
        assert_eq!(oracle.get_version(1), Some(("v1".to_string(), 1)));

        // Verify monotonicity
        assert!(oracle.verify_monotonic(1, 2));
        assert!(!oracle.verify_monotonic(1, 1));
        assert!(!oracle.verify_monotonic(1, 0));
    }

    #[test]
    fn test_checksums() {
        let data = b"test data";
        let checksum1 = Checksum::data_checksum(data);
        let checksum2 = Checksum::data_checksum(data);

        assert!(Checksum::verify(checksum1, checksum2));

        let different_data = b"different";
        let checksum3 = Checksum::data_checksum(different_data);
        assert!(!Checksum::verify(checksum1, checksum3));
    }
}
