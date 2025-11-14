//! Snapshot implementation for MVCC.
//!
//! This module provides consistent read views of the database at a specific
//! point in time, enabling readers to see a consistent snapshot without
//! blocking writers.

use crate::concurrency::epoch::{Epoch, EpochManager, Snapshot};
use crate::storage::data_structures::{EdgeRec, NodeRec, EDGE_FLAG_TOMBSTONE, NODE_FLAG_TOMBSTONE};
use crate::storage::manager::StorageManager;
use std::sync::Arc;

/// A consistent read view of the database at a specific point in time.
///
/// Snapshots provide read consistency by ensuring that readers see data
/// as it existed when the snapshot was created, regardless of concurrent writes.
pub struct ReadSnapshot {
    /// The underlying epoch-based snapshot.
    inner: Snapshot,

    /// Reference to the storage manager for data access.
    storage: Arc<StorageManager>,
}

impl ReadSnapshot {
    /// Create a new read snapshot.
    pub fn new(
        epoch: Epoch,
        epoch_manager: Arc<EpochManager>,
        storage: Arc<StorageManager>,
    ) -> Self {
        let inner = Snapshot::new(epoch, epoch_manager);
        Self { inner, storage }
    }

    /// Get a node record by its ID.
    ///
    /// This reads the node as it existed at the time the snapshot was created,
    /// ignoring any modifications made after that time.
    pub fn get_node(&self, node_id: u64) -> Option<NodeRec> {
        // Check for node versions visible to this snapshot based on MVCC visibility rules
        // A node version is visible if: begin_ts <= snapshot_ts AND (end_ts == 0 OR end_ts > snapshot_ts)
        let snapshot_ts = self.inner.epoch().as_u64();

        match self.storage.get_node_record(node_id) {
            Ok(node) => {
                // Check MVCC visibility and whether node is tombstoned
                let is_visible =
                    node.begin_ts <= snapshot_ts && (node.end_ts == 0 || node.end_ts > snapshot_ts);
                let is_not_tombstoned = node.flags & NODE_FLAG_TOMBSTONE == 0;

                if is_visible && is_not_tombstoned {
                    Some(node)
                } else {
                    None
                }
            }
            Err(_) => None,
        }
    }

    /// Get edge records for a specific node.
    ///
    /// This reads the edges as they existed at the time the snapshot was created,
    /// ignoring any modifications made after that time.
    pub fn get_edges(&self, node: &NodeRec) -> Vec<EdgeRec> {
        // Check for edge versions visible to this snapshot based on MVCC visibility rules
        let snapshot_ts = self.inner.epoch().as_u64();

        // Create an EdgeStore instance to access the read_adjacency method
        let edge_store = crate::storage::edge_store::EdgeStore::new();
        match edge_store.read_adjacency(&self.storage, node) {
            Ok(edges) => {
                // Filter edges based on MVCC visibility and tombstone status
                edges
                    .into_iter()
                    .filter(|edge| {
                        let is_visible = edge.begin_ts <= snapshot_ts
                            && (edge.end_ts == 0 || edge.end_ts > snapshot_ts);
                        let is_not_tombstoned = edge.flags & EDGE_FLAG_TOMBSTONE == 0;
                        is_visible && is_not_tombstoned
                    })
                    .collect()
            }
            Err(_) => Vec::new(),
        }
    }

    /// Check if this snapshot can see a record with the given write epoch.
    ///
    /// A record is visible if it was written before or at the same time as
    /// this snapshot's epoch.
    pub fn is_visible(&self, record_epoch: Epoch) -> bool {
        self.inner.is_visible(record_epoch)
    }

    /// Get the epoch this snapshot represents.
    pub fn epoch(&self) -> Epoch {
        self.inner.epoch()
    }
}

impl Clone for ReadSnapshot {
    fn clone(&self) -> Self {
        // Note: Cloning a ReadSnapshot creates a new reference to the same
        // underlying snapshot, which means the epoch manager will track
        // this as another active reader.
        Self {
            inner: self.inner.clone(),
            storage: Arc::clone(&self.storage),
        }
    }
}

/// Builder for creating transactions with specific isolation levels.
pub struct TransactionBuilder {
    /// The epoch manager for timestamp generation.
    epoch_manager: Arc<EpochManager>,

    /// The storage manager for data access.
    storage: Arc<StorageManager>,
}

impl TransactionBuilder {
    /// Create a new transaction builder.
    pub fn new(epoch_manager: Arc<EpochManager>, storage: Arc<StorageManager>) -> Self {
        Self {
            epoch_manager,
            storage,
        }
    }

    /// Begin a read-only transaction with snapshot isolation.
    ///
    /// This creates a consistent snapshot of the database as of the current time.
    pub fn begin_read_only(&self) -> ReadSnapshot {
        let epoch = self.epoch_manager.next_timestamp();
        ReadSnapshot::new(epoch, self.epoch_manager.clone(), self.storage.clone())
    }

    /// Begin a read-write transaction with snapshot isolation.
    ///
    /// This creates a consistent snapshot for reads and prepares a buffer
    /// for write operations.
    pub fn begin_read_write(&self) -> Transaction {
        let epoch = self.epoch_manager.next_timestamp();
        let snapshot = ReadSnapshot::new(epoch, self.epoch_manager.clone(), self.storage.clone());
        let delta_buffer = crate::concurrency::delta::DeltaBuffer::new();

        Transaction {
            snapshot,
            delta_buffer,
            is_committed: false,
            is_aborted: false,
        }
    }
}

/// A transaction with MVCC support.
///
/// Transactions provide atomicity, consistency, and isolation for database operations.
/// They operate on a consistent snapshot and buffer writes until commit.
pub struct Transaction {
    /// The read snapshot for consistent reads.
    snapshot: ReadSnapshot,

    /// The delta buffer for write operations.
    delta_buffer: crate::concurrency::delta::DeltaBuffer,

    /// Flag indicating if the transaction has been committed.
    is_committed: bool,

    /// Flag indicating if the transaction has been aborted.
    is_aborted: bool,
}

impl Transaction {
    /// Get a node record by its ID using this transaction's snapshot.
    pub fn get_node(&self, node_id: u64) -> Option<NodeRec> {
        // First check if this node has been modified in this transaction
        // For simplicity, we're not implementing this part in the prototype

        // Fall back to reading from the snapshot
        self.snapshot.get_node(node_id)
    }

    /// Get edge records for a specific node using this transaction's snapshot.
    pub fn get_edges(&self, node: &NodeRec) -> Vec<EdgeRec> {
        // First check if edges for this node have been modified in this transaction
        // For simplicity, we're not implementing this part in the prototype

        // Fall back to reading from the snapshot
        self.snapshot.get_edges(node)
    }

    /// Create a new node within this transaction.
    ///
    /// The node is buffered in the delta buffer and will be applied to
    /// the main storage on commit.
    pub fn create_node(&mut self, mut node: NodeRec) {
        if self.is_committed || self.is_aborted {
            panic!("Cannot modify committed or aborted transaction");
        }

        // Assign a transaction ID to the node
        let tx_id = self.snapshot.epoch().as_u64();
        node.flags = 0; // Clear any flags

        self.delta_buffer.add_node_create(node, tx_id);
    }

    /// Delete a node within this transaction.
    ///
    /// The deletion is buffered in the delta buffer and will be applied to
    /// the main storage on commit.
    pub fn delete_node(&mut self, node_id: u64) {
        if self.is_committed || self.is_aborted {
            panic!("Cannot modify committed or aborted transaction");
        }

        let tx_id = self.snapshot.epoch().as_u64();
        self.delta_buffer.add_node_delete(node_id, tx_id);
    }

    /// Create a new edge within this transaction.
    ///
    /// The edge is buffered in the delta buffer and will be applied to
    /// the main storage on commit.
    pub fn create_edge(&mut self, src_id: u64, dst_id: u64, weight: f32) {
        if self.is_committed || self.is_aborted {
            panic!("Cannot modify committed or aborted transaction");
        }

        let tx_id = self.snapshot.epoch().as_u64();
        self.delta_buffer
            .add_edge_create(src_id, dst_id, weight, tx_id);
    }

    /// Delete an edge within this transaction.
    ///
    /// The deletion is buffered in the delta buffer and will be applied to
    /// the main storage on commit.
    pub fn delete_edge(&mut self, src_id: u64, dst_id: u64) {
        if self.is_committed || self.is_aborted {
            panic!("Cannot modify committed or aborted transaction");
        }

        let tx_id = self.snapshot.epoch().as_u64();
        self.delta_buffer.add_edge_delete(src_id, dst_id, tx_id);
    }

    /// Commit this transaction.
    ///
    /// This applies all buffered write operations to the main storage.
    pub fn commit(mut self) -> Result<(), &'static str> {
        if self.is_committed {
            return Err("Transaction already committed");
        }
        if self.is_aborted {
            return Err("Cannot commit aborted transaction");
        }

        // Apply all buffered operations to the main storage
        // This would involve applying node and edge operations to the storage manager
        let operations = self.delta_buffer.drain();
        for op in operations {
            match op {
                crate::concurrency::delta::PendingOperation::NodeCreate(node_op) => {
                    // Apply node creation to storage manager
                    if self.snapshot.storage.write_node_at(&node_op.node).is_err() {
                        return Err("Failed to apply node creation during commit");
                    }
                }
                crate::concurrency::delta::PendingOperation::NodeDelete(node_op) => {
                    // Apply node deletion to storage manager
                    if self
                        .snapshot
                        .storage
                        .tombstone_node(node_op.node_id)
                        .is_err()
                    {
                        return Err("Failed to apply node deletion during commit");
                    }
                }
                crate::concurrency::delta::PendingOperation::EdgeCreate(edge_op) => {
                    // Apply edge creation to storage manager
                    let edge_rec = EdgeRec {
                        dst: edge_op.dst_id,
                        w: edge_op.weight,
                        flags: 0,
                        begin_ts: 0,
                        end_ts: 0,
                        tx_id: 0,
                        visibility: 1,
                        _padding: [0; 7],
                    };
                    if let Ok(edge_index) = self.snapshot.storage.append_edge_record(&edge_rec) {
                        if self
                            .snapshot
                            .storage
                            .register_edge_for_node(edge_op.src_id, edge_index)
                            .is_err()
                        {
                            return Err("Failed to register edge for node during commit");
                        }
                    } else {
                        return Err("Failed to append edge record during commit");
                    }
                }
                crate::concurrency::delta::PendingOperation::EdgeDelete(edge_op) => {
                    // Apply edge deletion to storage manager
                    if self
                        .snapshot
                        .storage
                        .tombstone_edge(edge_op.src_id, edge_op.dst_id)
                        .is_err()
                    {
                        return Err("Failed to apply edge deletion during commit");
                    }
                }
            }
        }

        // Mark the transaction as committed
        self.is_committed = true;
        Ok(())
    }

    /// Abort this transaction.
    ///
    /// This discards all buffered write operations without applying them.
    pub fn abort(mut self) -> Result<(), &'static str> {
        if self.is_committed {
            return Err("Cannot abort committed transaction");
        }
        if self.is_aborted {
            return Err("Transaction already aborted");
        }

        // Clear the delta buffer to discard all operations
        self.delta_buffer.clear();
        self.is_aborted = true;
        Ok(())
    }

    /// Check if this transaction has been committed.
    pub fn is_committed(&self) -> bool {
        self.is_committed
    }

    /// Check if this transaction has been aborted.
    pub fn is_aborted(&self) -> bool {
        self.is_aborted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::concurrency::epoch::EpochManager;
    use crate::storage::manager::StorageManager;
    use std::path::PathBuf;
    use std::sync::Arc;

    #[test]
    fn test_transaction_builder_creation() {
        let epoch_manager = Arc::new(EpochManager::new());
        let base_path = PathBuf::from("/tmp/test_storage");
        let storage = Arc::new(StorageManager::open(&base_path, 4096, 4096, 4096, 4096).unwrap());

        let builder = TransactionBuilder::new(epoch_manager, storage);

        // Test that we can create a read-only transaction
        let snapshot = builder.begin_read_only();
        assert_eq!(snapshot.epoch().as_u64(), 1); // First timestamp should be 1

        // Test that we can create a read-write transaction
        let transaction = builder.begin_read_write();
        assert_eq!(transaction.snapshot.epoch().as_u64(), 2); // Second timestamp should be 2
    }

    #[test]
    fn test_transaction_operations() {
        let epoch_manager = Arc::new(EpochManager::new());
        let base_path = PathBuf::from("/tmp/test_storage");
        let storage = Arc::new(StorageManager::open(&base_path, 4096, 4096, 4096, 4096).unwrap());

        let builder = TransactionBuilder::new(epoch_manager, storage);
        let mut transaction = builder.begin_read_write();

        // Test that we can perform operations on a transaction
        let node = NodeRec {
            id: 1,
            morton_code: 0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        };

        transaction.create_node(node);
        assert_eq!(transaction.delta_buffer.len(), 1);

        transaction.delete_node(2);
        assert_eq!(transaction.delta_buffer.len(), 2);

        transaction.create_edge(1, 2, 1.0);
        assert_eq!(transaction.delta_buffer.len(), 3);

        transaction.delete_edge(2, 3);
        assert_eq!(transaction.delta_buffer.len(), 4);
    }

    #[test]
    fn test_transaction_commit_abort() {
        let epoch_manager = Arc::new(EpochManager::new());
        let base_path = PathBuf::from("/tmp/test_storage");

        let storage = Arc::new(StorageManager::open(&base_path, 4096, 4096, 4096, 4096).unwrap());

        let builder = TransactionBuilder::new(epoch_manager, storage);
        let transaction = builder.begin_read_write();

        // Test commit -- Transaction::commit takes ownership of self, so we can't use it in an assertion
        assert!(transaction.commit().is_ok()); // This consumes the transaction

        // Create another transaction for abort test
        let transaction2 = builder.begin_read_write();

        // Test abort -- Transaction::abort takes ownership of self, so we can't use it in an assertion
        assert!(transaction2.abort().is_ok()); // This consumes the transaction2
    }
}
