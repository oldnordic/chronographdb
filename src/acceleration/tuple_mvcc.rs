//! Tuple-MVCC Implementation (Traditional Tuple-Level Versioning)
//!
//! This module implements classic tuple-level MVCC where each node/edge has multiple
//! versions tracked by begin_ts and end_ts timestamps. This is the traditional approach
//! used by PostgreSQL and other MVCC databases.

use crate::acceleration::mvcc_coordinator::{ModeSnapshot, MvccModeCoordinator};
use crate::concurrency::epoch::{Epoch, EpochManager};
use crate::storage::data_structures::{EdgeRec, NodeRec};
use anyhow::Result;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::Arc;

/// Tuple-level MVCC manager that stores multiple versions of each tuple
pub struct TupleMvcc {
    /// Epoch manager for unified timestamp coordination
    epoch_manager: Arc<EpochManager>,

    /// Node versions indexed by node_id
    node_versions: RwLock<HashMap<u64, Vec<NodeRec>>>,

    /// Edge versions indexed by (src, dst)
    edge_versions: RwLock<HashMap<(u64, u64), Vec<EdgeRec>>>,
}

impl TupleMvcc {
    /// Create a new Tuple-MVCC system
    pub fn new(epoch_manager: Arc<EpochManager>) -> Self {
        Self {
            epoch_manager,
            node_versions: RwLock::new(HashMap::new()),
            edge_versions: RwLock::new(HashMap::new()),
        }
    }

    /// Insert a new node version
    pub fn insert_node(&self, node: NodeRec) -> Result<()> {
        let mut versions = self.node_versions.write();
        let node_versions = versions.entry(node.id).or_insert_with(Vec::new);
        node_versions.push(node);
        Ok(())
    }

    /// Insert a new edge version
    pub fn insert_edge(&self, src: u64, dst: u64, edge: EdgeRec) -> Result<()> {
        let mut versions = self.edge_versions.write();
        let edge_versions = versions.entry((src, dst)).or_insert_with(Vec::new);
        edge_versions.push(edge);
        Ok(())
    }

    /// Get visible node version at a snapshot epoch
    pub fn get_node_at_epoch(&self, node_id: u64, epoch: Epoch) -> Option<NodeRec> {
        let versions = self.node_versions.read();
        versions
            .get(&node_id)?
            .iter()
            .filter(|v| v.begin_ts <= epoch.0 && (v.end_ts == u64::MAX || v.end_ts > epoch.0))
            .last()
            .copied()
    }

    /// Get visible edge versions at a snapshot epoch
    pub fn get_edges_at_epoch(&self, src: u64, epoch: Epoch) -> Vec<EdgeRec> {
        let versions = self.edge_versions.read();
        versions
            .iter()
            .filter(|((s, _), _)| *s == src)
            .flat_map(|(_, edges)| {
                edges
                    .iter()
                    .filter(|e| {
                        e.begin_ts <= epoch.0 && (e.end_ts == u64::MAX || e.end_ts > epoch.0)
                    })
                    .copied()
            })
            .collect()
    }
}

// ========== MVCC Mode Coordinator Implementation ==========

/// Snapshot wrapper for Tuple-MVCC that implements ModeSnapshot trait
pub struct TupleModeSnapshot {
    snapshot_epoch: Epoch,
    /// Snapshot of all node versions at this epoch
    node_snapshot: HashMap<u64, NodeRec>,
    /// Snapshot of all edge versions at this epoch
    edge_snapshot: HashMap<(u64, u64), EdgeRec>,
}

impl ModeSnapshot for TupleModeSnapshot {
    fn epoch(&self) -> Epoch {
        self.snapshot_epoch
    }

    fn read_node(&self, node_id: u64) -> Result<NodeRec> {
        self.node_snapshot
            .get(&node_id)
            .copied()
            .ok_or_else(|| anyhow::anyhow!("Node {} not found in Tuple-MVCC snapshot", node_id))
    }

    fn read_edges(&self, node: &NodeRec) -> Result<Vec<EdgeRec>> {
        let edges: Vec<EdgeRec> = self
            .edge_snapshot
            .iter()
            .filter(|((src, _), _)| *src == node.id)
            .map(|(_, edge)| *edge)
            .collect();
        Ok(edges)
    }

    fn is_valid(&self) -> bool {
        // Tuple snapshots are always valid (immutable snapshot data)
        true
    }
}

impl MvccModeCoordinator for TupleMvcc {
    fn create_snapshot(&self, epoch: Epoch) -> Result<Box<dyn ModeSnapshot>> {
        // Create snapshot by collecting visible versions at this epoch
        let node_snapshot = {
            let versions = self.node_versions.read();
            let mut snapshot = HashMap::new();
            for (node_id, versions) in versions.iter() {
                if let Some(visible_version) = versions
                    .iter()
                    .filter(|v| {
                        v.begin_ts <= epoch.0 && (v.end_ts == u64::MAX || v.end_ts > epoch.0)
                    })
                    .last()
                {
                    snapshot.insert(*node_id, *visible_version);
                }
            }
            snapshot
        };

        let edge_snapshot = {
            let versions = self.edge_versions.read();
            let mut snapshot = HashMap::new();
            for ((src, dst), versions) in versions.iter() {
                if let Some(visible_version) = versions
                    .iter()
                    .filter(|e| {
                        e.begin_ts <= epoch.0 && (e.end_ts == u64::MAX || e.end_ts > epoch.0)
                    })
                    .last()
                {
                    snapshot.insert((*src, *dst), *visible_version);
                }
            }
            snapshot
        };

        Ok(Box::new(TupleModeSnapshot {
            snapshot_epoch: epoch,
            node_snapshot,
            edge_snapshot,
        }))
    }

    fn apply_deltas(&self, _epoch: Epoch) -> Result<()> {
        // Tuple-MVCC doesn't use delta buffering, writes create new versions
        Ok(())
    }

    fn perform_gc(&self, min_active_epoch: Option<Epoch>) -> Result<()> {
        if let Some(min_epoch) = min_active_epoch {
            // Remove old versions before min_epoch
            let mut node_versions = self.node_versions.write();
            for versions in node_versions.values_mut() {
                versions.retain(|v| v.end_ts == u64::MAX || v.end_ts >= min_epoch.0);
            }

            let mut edge_versions = self.edge_versions.write();
            for versions in edge_versions.values_mut() {
                versions.retain(|e| e.end_ts == u64::MAX || e.end_ts >= min_epoch.0);
            }
        }
        Ok(())
    }

    fn get_statistics(&self) -> u64 {
        // Return total number of node versions
        let node_versions = self.node_versions.read();
        node_versions.values().map(|v| v.len()).sum::<usize>() as u64
    }

    fn begin_tx(&self) -> Result<Epoch> {
        Ok(self.epoch_manager.next_timestamp())
    }

    fn commit_tx(&self, _epoch: Epoch) -> Result<()> {
        // Commits happen via version insertion
        Ok(())
    }

    fn gc_epoch(&self, min_epoch: Epoch) -> Result<()> {
        // Remove versions before min_epoch
        let mut node_versions = self.node_versions.write();
        for versions in node_versions.values_mut() {
            versions.retain(|v| v.end_ts == u64::MAX || v.end_ts >= min_epoch.0);
        }

        let mut edge_versions = self.edge_versions.write();
        for versions in edge_versions.values_mut() {
            versions.retain(|e| e.end_ts == u64::MAX || e.end_ts >= min_epoch.0);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tuple_mvcc_basic_versioning() {
        let epoch_manager = Arc::new(EpochManager::new());
        let tuple_mvcc = TupleMvcc::new(epoch_manager.clone());

        // Insert first version
        let node_v1 = NodeRec {
            id: 1,
            x: 1.0,
            y: 2.0,
            z: 3.0,
            edge_off: 0,
            edge_len: 0,
            morton_code: 0,
            flags: 0,
            begin_ts: 100,
            end_ts: u64::MAX,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        };
        tuple_mvcc.insert_node(node_v1).unwrap();

        // Read at epoch 150
        let read_v1 = tuple_mvcc.get_node_at_epoch(1, Epoch::new(150));
        assert!(read_v1.is_some());
        assert_eq!(read_v1.unwrap().id, 1);
    }

    #[test]
    fn test_tuple_mvcc_multiple_versions() {
        let epoch_manager = Arc::new(EpochManager::new());
        let tuple_mvcc = TupleMvcc::new(epoch_manager.clone());

        // Insert version 1
        let mut node_v1 = NodeRec {
            id: 1,
            x: 1.0,
            y: 2.0,
            z: 3.0,
            edge_off: 0,
            edge_len: 0,
            morton_code: 0,
            flags: 0,
            begin_ts: 100,
            end_ts: u64::MAX,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        };
        tuple_mvcc.insert_node(node_v1).unwrap();

        // Close version 1 and insert version 2
        node_v1.end_ts = 200;
        let node_v2 = NodeRec {
            id: 1,
            x: 4.0, // Changed position
            y: 5.0,
            z: 6.0,
            edge_off: 0,
            edge_len: 0,
            morton_code: 0,
            flags: 0,
            begin_ts: 200,
            end_ts: u64::MAX,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        };

        {
            let mut versions = tuple_mvcc.node_versions.write();
            if let Some(node_versions) = versions.get_mut(&1) {
                node_versions[0].end_ts = 200;
            }
        }
        tuple_mvcc.insert_node(node_v2).unwrap();

        // Read at epoch 150 (should get v1)
        let read_v1 = tuple_mvcc.get_node_at_epoch(1, Epoch::new(150));
        assert!(read_v1.is_some());
        assert_eq!(read_v1.unwrap().x, 1.0);

        // Read at epoch 250 (should get v2)
        let read_v2 = tuple_mvcc.get_node_at_epoch(1, Epoch::new(250));
        assert!(read_v2.is_some());
        assert_eq!(read_v2.unwrap().x, 4.0);
    }
}
