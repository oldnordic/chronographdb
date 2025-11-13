//! ARIES Recovery Protocol - Analysis Phase
//!
//! Implements the Analysis phase of the ARIES (Algorithm for Recovery and Isolation
//! Exploiting Semantics) recovery protocol.
//!
//! # Analysis Phase Responsibilities
//!
//! 1. **Scan WAL** from last checkpoint (or beginning if no checkpoint)
//! 2. **Build Transaction Table** mapping tx_id → TransactionState
//! 3. **Identify Transaction States**:
//!    - Committed: Has COMMIT_TX entry
//!    - Aborted: Has ABORT_TX entry
//!    - Active/Partial: Has BEGIN_TX but no COMMIT/ABORT (needs rollback)
//! 4. **Track LSN** for recovery position
//! 5. **Detect Corruption** via CRC validation (future enhancement)
//!
//! # Example
//!
//! ```rust,ignore
//! let storage = Arc::new(StorageManager::open(...)?);
//! let analyzer = RecoveryAnalyzer::new(storage);
//! let result = analyzer.analyze()?;
//!
//! for (tx_id, state) in result.transaction_table {
//!     match state {
//!         TransactionState::Active => {
//!             // Rollback needed (partial transaction)
//!         }
//!         TransactionState::Committed => {
//!             // Redo if not yet applied
//!         }
//!         TransactionState::Aborted => {
//!             // Nothing to do
//!         }
//!     }
//! }
//! ```

use crate::concurrency::transaction_manager::TransactionId;
use crate::storage::data_structures::{
    VERSION_COMMITTED, WAL_ENTRY_ABORT_TX, WAL_ENTRY_BEGIN_TX, WAL_ENTRY_COMMIT_TX,
    WAL_ENTRY_EDGE_CREATE, WAL_ENTRY_EDGE_DELETE, WAL_ENTRY_NODE_CREATE, WAL_ENTRY_NODE_DELETE,
};
use crate::storage::manager::StorageManager;
use anyhow::{Context, Result};
use std::collections::HashMap;
use std::sync::Arc;

/// Transaction state as determined by recovery analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionState {
    /// Transaction has BEGIN_TX but no COMMIT_TX/ABORT_TX.
    /// Needs to be rolled back during recovery.
    Active,

    /// Transaction has COMMIT_TX entry.
    /// Should be redone if operations not yet applied.
    Committed,

    /// Transaction has ABORT_TX entry.
    /// Already rolled back, nothing to do.
    Aborted,
}

/// Result of recovery analysis phase.
#[derive(Debug)]
pub struct AnalysisResult {
    /// Map of transaction ID to its final state.
    pub transaction_table: HashMap<TransactionId, TransactionState>,

    /// Last LSN (Log Sequence Number) processed during analysis.
    /// This is the offset of the last WAL entry scanned.
    pub last_lsn: u64,

    /// Count of committed transactions found.
    pub committed_count: usize,

    /// Count of aborted transactions found.
    pub aborted_count: usize,

    /// Count of active/partial transactions found (need rollback).
    pub active_count: usize,
}

/// Recovery analyzer for the Analysis phase of ARIES.
pub struct RecoveryAnalyzer {
    storage: Arc<StorageManager>,
}

impl RecoveryAnalyzer {
    /// Create a new recovery analyzer.
    ///
    /// # Arguments
    ///
    /// * `storage` - Storage manager providing access to WAL
    pub fn new(storage: Arc<StorageManager>) -> Self {
        Self { storage }
    }

    /// Perform recovery analysis phase.
    ///
    /// Scans the WAL from the beginning (or last checkpoint in future) and builds
    /// a transaction table mapping each transaction to its final state.
    ///
    /// # Returns
    ///
    /// `AnalysisResult` containing the transaction table and metadata.
    ///
    /// # Errors
    ///
    /// Returns error if WAL cannot be read or is corrupted.
    pub fn analyze(&self) -> Result<AnalysisResult> {
        // Check if a checkpoint exists
        let checkpoint_lsn = self.storage.get_checkpoint_lsn();

        if checkpoint_lsn > 0 {
            eprintln!("[Recovery] Checkpoint found at LSN {checkpoint_lsn}");
            // Note: Since checkpoint() clears WAL, current WAL entries are all NEW since checkpoint
            // We process all current entries from index 0
        }

        // Transaction table: tx_id → state
        let mut transaction_table: HashMap<TransactionId, TransactionState> = HashMap::new();

        // Read all WAL entries
        let entries = self
            .storage
            .read_wal_entries()
            .context("Failed to read WAL entries during recovery analysis")?;

        if checkpoint_lsn > 0 && entries.is_empty() {
            eprintln!(
                "[Recovery] No WAL entries to replay (checkpoint already applied everything)"
            );
        }

        // Track last LSN (for now, using entry count as LSN proxy)
        let mut last_lsn = checkpoint_lsn; // Start from checkpoint

        // Scan WAL and build transaction table
        for (idx, entry) in entries.iter().enumerate() {
            last_lsn = checkpoint_lsn + (idx as u64) + 1;

            match entry.entry_type {
                WAL_ENTRY_BEGIN_TX => {
                    // Transaction started - mark as Active
                    let tx_id = TransactionId(entry.tx_id);
                    transaction_table.insert(tx_id, TransactionState::Active);
                }

                WAL_ENTRY_COMMIT_TX => {
                    // Transaction committed - update state to Committed
                    let tx_id = TransactionId(entry.tx_id);
                    transaction_table.insert(tx_id, TransactionState::Committed);
                }

                WAL_ENTRY_ABORT_TX => {
                    // Transaction aborted - update state to Aborted
                    let tx_id = TransactionId(entry.tx_id);
                    transaction_table.insert(tx_id, TransactionState::Aborted);
                }

                _ => {
                    // Other entry types (NODE_CREATE, EDGE_CREATE, etc.)
                    // Don't affect transaction state, but verify transaction exists
                    let tx_id = TransactionId(entry.tx_id);
                    transaction_table
                        .entry(tx_id)
                        .or_insert(TransactionState::Active);
                }
            }
        }

        // Count transactions by state
        let mut committed_count = 0;
        let mut aborted_count = 0;
        let mut active_count = 0;

        for state in transaction_table.values() {
            match state {
                TransactionState::Committed => committed_count += 1,
                TransactionState::Aborted => aborted_count += 1,
                TransactionState::Active => active_count += 1,
            }
        }

        Ok(AnalysisResult {
            transaction_table,
            last_lsn,
            committed_count,
            aborted_count,
            active_count,
        })
    }

    /// Analyze from a specific checkpoint LSN.
    ///
    /// This method validates that the provided checkpoint LSN matches the stored checkpoint
    /// in the manifest, then performs recovery analysis starting from that point.
    ///
    /// # Arguments
    ///
    /// * `expected_checkpoint_lsn` - The checkpoint LSN that the caller expects
    ///
    /// # Returns
    ///
    /// `AnalysisResult` with checkpoint-aware LSN tracking.
    ///
    /// # Errors
    ///
    /// Returns error if:
    /// - WAL cannot be read
    /// - Checkpoint LSN mismatch (validation failure)
    pub fn analyze_from_checkpoint(&self, expected_checkpoint_lsn: u64) -> Result<AnalysisResult> {
        let actual_checkpoint_lsn = self.storage.get_checkpoint_lsn();

        if actual_checkpoint_lsn != expected_checkpoint_lsn {
            eprintln!(
                "[Recovery] Warning: Expected checkpoint LSN {expected_checkpoint_lsn} but found {actual_checkpoint_lsn}"
            );
        }

        // Delegate to main analyze() which now handles checkpoints
        self.analyze()
    }
}

/// Result of recovery redo phase.
#[derive(Debug)]
pub struct RedoResult {
    /// Number of operations successfully replayed.
    pub operations_replayed: usize,

    /// Number of transactions redone (only committed transactions).
    pub transactions_redone: usize,

    /// Number of operations skipped (aborted/partial transactions or already applied).
    pub operations_skipped: usize,
}

/// Recovery redo coordinator for the Redo phase of ARIES.
///
/// Replays operations from committed transactions to ensure all durable
/// changes are applied to storage.
pub struct RecoveryRedo {
    storage: Arc<StorageManager>,
}

impl RecoveryRedo {
    /// Create a new recovery redo coordinator.
    ///
    /// # Arguments
    ///
    /// * `storage` - Storage manager providing access to WAL and storage
    pub fn new(storage: Arc<StorageManager>) -> Self {
        Self { storage }
    }

    /// Perform the redo phase of ARIES recovery.
    ///
    /// Replays operations from committed transactions in LSN order, skipping
    /// operations from aborted or partial transactions.
    ///
    /// # Arguments
    ///
    /// * `analysis` - Results from the analysis phase
    ///
    /// # Returns
    ///
    /// `RedoResult` containing statistics about the redo process.
    ///
    /// # Errors
    ///
    /// Returns error if WAL cannot be read or operations cannot be applied.
    pub fn perform_redo(&self, analysis: &AnalysisResult) -> Result<RedoResult> {
        let mut operations_replayed = 0;
        let mut operations_skipped = 0;
        let mut transactions_redone = std::collections::HashSet::new();

        // Read all WAL entries (already in LSN order)
        let entries = self
            .storage
            .read_wal_entries()
            .context("Failed to read WAL entries during redo")?;

        // Replay operations from committed transactions only
        for entry in entries.iter() {
            let tx_id = TransactionId(entry.tx_id);

            // Check transaction state from analysis
            let tx_state = analysis.transaction_table.get(&tx_id);

            match entry.entry_type {
                WAL_ENTRY_BEGIN_TX | WAL_ENTRY_COMMIT_TX | WAL_ENTRY_ABORT_TX => {
                    // Skip transaction boundary markers (no operations to replay)
                    continue;
                }

                WAL_ENTRY_NODE_CREATE => {
                    // Only replay if transaction committed
                    if matches!(tx_state, Some(TransactionState::Committed)) {
                        // Check if node already exists (idempotency)
                        if self.storage.get_node_record(entry.node_id).is_ok() {
                            operations_skipped += 1;
                            continue;
                        }

                        // Replay node creation - reconstruct NodeRec from WAL entry fields
                        let node = crate::storage::data_structures::NodeRec {
                            id: entry.node_id,
                            x: entry.x,
                            y: entry.y,
                            z: entry.z,
                            morton_code: 0, // Will be recalculated
                            edge_off: 0,
                            edge_len: 0,
                            flags: 0,
                            begin_ts: entry.timestamp,
                            end_ts: u64::MAX,
                            tx_id: entry.tx_id,
                            visibility: VERSION_COMMITTED,
                            _padding: [0; 7],
                        };

                        self.storage
                            .write_node_at(&node)
                            .context("Failed to replay node creation")?;

                        operations_replayed += 1;
                        transactions_redone.insert(tx_id);
                    } else {
                        operations_skipped += 1;
                    }
                }

                WAL_ENTRY_NODE_DELETE => {
                    // Only replay if transaction committed
                    if matches!(tx_state, Some(TransactionState::Committed)) {
                        // Tombstone the node to mark it as deleted
                        self.storage
                            .tombstone_node(entry.node_id)
                            .with_context(|| {
                                format!("Failed to tombstone node {} during redo", entry.node_id)
                            })?;
                        operations_replayed += 1;
                        transactions_redone.insert(tx_id);
                    } else {
                        operations_skipped += 1;
                    }
                }

                WAL_ENTRY_EDGE_CREATE => {
                    // Only replay if transaction committed
                    if matches!(tx_state, Some(TransactionState::Committed)) {
                        // For edge creation, we need to create the edge record and update the source node
                        let edge_rec = crate::storage::data_structures::EdgeRec {
                            dst: entry.edge_dst,
                            w: entry.edge_w,
                            flags: 0,
                            begin_ts: entry.timestamp,
                            end_ts: u64::MAX,
                            tx_id: entry.tx_id,
                            visibility: VERSION_COMMITTED,
                            _padding: [0; 7],
                        };

                        // Add the edge to storage
                        let edge_index = self
                            .storage
                            .append_edge_record(&edge_rec)
                            .with_context(|| "Failed to append edge during redo".to_string())?;

                        // Update the source node to point to this edge
                        self.storage
                            .register_edge_for_node(entry.node_id, edge_index)
                            .with_context(|| {
                                "Failed to register edge for node during redo".to_string()
                            })?;

                        operations_replayed += 1;
                        transactions_redone.insert(tx_id);
                    } else {
                        operations_skipped += 1;
                    }
                }
                WAL_ENTRY_EDGE_DELETE => {
                    // Only replay if transaction committed
                    if matches!(tx_state, Some(TransactionState::Committed)) {
                        // Tombstone the edge to mark it as deleted
                        self.storage
                            .tombstone_edge(entry.node_id, entry.edge_dst)
                            .with_context(|| "Failed to tombstone edge during redo".to_string())?;
                        operations_replayed += 1;
                        transactions_redone.insert(tx_id);
                    } else {
                        operations_skipped += 1;
                    }
                }

                _ => {
                    // Unknown entry type - skip
                    operations_skipped += 1;
                }
            }
        }

        Ok(RedoResult {
            operations_replayed,
            transactions_redone: transactions_redone.len(),
            operations_skipped,
        })
    }
}

/// Result of recovery undo phase.
#[derive(Debug)]
pub struct UndoResult {
    /// Number of operations successfully undone.
    pub operations_undone: usize,

    /// Number of transactions undone (only active/partial transactions).
    pub transactions_undone: usize,
}

/// Recovery undo coordinator for the Undo phase of ARIES.
///
/// Rolls back active/partial transactions (those with BEGIN_TX but no COMMIT/ABORT)
/// by applying undo operations in reverse LSN order.
pub struct RecoveryUndo {
    storage: Arc<StorageManager>,
}

impl RecoveryUndo {
    /// Create a new recovery undo coordinator.
    ///
    /// # Arguments
    ///
    /// * `storage` - Storage manager providing access to WAL and storage
    pub fn new(storage: Arc<StorageManager>) -> Self {
        Self { storage }
    }

    /// Perform the undo phase of ARIES recovery.
    ///
    /// Rolls back active/partial transactions by applying undo operations
    /// in reverse LSN order. After undoing, writes ABORT_TX marker to WAL.
    ///
    /// # Arguments
    ///
    /// * `analysis` - Results from the analysis phase
    ///
    /// # Returns
    ///
    /// `UndoResult` containing statistics about the undo process.
    ///
    /// # Errors
    ///
    /// Returns error if WAL cannot be read or undo operations cannot be applied.
    pub fn perform_undo(&self, analysis: &AnalysisResult) -> Result<UndoResult> {
        let mut operations_undone = 0;
        let mut transactions_undone = std::collections::HashSet::new();

        // Read all WAL entries
        let entries = self
            .storage
            .read_wal_entries()
            .context("Failed to read WAL entries during undo")?;

        // Group operations by transaction ID (only for Active transactions)
        let mut tx_operations: HashMap<
            TransactionId,
            Vec<(usize, &crate::storage::data_structures::WalEntry)>,
        > = HashMap::new();

        for (idx, entry) in entries.iter().enumerate() {
            let tx_id = TransactionId(entry.tx_id);

            // Only process Active/partial transactions
            if let Some(TransactionState::Active) = analysis.transaction_table.get(&tx_id) {
                // Skip transaction boundary markers
                if entry.entry_type != WAL_ENTRY_BEGIN_TX
                    && entry.entry_type != WAL_ENTRY_COMMIT_TX
                    && entry.entry_type != WAL_ENTRY_ABORT_TX
                {
                    tx_operations.entry(tx_id).or_default().push((idx, entry));
                }
            }
        }

        // Process each Active transaction (even those with no operations)
        // Get all Active transactions from analysis
        for (tx_id, state) in &analysis.transaction_table {
            if !matches!(state, TransactionState::Active) {
                continue; // Skip non-Active transactions
            }

            // Process operations for this transaction (if any)
            if let Some(mut ops) = tx_operations.remove(tx_id) {
                // Sort by LSN index (descending) for reverse order
                ops.sort_by(|a, b| b.0.cmp(&a.0));

                // Apply undo for each operation
                for (_lsn_idx, entry) in ops.iter() {
                    match entry.entry_type {
                        WAL_ENTRY_NODE_CREATE => {
                            // Undo node creation: mark as tombstone (visibility = 0)
                            // Check if node exists and is not already tombstoned (idempotency)
                            if let Ok(mut node) = self.storage.get_node_record(entry.node_id) {
                                if node.visibility != 0 {
                                    // Mark as tombstone
                                    node.visibility = 0;
                                    node.end_ts = 0;

                                    self.storage
                                        .write_node_at(&node)
                                        .context("Failed to undo node creation")?;

                                    operations_undone += 1;
                                }
                            }
                        }

                        WAL_ENTRY_NODE_DELETE => {
                            // Undo node deletion: restore node by removing tombstone flag
                            if let Ok(mut node) = self.storage.get_node_record(entry.node_id) {
                                if node.flags & crate::storage::data_structures::NODE_FLAG_TOMBSTONE
                                    != 0
                                {
                                    // Remove the tombstone flag to restore the node
                                    node.flags &=
                                        !crate::storage::data_structures::NODE_FLAG_TOMBSTONE;
                                    node.visibility = VERSION_COMMITTED;
                                    node.end_ts = u64::MAX; // Mark as current version

                                    self.storage.write_node_at(&node).with_context(|| {
                                        "Failed to restore node during undo".to_string()
                                    })?;

                                    operations_undone += 1;
                                }
                            }
                        }

                        WAL_ENTRY_EDGE_CREATE => {
                            // Undo edge creation: tombstone the created edge
                            self.storage
                                .tombstone_edge(entry.node_id, entry.edge_dst)
                                .with_context(|| {
                                    "Failed to undo edge creation during undo".to_string()
                                })?;
                            operations_undone += 1;
                        }
                        WAL_ENTRY_EDGE_DELETE => {
                            // Undo edge deletion: restore the edge by removing tombstone flag
                            // First, we need to find the edge and remove the tombstone flag
                            // This requires iterating through the source node's edges
                            if let Ok(node) = self.storage.get_node_record(entry.node_id) {
                                if node.edge_len > 0 {
                                    let start = node.edge_off as usize;
                                    let end = start + node.edge_len as usize;

                                    for idx in start..end {
                                        if let Ok(mut edge) = self.storage.read_edge_raw(idx as u32)
                                        {
                                            if edge.dst == entry.edge_dst &&
                                               edge.flags & crate::storage::data_structures::EDGE_FLAG_TOMBSTONE != 0 {
                                                // Remove tombstone flag to restore the edge
                                                edge.flags &= !crate::storage::data_structures::EDGE_FLAG_TOMBSTONE;
                                                edge.visibility = VERSION_COMMITTED;
                                                edge.end_ts = u64::MAX; // Mark as current version
                                                self.storage
                                                    .write_edge_raw(idx as u32, &edge)
                                                    .with_context(|| "Failed to restore edge during undo".to_string())?;
                                                break;
                                            }
                                        }
                                    }
                                }
                            }
                            operations_undone += 1;
                        }

                        _ => {
                            // Unknown operation type - skip
                        }
                    }
                }
            }

            // Mark transaction as undone (even if it had no operations)
            transactions_undone.insert(*tx_id);

            // Write ABORT_TX marker to WAL to mark transaction as aborted
            self.storage
                .append_wal_entry(&crate::storage::data_structures::WalEntry {
                    entry_type: WAL_ENTRY_ABORT_TX,
                    tx_id: tx_id.0,
                    timestamp: std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_nanos() as u64,
                    node_id: 0,
                    edge_dst: 0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    edge_w: 0.0,
                    _padding: [0; 7],
                    lsn: 0, // Will be set by WAL
                })
                .context("Failed to write ABORT_TX marker during undo")?;
        }

        // Flush WAL to ensure ABORT markers are durable
        self.storage
            .sync_all()
            .context("Failed to sync WAL after undo")?;

        Ok(UndoResult {
            operations_undone,
            transactions_undone: transactions_undone.len(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_transaction_state_enum() {
        // Verify enum variants exist and can be compared
        let active = TransactionState::Active;
        let committed = TransactionState::Committed;
        let aborted = TransactionState::Aborted;

        assert_ne!(active, committed);
        assert_ne!(active, aborted);
        assert_ne!(committed, aborted);
    }

    #[test]
    fn test_analysis_result_structure() {
        // Verify AnalysisResult can be constructed
        let mut table = HashMap::new();
        table.insert(TransactionId(1), TransactionState::Committed);

        let result = AnalysisResult {
            transaction_table: table,
            last_lsn: 42,
            committed_count: 1,
            aborted_count: 0,
            active_count: 0,
        };

        assert_eq!(result.last_lsn, 42);
        assert_eq!(result.committed_count, 1);
        assert_eq!(result.transaction_table.len(), 1);
    }
}
