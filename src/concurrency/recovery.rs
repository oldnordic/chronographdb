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

use std::collections::HashMap;
use std::sync::Arc;
use crate::storage::manager::StorageManager;
use crate::storage::data_structures::{
    WAL_ENTRY_BEGIN_TX, WAL_ENTRY_COMMIT_TX, WAL_ENTRY_ABORT_TX,
};
use crate::concurrency::transaction_manager::TransactionId;
use anyhow::{Result, Context};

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
        // Transaction table: tx_id → state
        let mut transaction_table: HashMap<TransactionId, TransactionState> = HashMap::new();

        // Read all WAL entries
        let entries = self.storage.read_wal_entries()
            .context("Failed to read WAL entries during recovery analysis")?;

        // Track last LSN (for now, using entry count as LSN proxy)
        let mut last_lsn = 0u64;

        // Scan WAL and build transaction table
        for (idx, entry) in entries.iter().enumerate() {
            last_lsn = idx as u64 + 1;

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
                    if !transaction_table.contains_key(&tx_id) {
                        // Orphan entry without BEGIN_TX - treat as Active (defensive)
                        transaction_table.insert(tx_id, TransactionState::Active);
                    }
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

    /// Analyze from a specific checkpoint LSN (future enhancement).
    ///
    /// Currently unused, but will be needed for checkpoint-based recovery.
    #[allow(dead_code)]
    pub fn analyze_from_checkpoint(&self, _checkpoint_lsn: u64) -> Result<AnalysisResult> {
        // TODO: Implement checkpoint-based analysis
        // For now, just delegate to full analysis
        self.analyze()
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
