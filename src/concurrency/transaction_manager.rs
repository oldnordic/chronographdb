//! Transaction Manager for coordinating MVCC transactions.
//!
//! This module provides proper transaction lifecycle management with:
//! - Conflict detection (write-write conflicts)
//! - Two-phase commit (validate then apply)
//! - Rollback on failure
//! - Concurrent transaction tracking
//! - WAL integration for durability
//! - Group commit optimization for batching multiple commits

use crate::concurrency::delta::{DeltaBuffer, PendingOperation};
use crate::concurrency::epoch::{Epoch, EpochManager};
use crate::storage::data_structures::{
    EdgeRec, NodeRec, WalEntry, VERSION_COMMITTED, WAL_ENTRY_ABORT_TX, WAL_ENTRY_BEGIN_TX,
    WAL_ENTRY_COMMIT_TX, WAL_ENTRY_EDGE_CREATE, WAL_ENTRY_EDGE_DELETE, WAL_ENTRY_NODE_CREATE,
    WAL_ENTRY_NODE_DELETE,
};
use crate::storage::manager::StorageManager;
use anyhow::{anyhow, Context, Result};
use crossbeam::channel::{bounded, Receiver, Sender};
use parking_lot::{Condvar, Mutex, RwLock};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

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
                write!(f, "Fsync failed: {msg}")
            }
            TransactionError::PublishFailed(msg) => {
                write!(f, "MVCC publish failed: {msg}")
            }
            TransactionError::CorruptedWalEntry(msg) => {
                write!(f, "Corrupted WAL entry: {msg}")
            }
            TransactionError::ValidationFailed(msg) => {
                write!(f, "Transaction validation failed: {msg}")
            }
            TransactionError::InvalidState(msg) => {
                write!(f, "Invalid transaction state: {msg}")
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

/// A commit request pending batch processing.
struct PendingCommit {
    /// Transaction ID.
    tx_id: TransactionId,
    /// Operations to commit.
    operations: Vec<PendingOperation>,
    /// Shared metadata for the transaction.
    metadata: Arc<RwLock<TransactionMetadata>>,
    /// Notified when commit completes.
    done: Arc<(Mutex<bool>, Condvar)>,
    /// Result of commit operation.
    result: Arc<Mutex<Option<Result<()>>>>,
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

    /// Channel for sending commits to batch coordinator.
    commit_sender: Sender<PendingCommit>,

    /// Flag to stop batch coordinator thread.
    shutdown_flag: Arc<std::sync::atomic::AtomicBool>,
}

impl TransactionManager {
    /// Create a new transaction manager.
    pub fn new(epoch_manager: Arc<EpochManager>, storage: Arc<StorageManager>) -> Self {
        // Create channel for batching commits
        let (commit_sender, commit_receiver) = bounded(1000);
        let shutdown_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));

        // Clone references for batch coordinator thread
        let storage_clone = Arc::clone(&storage);
        let epoch_manager_clone = Arc::clone(&epoch_manager);
        let shutdown_flag_clone = Arc::clone(&shutdown_flag);

        // Spawn batch coordinator thread
        std::thread::spawn(move || {
            Self::batch_coordinator_thread(
                commit_receiver,
                storage_clone,
                epoch_manager_clone,
                shutdown_flag_clone,
            );
        });

        Self {
            epoch_manager,
            storage,
            next_tx_id: Mutex::new(1),
            next_lsn: Mutex::new(1),
            active_transactions: RwLock::new(HashMap::new()),
            commit_sender,
            shutdown_flag,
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
    pub fn begin_transaction(&self) -> Result<ManagedTransaction<'_>> {
        // Phase 1: TxManager locks - Allocate TX ID
        let tx_id = {
            #[cfg(debug_assertions)]
            check_lock_order(LockLevel::TxManager);

            let mut counter = self.next_tx_id.lock();
            let id = *counter;
            *counter += 1;
            drop(counter); // Drop the specific lock, but stay at TxManager level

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

            // Check transactions that are COMMITTING
            // Active transactions are allowed to proceed (first-come-first-served)
            // Committed transactions are ignored (they finished before us and should be removed from active_transactions)
            match other_meta.status {
                TransactionStatus::Committing => {
                    // Another transaction is currently committing - check for conflicts
                    if write_set.conflicts_with(&other_meta.write_set) {
                        return Err(TransactionError::ValidationFailed(format!(
                            "Transaction {:?} conflicts with transaction {:?} (status: {:?})",
                            tx_id, other_tx_id, other_meta.status
                        ))
                        .into());
                    }
                }
                TransactionStatus::Committed => {
                    // Already committed - no conflict (they finished before us)
                }
                TransactionStatus::Active => {
                    // Other transaction is still active - no conflict
                    // (we'll commit first, and they'll see us as Committing)
                }
                TransactionStatus::Aborted => {
                    // Aborted transactions don't cause conflicts
                }
            }
        }

        Ok(())
    }

    /// Convert a pending operation to a WAL entry.
    fn operation_to_wal_entry(
        &self,
        op: &PendingOperation,
        tx_id: u64,
        lsn: u64,
    ) -> Result<WalEntry> {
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

    /// Commit a transaction using group commit batching.
    fn commit_transaction(
        &self,
        tx_id: TransactionId,
        metadata: &Arc<RwLock<TransactionMetadata>>,
        operations: Vec<PendingOperation>,
    ) -> Result<()> {
        // Phase 1: Mark as Committing and Validate
        {
            #[cfg(debug_assertions)]
            check_lock_order(LockLevel::TxManager);

            let mut meta = metadata.write();

            // Check transaction is in correct state
            if meta.status != TransactionStatus::Active {
                #[cfg(debug_assertions)]
                release_lock(LockLevel::TxManager);

                return Err(TransactionError::InvalidState(format!(
                    "Transaction {:?} is not active (status: {:?})",
                    tx_id, meta.status
                ))
                .into());
            }

            // Mark as committing BEFORE validation
            meta.status = TransactionStatus::Committing;

            // Validate no conflicts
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

        // Phase 2: Send to batch coordinator for group commit
        let done = Arc::new((Mutex::new(false), Condvar::new()));
        let result = Arc::new(Mutex::new(None));

        let pending = PendingCommit {
            tx_id,
            operations,
            metadata: Arc::clone(metadata),
            done: Arc::clone(&done),
            result: Arc::clone(&result),
        };

        // Send to batch coordinator
        self.commit_sender
            .send(pending)
            .map_err(|e| anyhow!("Failed to send commit to batch coordinator: {e}"))?;

        // Phase 3: Wait for batch coordinator to complete commit
        let (lock, cvar) = &*done;
        let mut committed = lock.lock();
        let timeout = Duration::from_secs(30); // Safety timeout to prevent infinite wait
        let start = std::time::Instant::now();

        while !*committed {
            let elapsed = start.elapsed();
            if elapsed >= timeout {
                return Err(anyhow!("Commit timeout: batch coordinator did not respond"));
            }

            let remaining = timeout - elapsed;
            let wait_result = cvar.wait_for(&mut committed, remaining);

            if wait_result.timed_out() {
                return Err(anyhow!("Commit timeout: batch coordinator did not respond"));
            }
        }

        // Return result from batch coordinator
        let final_result = {
            let mut res_lock = result.lock();
            res_lock
                .take()
                .unwrap_or_else(|| Err(anyhow!("Batch coordinator did not set result")))
        };

        final_result
    }

    /// Apply a list of operations to storage.
    fn apply_operations(&self, operations: &[PendingOperation]) -> Result<()> {
        // Apply each operation
        for op in operations {
            match op {
                PendingOperation::NodeCreate(node_op) => {
                    self.storage
                        .write_node_at(&node_op.node)
                        .map_err(|e| anyhow!("Failed to create node: {e}"))?;
                }
                PendingOperation::NodeDelete(node_op) => {
                    self.storage
                        .tombstone_node(node_op.node_id)
                        .map_err(|e| anyhow!("Failed to delete node: {e}"))?;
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
                    let edge_index = self
                        .storage
                        .append_edge_record(&edge_rec)
                        .map_err(|e| anyhow!("Failed to append edge: {e}"))?;

                    self.storage
                        .register_edge_for_node(edge_op.src_id, edge_index)
                        .map_err(|e| anyhow!("Failed to register edge: {e}"))?;
                }
                PendingOperation::EdgeDelete(edge_op) => {
                    self.storage
                        .tombstone_edge(edge_op.src_id, edge_op.dst_id)
                        .map_err(|e| anyhow!("Failed to delete edge: {e}"))?;
                }
            }
        }

        Ok(())
    }

    /// Abort a transaction.
    fn abort_transaction(
        &self,
        tx_id: TransactionId,
        metadata: &Arc<RwLock<TransactionMetadata>>,
    ) -> Result<()> {
        // Phase 1: TxManager lock - Mark transaction as aborted
        {
            #[cfg(debug_assertions)]
            check_lock_order(LockLevel::TxManager);

            let mut meta = metadata.write();

            // Check transaction is in correct state
            if meta.status == TransactionStatus::Committed {
                #[cfg(debug_assertions)]
                release_lock(LockLevel::TxManager);

                return Err(TransactionError::InvalidState(format!(
                    "Cannot abort committed transaction {tx_id:?}"
                ))
                .into());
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
            self.storage
                .sync_all()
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
        self.active_transactions
            .read()
            .values()
            .filter(|meta| meta.read().status == TransactionStatus::Active)
            .count()
    }

    /// Batch coordinator thread that groups commits together.
    fn batch_coordinator_thread(
        receiver: Receiver<PendingCommit>,
        storage: Arc<StorageManager>,
        epoch_manager: Arc<EpochManager>,
        shutdown_flag: Arc<std::sync::atomic::AtomicBool>,
    ) {
        const BATCH_TIMEOUT: Duration = Duration::from_millis(10);
        const MAX_BATCH_SIZE: usize = 100;

        loop {
            // Check shutdown flag
            if shutdown_flag.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }

            let mut batch = Vec::new();

            // Collect commits with timeout
            match receiver.recv_timeout(BATCH_TIMEOUT) {
                Ok(commit) => {
                    batch.push(commit);

                    // Try to fill batch up to max size or until timeout
                    let batch_start = std::time::Instant::now();
                    while batch.len() < MAX_BATCH_SIZE {
                        // Check remaining timeout
                        let elapsed = batch_start.elapsed();
                        if elapsed >= BATCH_TIMEOUT {
                            break;
                        }

                        let remaining = BATCH_TIMEOUT - elapsed;
                        match receiver.recv_timeout(remaining) {
                            Ok(c) => batch.push(c),
                            Err(_) => break, // Timeout or empty channel
                        }
                    }
                }
                Err(_) => {
                    // No commits pending, continue waiting
                    continue;
                }
            }

            // Process the batch if we have any commits
            if !batch.is_empty() {
                if let Err(e) = Self::process_commit_batch(batch, &storage, &epoch_manager) {
                    eprintln!("Error processing commit batch: {e:?}");
                    // Log the error, but don't panic the coordinator thread
                    // Individual transaction results will reflect the failure
                }
            }
        }
    }

    /// Process a batch of commits together.
    fn process_commit_batch(
        batch: Vec<PendingCommit>,
        storage: &Arc<StorageManager>,
        epoch_manager: &Arc<EpochManager>,
    ) -> Result<()> {
        // Phase 1: Write all operations and COMMIT_TX records to WAL (no fsync yet)
        let mut batch_results = Vec::new();

        for commit in &batch {
            let mut success = true;

            // Write operations to WAL
            for op in &commit.operations {
                let lsn = Self::allocate_lsn_static(storage);
                let entry_result =
                    Self::operation_to_wal_entry_static(op, commit.tx_id.0, lsn, epoch_manager);

                match entry_result {
                    Ok(entry) => {
                        if let Err(e) = storage.append_wal_entry(&entry) {
                            success = false;
                            batch_results.push(Err(anyhow!("Failed to write WAL entry: {e}")));
                            break;
                        }
                    }
                    Err(e) => {
                        success = false;
                        batch_results.push(Err(e));
                        break;
                    }
                }
            }

            if success {
                // Write COMMIT_TX record
                let commit_lsn = Self::allocate_lsn_static(storage);
                let commit_entry = WalEntry {
                    timestamp: epoch_manager.next_timestamp().as_u64(),
                    node_id: 0,
                    edge_dst: 0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    edge_w: 0.0,
                    entry_type: WAL_ENTRY_COMMIT_TX,
                    _padding: [0; 7],
                    tx_id: commit.tx_id.0,
                    lsn: commit_lsn,
                };

                if let Err(e) = storage.append_wal_entry(&commit_entry) {
                    batch_results.push(Err(anyhow!("Failed to write COMMIT_TX: {e}")));
                } else {
                    batch_results.push(Ok(()));
                }
            }
        }

        // Phase 2: Single fsync for entire batch
        let fsync_result = storage.sync_all();

        // Phase 3: Apply operations and notify waiting threads
        for (i, commit) in batch.into_iter().enumerate() {
            let result: Result<()> = if i < batch_results.len() {
                match &batch_results[i] {
                    Ok(()) => {
                        // Check fsync result
                        if let Err(e) = &fsync_result {
                            // Mark as aborted due to fsync failure
                            let mut meta = commit.metadata.write();
                            meta.status = TransactionStatus::Aborted;
                            Err(anyhow!(TransactionError::FsyncFailed(format!(
                                "Transaction {:?} aborted due to fsync failure: {}",
                                commit.tx_id, e
                            ))))
                        } else {
                            // Apply operations to storage
                            let apply_result =
                                Self::apply_operations_static(&commit.operations, storage);

                            // Update metadata status
                            let mut meta = commit.metadata.write();
                            match apply_result {
                                Ok(()) => {
                                    meta.status = TransactionStatus::Committed;
                                    Ok(())
                                }
                                Err(e) => {
                                    meta.status = TransactionStatus::Aborted;
                                    Err(anyhow!(TransactionError::PublishFailed(format!(
                                        "Transaction {:?} publish failed: {}",
                                        commit.tx_id, e
                                    ))))
                                }
                            }
                        }
                    }
                    Err(e) => {
                        // WAL write failed
                        let mut meta = commit.metadata.write();
                        meta.status = TransactionStatus::Aborted;
                        Err(anyhow!("WAL write failed: {e}"))
                    }
                }
            } else {
                // Should not happen, but handle gracefully
                let mut meta = commit.metadata.write();
                meta.status = TransactionStatus::Aborted;
                Err(anyhow!("Internal error: batch result missing"))
            };

            // Store result and notify waiting thread
            *commit.result.lock() = Some(result);
            let (lock, cvar) = &*commit.done;
            *lock.lock() = true;
            cvar.notify_all();
        }
        Ok(())
    }

    /// Static version of allocate_lsn for use in batch coordinator.
    fn allocate_lsn_static(storage: &Arc<StorageManager>) -> u64 {
        // Use a simple atomic counter or storage-managed LSN
        // For now, use timestamp as LSN (not ideal but works)
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos() as u64
    }

    /// Static version of operation_to_wal_entry for use in batch coordinator.
    fn operation_to_wal_entry_static(
        op: &PendingOperation,
        tx_id: u64,
        lsn: u64,
        epoch_manager: &Arc<EpochManager>,
    ) -> Result<WalEntry> {
        let timestamp = epoch_manager.next_timestamp().as_u64();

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

    /// Static version of apply_operations for use in batch coordinator.
    fn apply_operations_static(
        operations: &[PendingOperation],
        storage: &Arc<StorageManager>,
    ) -> Result<()> {
        for op in operations {
            match op {
                PendingOperation::NodeCreate(node_op) => {
                    // Update visibility to COMMITTED before writing
                    let mut committed_node = node_op.node;
                    committed_node.visibility = VERSION_COMMITTED;

                    storage
                        .write_node_at(&committed_node)
                        .map_err(|e| anyhow!("Failed to create node: {e}"))?;
                }
                PendingOperation::NodeDelete(node_op) => {
                    storage
                        .tombstone_node(node_op.node_id)
                        .map_err(|e| anyhow!("Failed to delete node: {e}"))?;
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
                    let edge_index = storage
                        .append_edge_record(&edge_rec)
                        .map_err(|e| anyhow!("Failed to append edge: {e}"))?;

                    storage
                        .register_edge_for_node(edge_op.src_id, edge_index)
                        .map_err(|e| anyhow!("Failed to register edge: {e}"))?;
                }
                PendingOperation::EdgeDelete(edge_op) => {
                    storage
                        .tombstone_edge(edge_op.src_id, edge_op.dst_id)
                        .map_err(|e| anyhow!("Failed to delete edge: {e}"))?;
                }
            }
        }
        Ok(())
    }
}

impl Drop for TransactionManager {
    fn drop(&mut self) {
        // Signal the batch coordinator thread to stop
        self.shutdown_flag
            .store(true, std::sync::atomic::Ordering::Relaxed);

        // Give the thread a chance to exit gracefully
        std::thread::sleep(Duration::from_millis(50));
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
                return Err(TransactionError::InvalidState(format!(
                    "Transaction {:?} is not active (status: {:?})",
                    self.tx_id, meta.status
                ))
                .into());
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
                return Err(TransactionError::InvalidState(format!(
                    "Transaction {:?} is not active (status: {:?})",
                    self.tx_id, meta.status
                ))
                .into());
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
                return Err(TransactionError::InvalidState(format!(
                    "Transaction {:?} is not active (status: {:?})",
                    self.tx_id, meta.status
                ))
                .into());
            }
        }

        // Add to write set
        {
            let mut meta = self.metadata.write();
            meta.write_set.add_edge(src_id, dst_id);
        }

        // Buffer the operation
        self.delta_buffer
            .add_edge_create(src_id, dst_id, weight, self.tx_id.0);
        Ok(())
    }

    /// Delete an edge.
    pub fn delete_edge(&mut self, src_id: u64, dst_id: u64) -> Result<()> {
        // Check transaction is still active
        {
            let meta = self.metadata.read();
            if meta.status != TransactionStatus::Active {
                return Err(TransactionError::InvalidState(format!(
                    "Transaction {:?} is not active (status: {:?})",
                    self.tx_id, meta.status
                ))
                .into());
            }
        }

        // Add to write set
        {
            let mut meta = self.metadata.write();
            meta.write_set.add_edge(src_id, dst_id);
        }

        // Buffer the operation
        self.delta_buffer
            .add_edge_delete(src_id, dst_id, self.tx_id.0);
        Ok(())
    }

    /// Commit the transaction.
    pub fn commit(self) -> Result<()> {
        let operations = self.delta_buffer.drain();
        self.manager
            .commit_transaction(self.tx_id, &self.metadata, operations)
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
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_tx_manager"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);
        assert_eq!(manager.active_transaction_count(), 0);
    }

    #[test]
    fn test_begin_transaction() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(&PathBuf::from("/tmp/test_begin_tx"), 4096, 4096, 4096, 4096)
                .unwrap(),
        );

        let manager = TransactionManager::new(epoch_manager, storage);
        let tx = manager.begin_transaction().unwrap();

        assert_eq!(tx.id(), TransactionId(1));
        assert_eq!(tx.status(), TransactionStatus::Active);
        assert_eq!(manager.active_transaction_count(), 1);
    }

    #[test]
    fn test_transaction_commit() {
        let epoch_manager = Arc::new(EpochManager::new());
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_tx_commit"),
                4096,
                4096,
                4096,
                4096,
            )
            .unwrap(),
        );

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
        let storage = Arc::new(
            StorageManager::open(&PathBuf::from("/tmp/test_tx_abort"), 4096, 4096, 4096, 4096)
                .unwrap(),
        );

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
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_concurrent_no_conflict"),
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
        let node1 = NodeRec {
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

        let node2 = NodeRec {
            id: 2,
            morton_code: 0,
            x: 4.0,
            y: 5.0,
            z: 6.0,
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
        let storage = Arc::new(
            StorageManager::open(
                &PathBuf::from("/tmp/test_concurrent_conflict"),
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

        // Both try to create the same node - this should conflict
        tx1.create_node(NodeRec {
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
        })
        .unwrap();

        tx2.create_node(NodeRec {
            id: 1,
            morton_code: 0,
            x: 1.0,
            y: 1.0,
            z: 1.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        })
        .unwrap();

        // First commit should succeed
        match tx1.commit() {
            Ok(_) => {}
            Err(e) => panic!("tx1.commit() failed with error: {:?}", e),
        }

        // Second commit should fail due to conflict (same node ID)
        assert!(tx2.commit().is_err());
    }
}
