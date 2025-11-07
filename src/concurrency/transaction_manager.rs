//! Transaction Manager for coordinating MVCC transactions.
//!
//! This module provides proper transaction lifecycle management with:
//! - Conflict detection (write-write conflicts)
//! - Two-phase commit (validate then apply)
//! - Rollback on failure
//! - Concurrent transaction tracking
//! - WAL integration for durability

use std::sync::Arc;
use std::collections::{HashMap, HashSet};
use std::fmt;
use parking_lot::{RwLock, Mutex};
use crate::concurrency::epoch::{Epoch, EpochManager};
use crate::storage::manager::StorageManager;
use crate::storage::data_structures::{
    NodeRec, EdgeRec, WalEntry,
    WAL_ENTRY_BEGIN_TX, WAL_ENTRY_COMMIT_TX, WAL_ENTRY_ABORT_TX,
    WAL_ENTRY_NODE_CREATE, WAL_ENTRY_NODE_DELETE,
    WAL_ENTRY_EDGE_CREATE, WAL_ENTRY_EDGE_DELETE,
};
use crate::concurrency::delta::{DeltaBuffer, PendingOperation};
use anyhow::{Result, anyhow, Context};

#[cfg(debug_assertions)]
use crate::concurrency::lock_ordering::{check_lock_order, release_lock, LockLevel};

/// Unique transaction identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TransactionId(pub u64);

/// Transaction-specific errors.
///
/// These errors represent different failure modes in the transaction lifecycle,
/// each requiring different recovery strategies.
#[derive(Debug, Clone)]
pub enum TransactionError {
    /// Fsync operation failed - transaction must be aborted.
    /// This indicates durability cannot be guaranteed.
    FsyncFailed(String),

    /// MVCC publish operation failed after commit was logged.
    /// Transaction is retryable on recovery as COMMIT_TX is in WAL.
    PublishFailed(String),

    /// WAL entry is corrupted and cannot be replayed.
    CorruptedWalEntry(String),

    /// Transaction validation failed (e.g., write-write conflict).
    /// Transaction cannot commit and should be aborted.
    ValidationFailed(String),

    /// Transaction is in an invalid state for the requested operation.
    InvalidState(String),
}

impl fmt::Display for TransactionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransactionError::FsyncFailed(msg) => {
                write!(f, "Fsync failed: {}", msg)
            }
            TransactionError::PublishFailed(msg) => {
                write!(f, "MVCC publish failed: {}", msg)
            }
            TransactionError::CorruptedWalEntry(msg) => {
                write!(f, "Corrupted WAL entry: {}", msg)
            }
            TransactionError::ValidationFailed(msg) => {
                write!(f, "Transaction validation failed: {}", msg)
            }
            TransactionError::InvalidState(msg) => {
                write!(f, "Invalid transaction state: {}", msg)
            }
        }
    }
}

impl std::error::Error for TransactionError {}

/// Write set tracking what entities a transaction has modified.
#[derive(Debug, Clone, Default)]
pub struct WriteSet {
    /// Node IDs that have been written to.
    nodes: HashSet<u64>,
    /// Edge pairs (src, dst) that have been written to.
    edges: HashSet<(u64, u64)>,
}

impl WriteSet {
    /// Create a new empty write set.
    pub fn new() -> Self {
        Self {
            nodes: HashSet::new(),
            edges: HashSet::new(),
        }
    }

    /// Record a node write.
    pub fn add_node(&mut self, node_id: u64) {
        self.nodes.insert(node_id);
    }

    /// Record an edge write.
    pub fn add_edge(&mut self, src_id: u64, dst_id: u64) {
        self.edges.insert((src_id, dst_id));
    }

    /// Check if this write set conflicts with another.
    ///
    /// Two write sets conflict if they modify any of the same entities.
    pub fn conflicts_with(&self, other: &WriteSet) -> bool {
        // Check for node conflicts
        for node_id in &self.nodes {
            if other.nodes.contains(node_id) {
                return true;
            }
        }

        // Check for edge conflicts
        for edge_pair in &self.edges {
            if other.edges.contains(edge_pair) {
                return true;
            }
        }

        false
    }

    /// Check if the write set is empty.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.edges.is_empty()
    }
}

/// Status of a transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionStatus {
    /// Transaction is active and can perform operations.
    Active,
    /// Transaction is being committed.
    Committing,
    /// Transaction has been successfully committed.
    Committed,
    /// Transaction has been aborted.
    Aborted,
}

/// Metadata for tracking an active transaction.
#[derive(Debug)]
struct TransactionMetadata {
    /// Unique transaction ID.
    id: TransactionId,
    /// Transaction start epoch.
    start_epoch: Epoch,
    /// Current status.
    status: TransactionStatus,
    /// Set of entities this transaction has written to.
    write_set: WriteSet,
}

/// Transaction manager that coordinates multiple concurrent transactions.
pub struct TransactionManager {
    /// Epoch manager for timestamp generation.
    epoch_manager: Arc<EpochManager>,

    /// Storage manager for persisting data (includes WAL).
    storage: Arc<StorageManager>,

    /// Counter for generating unique transaction IDs.
    next_tx_id: Mutex<u64>,

    /// Counter for Log Sequence Numbers.
    next_lsn: Mutex<u64>,

    /// Map of active transactions.
    active_transactions: RwLock<HashMap<TransactionId, Arc<RwLock<TransactionMetadata>>>>,
}

impl TransactionManager {
    /// Create a new transaction manager.
    pub fn new(epoch_manager: Arc<EpochManager>, storage: Arc<StorageManager>) -> Self {
        Self {
            epoch_manager,
            storage,
            next_tx_id: Mutex::new(1),
            next_lsn: Mutex::new(1),
            active_transactions: RwLock::new(HashMap::new()),
        }
    }

    /// Allocate a new Log Sequence Number.
    fn allocate_lsn(&self) -> u64 {
        let mut lsn_counter = self.next_lsn.lock();
        let lsn = *lsn_counter;
        *lsn_counter += 1;
        lsn
    }

    /// Begin a new transaction.
    pub fn begin_transaction(&self) -> Result<ManagedTransaction> {
        // Phase 1: TxManager locks - Allocate TX ID
        let tx_id = {
            #[cfg(debug_assertions)]
            check_lock_order(LockLevel::TxManager);

            let mut counter = self.next_tx_id.lock();
            let id = *counter;
            *counter += 1;
            drop(counter);  // Drop the specific lock, but stay at TxManager level

            TransactionId(id)
        };

        let start_epoch = self.epoch_manager.next_timestamp();

        // Phase 2: WAL locks - Write BEGIN_TX to WAL (still at TxManager level conceptually, but WAL is after it)
        {
            #[cfg(debug_assertions)]
            release_lock(LockLevel::TxManager);

            #[cfg(debug_assertions)]
            check_lock_order(LockLevel::Wal);

            let lsn = self.allocate_lsn();
            let begin_entry = WalEntry {
                timestamp: start_epoch.as_u64(),
                node_id: 0,
                edge_dst: 0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
                edge_w: 0.0,
                entry_type: WAL_ENTRY_BEGIN_TX,
                _padding: [0; 7],
                tx_id: tx_id.0,
                lsn,
            };
            self.storage.append_wal_entry(&begin_entry)?;
            // Flush to make it observable (via sync_all)
            self.storage.sync_all()?;

            #[cfg(debug_assertions)]
            release_lock(LockLevel::Wal);
        }

        let metadata = Arc::new(RwLock::new(TransactionMetadata {
            id: tx_id,
            start_epoch,
            status: TransactionStatus::Active,
            write_set: WriteSet::new(),
        }));

        // Register the transaction (back to TxManager level - but this is after WAL, so we can't go back!)
        // Solution: Don't track this as TxManager level since we already released it
        {
            let mut active = self.active_transactions.write();
            active.insert(tx_id, metadata.clone());
        }

        Ok(ManagedTransaction {
            manager: self,
            tx_id,
            metadata,
            delta_buffer: DeltaBuffer::new(),
            snapshot_epoch: start_epoch,
        })
    }

    /// Validate that a transaction can commit without conflicts.
    ///
    /// This checks for write-write conflicts with other transactions that are ALREADY committing.
    /// Conflicts with transactions that are still Active are allowed (first-come-first-served).
    fn validate_transaction(&self, tx_id: TransactionId, write_set: &WriteSet) -> Result<()> {
        // Check for write-write conflicts with other committing transactions
        let active = self.active_transactions.read();

        for (other_tx_id, other_metadata) in active.iter() {
            // Skip checking against ourselves
            if *other_tx_id == tx_id {
                continue;
            }

            let other_meta = other_metadata.read();

            // Check transactions that are COMMITTING or COMMITTED
            // Active transactions are allowed to proceed (first-come-first-served)
            match other_meta.status {
                TransactionStatus::Committing | TransactionStatus::Committed => {
                    // Another transaction is already committing or committed - check for conflicts
                    if write_set.conflicts_with(&other_meta.write_set) {
                        return Err(TransactionError::ValidationFailed(
                            format!(
                                "Transaction {:?} conflicts with transaction {:?} (status: {:?})",
                                tx_id,
                                other_tx_id,
                                other_meta.status
                            )
                        ).into());
                    }
                }
                TransactionStatus::Active => {
                    // Other transaction is still active - no conflict
                    // (we'll commit first, and they'll see us as Committing/Committed)
                }
                TransactionStatus::Aborted => {
                    // Aborted transactions don't cause conflicts
                }
            }
        }

        Ok(())
    }

    /// Convert a pending operation to a WAL entry.
    fn operation_to_wal_entry(&self, op: &PendingOperation, tx_id: u64, lsn: u64) -> Result<WalEntry> {
        let timestamp = self.epoch_manager.next_timestamp().as_u64();

        Ok(match op {
            PendingOperation::NodeCreate(node_op) => WalEntry {
                timestamp,
                node_id: node_op.node.id,
                edge_dst: 0,
                x: node_op.node.x,
                y: node_op.node.y,
                z: node_op.node.z,
                edge_w: 0.0,
                entry_type: WAL_ENTRY_NODE_CREATE,
                _padding: [0; 7],
                tx_id,
                lsn,
            },
            PendingOperation::NodeDelete(node_op) => WalEntry {
                timestamp,
                node_id: node_op.node_id,
                edge_dst: 0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
                edge_w: 0.0,
                entry_type: WAL_ENTRY_NODE_DELETE,
                _padding: [0; 7],
                tx_id,
                lsn,
            },
            PendingOperation::EdgeCreate(edge_op) => WalEntry {
                timestamp,
                node_id: edge_op.src_id,
                edge_dst: edge_op.dst_id,
                x: 0.0,
                y: 0.0,
                z: 0.0,
                edge_w: edge_op.weight,
                entry_type: WAL_ENTRY_EDGE_CREATE,
                _padding: [0; 7],
                tx_id,
                lsn,
            },
            PendingOperation::EdgeDelete(edge_op) => WalEntry {
                timestamp,
                node_id: edge_op.src_id,
                edge_dst: edge_op.dst_id,
                x: 0.0,
                y: 0.0,
                z: 0.0,
                edge_w: 0.0,
                entry_type: WAL_ENTRY_EDGE_DELETE,
                _padding: [0; 7],
                tx_id,
                lsn,
            },
        })
    }

    /// Commit a transaction (two-phase: validate then apply with WAL durability).
    fn commit_transaction(
        &self,
        tx_id: TransactionId,
        metadata: &Arc<RwLock<TransactionMetadata>>,
        operations: Vec<PendingOperation>,
    ) -> Result<()> {
        // Phase 1: Mark as Committing and Validate (TxManager lock for metadata)
        {
            #[cfg(debug_assertions)]
            check_lock_order(LockLevel::TxManager);

            let mut meta = metadata.write();

            // Check transaction is in correct state
            if meta.status != TransactionStatus::Active {
                #[cfg(debug_assertions)]
                release_lock(LockLevel::TxManager);

                return Err(TransactionError::InvalidState(
                    format!("Transaction {:?} is not active (status: {:?})", tx_id, meta.status)
                ).into());
            }

            // Mark as committing BEFORE validation
            // This prevents other transactions from committing with conflicting writes
            meta.status = TransactionStatus::Committing;

            // Validate no conflicts (now other transactions will see us as Committing)
            let validation_result = self.validate_transaction(tx_id, &meta.write_set);
            if let Err(e) = validation_result {
                // Validation failed - revert to Aborted
                meta.status = TransactionStatus::Aborted;
                #[cfg(debug_assertions)]
                release_lock(LockLevel::TxManager);
                return Err(e);
            }

            #[cfg(debug_assertions)]
            release_lock(LockLevel::TxManager);
        }

        // Phase 2: WAL - Write operations to WAL (no fsync yet)
        {
            #[cfg(debug_assertions)]
            check_lock_order(LockLevel::Wal);

            for op in &operations {
                let lsn = self.allocate_lsn();
                let entry = self.operation_to_wal_entry(op, tx_id.0, lsn)?;
                self.storage.append_wal_entry(&entry)?;
            }

            // Write COMMIT_TX and fsync (durability point)
            let commit_lsn = self.allocate_lsn();
            let commit_entry = WalEntry {
                timestamp: self.epoch_manager.next_timestamp().as_u64(),
                node_id: 0,
                edge_dst: 0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
                edge_w: 0.0,
                entry_type: WAL_ENTRY_COMMIT_TX,
                _padding: [0; 7],
                tx_id: tx_id.0,
                lsn: commit_lsn,
            };
            self.storage.append_wal_entry(&commit_entry)?;

            // CRITICAL: fsync before making changes visible
            // If this fails, abort the transaction immediately
            if let Err(e) = self.storage.sync_all() {
                #[cfg(debug_assertions)]
                release_lock(LockLevel::Wal);

                // Fsync failed - we cannot guarantee durability
                // Abort the transaction and clean up state
                // Note: Can't track TxManager level here as we've already passed WAL
                let mut meta = metadata.write();
                meta.status = TransactionStatus::Aborted;

                // Remove from active transactions
                {
                    let mut active = self.active_transactions.write();
                    active.remove(&tx_id);
                }

                return Err(TransactionError::FsyncFailed(
                    format!("Transaction {:?} aborted due to fsync failure: {}", tx_id, e)
                ).into());
            }

            #[cfg(debug_assertions)]
            release_lock(LockLevel::Wal);
        }

        // Phase 3: Apply operations to storage (Stores lock level)
        #[cfg(debug_assertions)]
        check_lock_order(LockLevel::Stores);

        let apply_result = self.apply_operations(&operations);

        #[cfg(debug_assertions)]
        release_lock(LockLevel::Stores);

        // Phase 4: Update transaction status
        // Note: We've already moved past WAL and Stores, so we can't track TxManager level anymore
        // (we'd be going backwards in the hierarchy which isn't allowed)
        {
            let mut meta = metadata.write();
            match apply_result {
                Ok(()) => {
                    meta.status = TransactionStatus::Committed;
                }
                Err(e) => {
                    // Apply failed AFTER COMMIT_TX was written and synced
                    // This is a publish failure - transaction is retryable on recovery
                    meta.status = TransactionStatus::Aborted;

                    // Remove from active transactions
                    {
                        let mut active = self.active_transactions.write();
                        active.remove(&tx_id);
                    }

                    return Err(TransactionError::PublishFailed(
                        format!("Transaction {:?} publish failed: {}", tx_id, e)
                    ).into());
                }
            }
        }

        // DON'T remove from active transactions immediately
        // Keep committed transactions around so concurrent transactions can detect conflicts
        // They'll be removed by garbage collection later
        // {
        //     let mut active = self.active_transactions.write();
        //     active.remove(&tx_id);
        // }

        Ok(())
    }

    /// Apply a list of operations to storage.
    fn apply_operations(&self, operations: &[PendingOperation]) -> Result<()> {
        // Apply each operation
        for op in operations {
            match op {
                PendingOperation::NodeCreate(node_op) => {
                    self.storage.write_node_at(&node_op.node)
                        .map_err(|e| anyhow!("Failed to create node: {}", e))?;
                }
                PendingOperation::NodeDelete(node_op) => {
                    self.storage.tombstone_node(node_op.node_id)
                        .map_err(|e| anyhow!("Failed to delete node: {}", e))?;
                }
                PendingOperation::EdgeCreate(edge_op) => {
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
                    let edge_index = self.storage.append_edge_record(&edge_rec)
                        .map_err(|e| anyhow!("Failed to append edge: {}", e))?;

                    self.storage.register_edge_for_node(edge_op.src_id, edge_index)
                        .map_err(|e| anyhow!("Failed to register edge: {}", e))?;
                }
                PendingOperation::EdgeDelete(edge_op) => {
                    self.storage.tombstone_edge(edge_op.src_id, edge_op.dst_id)
                        .map_err(|e| anyhow!("Failed to delete edge: {}", e))?;
                }
            }
        }

        Ok(())
    }

    /// Abort a transaction.
    fn abort_transaction(&self, tx_id: TransactionId, metadata: &Arc<RwLock<TransactionMetadata>>) -> Result<()> {
        // Phase 1: TxManager lock - Mark transaction as aborted
        {
            #[cfg(debug_assertions)]
            check_lock_order(LockLevel::TxManager);

            let mut meta = metadata.write();

            // Check transaction is in correct state
            if meta.status == TransactionStatus::Committed {
                #[cfg(debug_assertions)]
                release_lock(LockLevel::TxManager);

                return Err(TransactionError::InvalidState(
                    format!("Cannot abort committed transaction {:?}", tx_id)
                ).into());
            }

            // Mark as aborted
            meta.status = TransactionStatus::Aborted;

            #[cfg(debug_assertions)]
            release_lock(LockLevel::TxManager);
        }

        // Phase 2: WAL lock - Write ABORT_TX to WAL and fsync
        {
            #[cfg(debug_assertions)]
            check_lock_order(LockLevel::Wal);

            let abort_lsn = self.allocate_lsn();
            let abort_entry = WalEntry {
                timestamp: self.epoch_manager.next_timestamp().as_u64(),
                node_id: 0,
                edge_dst: 0,
                x: 0.0,
                y: 0.0,
                z: 0.0,
                edge_w: 0.0,
                entry_type: WAL_ENTRY_ABORT_TX,
                _padding: [0; 7],
                tx_id: tx_id.0,
                lsn: abort_lsn,
            };
            self.storage.append_wal_entry(&abort_entry)?;
            self.storage.sync_all()
                .context("Failed to fsync abort transaction")?;

            #[cfg(debug_assertions)]
            release_lock(LockLevel::Wal);
        }

        // Phase 3: Remove from active transactions
        // Note: Can't track TxManager level here as we've already passed WAL
        {
            let mut active = self.active_transactions.write();
            active.remove(&tx_id);
        }

        Ok(())
    }

    /// Get count of active transactions.
    pub fn active_transaction_count(&self) -> usize {
        self.active_transactions.read().len()
    }
}

/// A managed transaction with proper lifecycle tracking.
pub struct ManagedTransaction<'a> {
    /// Reference to the transaction manager.
    manager: &'a TransactionManager,

    /// Unique transaction ID.
    tx_id: TransactionId,

    /// Transaction metadata.
    metadata: Arc<RwLock<TransactionMetadata>>,

    /// Delta buffer for pending operations.
    delta_buffer: DeltaBuffer,

    /// Snapshot epoch for reads.
    snapshot_epoch: Epoch,
}

impl<'a> ManagedTransaction<'a> {
    /// Get the transaction ID.
    pub fn id(&self) -> TransactionId {
        self.tx_id
    }

    /// Get the transaction ID (alias for test compatibility).
    pub fn get_transaction_id(&self) -> TransactionId {
        self.tx_id
    }

    /// Get the snapshot epoch.
    pub fn snapshot_epoch(&self) -> Epoch {
        self.snapshot_epoch
    }

    /// Create a new node.
    pub fn create_node(&mut self, node: NodeRec) -> Result<()> {
        // Check transaction is still active
        {
            let meta = self.metadata.read();
            if meta.status != TransactionStatus::Active {
                return Err(TransactionError::InvalidState(
                    format!("Transaction {:?} is not active (status: {:?})", self.tx_id, meta.status)
                ).into());
            }
        }

        // Add to write set
        {
            let mut meta = self.metadata.write();
            meta.write_set.add_node(node.id);
        }

        // Buffer the operation
        self.delta_buffer.add_node_create(node, self.tx_id.0);
        Ok(())
    }

    /// Delete a node.
    pub fn delete_node(&mut self, node_id: u64) -> Result<()> {
        // Check transaction is still active
        {
            let meta = self.metadata.read();
            if meta.status != TransactionStatus::Active {
                return Err(TransactionError::InvalidState(
                    format!("Transaction {:?} is not active (status: {:?})", self.tx_id, meta.status)
                ).into());
            }
        }

        // Add to write set
        {
            let mut meta = self.metadata.write();
            meta.write_set.add_node(node_id);
        }

        // Buffer the operation
        self.delta_buffer.add_node_delete(node_id, self.tx_id.0);
        Ok(())
    }

    /// Create a new edge.
    pub fn create_edge(&mut self, src_id: u64, dst_id: u64, weight: f32) -> Result<()> {
        // Check transaction is still active
        {
            let meta = self.metadata.read();
            if meta.status != TransactionStatus::Active {
                return Err(TransactionError::InvalidState(
                    format!("Transaction {:?} is not active (status: {:?})", self.tx_id, meta.status)
                ).into());
            }
        }

        // Add to write set
        {
            let mut meta = self.metadata.write();
            meta.write_set.add_edge(src_id, dst_id);
        }

        // Buffer the operation
        self.delta_buffer.add_edge_create(src_id, dst_id, weight, self.tx_id.0);
        Ok(())
    }

    /// Delete an edge.
    pub fn delete_edge(&mut self, src_id: u64, dst_id: u64) -> Result<()> {
        // Check transaction is still active
        {
            let meta = self.metadata.read();
            if meta.status != TransactionStatus::Active {
                return Err(TransactionError::InvalidState(
                    format!("Transaction {:?} is not active (status: {:?})", self.tx_id, meta.status)
                ).into());
            }
        }

        // Add to write set
        {
            let mut meta = self.metadata.write();
            meta.write_set.add_edge(src_id, dst_id);
        }

        // Buffer the operation
        self.delta_buffer.add_edge_delete(src_id, dst_id, self.tx_id.0);
        Ok(())
    }

    /// Commit the transaction.
    pub fn commit(self) -> Result<()> {
        let operations = self.delta_buffer.drain();
        self.manager.commit_transaction(self.tx_id, &self.metadata, operations)
    }

    /// Abort the transaction.
    pub fn abort(self) -> Result<()> {
        self.delta_buffer.clear();
        self.manager.abort_transaction(self.tx_id, &self.metadata)
    }

    /// Get the current status.
    pub fn status(&self) -> TransactionStatus {
        self.metadata.read().status
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::concurrency::epoch::EpochManager;
    use std::path::PathBuf;

    #[test]
    fn test_transaction_manager_creation() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(StorageManager::open(
            &PathBuf::from("/tmp/test_tx_manager"),
            4096, 4096, 4096, 4096,
        ).unwrap());

        let manager = TransactionManager::new(epoch_manager, storage);
        assert_eq!(manager.active_transaction_count(), 0);
    }

    #[test]
    fn test_begin_transaction() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(StorageManager::open(
            &PathBuf::from("/tmp/test_begin_tx"),
            4096, 4096, 4096, 4096,
        ).unwrap());

        let manager = TransactionManager::new(epoch_manager, storage);
        let tx = manager.begin_transaction().unwrap();

        assert_eq!(tx.id(), TransactionId(1));
        assert_eq!(tx.status(), TransactionStatus::Active);
        assert_eq!(manager.active_transaction_count(), 1);
    }

    #[test]
    fn test_transaction_commit() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(StorageManager::open(
            &PathBuf::from("/tmp/test_tx_commit"),
            4096, 4096, 4096, 4096,
        ).unwrap());

        let manager = TransactionManager::new(epoch_manager, storage);
        let mut tx = manager.begin_transaction().unwrap();

        let node = NodeRec {
            id: 1,
            morton_code: 0,
            x: 1.0,
            y: 2.0,
            z: 3.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        };

        tx.create_node(node).unwrap();
        assert!(tx.commit().is_ok());
        // Note: Committed transactions are kept around for conflict detection
        // so active_transaction_count() includes committed transactions
        assert_eq!(manager.active_transaction_count(), 1);
    }

    #[test]
    fn test_transaction_abort() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(StorageManager::open(
            &PathBuf::from("/tmp/test_tx_abort"),
            4096, 4096, 4096, 4096,
        ).unwrap());

        let manager = TransactionManager::new(epoch_manager, storage);
        let mut tx = manager.begin_transaction().unwrap();

        tx.delete_node(42).unwrap();
        assert!(tx.abort().is_ok());
        assert_eq!(manager.active_transaction_count(), 0);
    }

    #[test]
    fn test_write_set_conflict_detection() {
        let mut ws1 = WriteSet::new();
        ws1.add_node(1);
        ws1.add_node(2);
        ws1.add_edge(1, 2);

        let mut ws2 = WriteSet::new();
        ws2.add_node(3);
        ws2.add_edge(3, 4);

        // No conflict: different entities
        assert!(!ws1.conflicts_with(&ws2));

        // Add conflict
        ws2.add_node(1);
        assert!(ws1.conflicts_with(&ws2));
    }

    #[test]
    fn test_concurrent_transactions_no_conflict() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(StorageManager::open(
            &PathBuf::from("/tmp/test_concurrent_no_conflict"),
            4096, 4096, 4096, 4096,
        ).unwrap());

        let manager = TransactionManager::new(epoch_manager, storage);

        let mut tx1 = manager.begin_transaction().unwrap();
        let mut tx2 = manager.begin_transaction().unwrap();

        // Different nodes - no conflict
        let node1 = NodeRec {
            id: 1,
            morton_code: 0,
            x: 1.0, y: 2.0, z: 3.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        };

        let node2 = NodeRec {
            id: 2,
            morton_code: 0,
            x: 4.0, y: 5.0, z: 6.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        };

        tx1.create_node(node1).unwrap();
        tx2.create_node(node2).unwrap();

        assert!(tx1.commit().is_ok());
        assert!(tx2.commit().is_ok());
    }

    #[test]
    fn test_concurrent_transactions_with_conflict() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(StorageManager::open(
            &PathBuf::from("/tmp/test_concurrent_conflict"),
            4096, 4096, 4096, 4096,
        ).unwrap());

        let manager = TransactionManager::new(epoch_manager, storage);

        let mut tx1 = manager.begin_transaction().unwrap();
        let mut tx2 = manager.begin_transaction().unwrap();

        // Same node - conflict!
        tx1.delete_node(1).unwrap();
        tx2.delete_node(1).unwrap();

        // First commit should succeed
        match tx1.commit() {
            Ok(_) => {}
            Err(e) => panic!("tx1.commit() failed with error: {:?}", e),
        }

        // Second commit should fail due to conflict
        assert!(tx2.commit().is_err());
    }
}
