//! Concurrency primitives for GeoGraphDB.
//!
//! This module provides the foundation for concurrent access to the database,
//! including MVCC (Multi-Version Concurrency Control) support through epoch-based
//! snapshot isolation.

pub mod epoch;
pub mod delta;
pub mod snapshot;
pub mod transaction_manager;
pub mod garbage_collector;
pub mod lock_ordering;
pub mod recovery;

#[cfg(test)]
mod transaction_tests;

#[cfg(test)]
mod gc_integration_tests;

// Re-export the main types for convenience
pub use epoch::{Epoch, EpochManager, Snapshot};
pub use delta::{DeltaBuffer, PendingOperation};
pub use snapshot::{ReadSnapshot, TransactionBuilder, Transaction};
pub use transaction_manager::{TransactionManager, TransactionId, TransactionStatus, ManagedTransaction, WriteSet};
pub use garbage_collector::{GarbageCollector, GcConfig, GcStatistics, VersionChainEntry, VersionChainManager};
pub use lock_ordering::{LockLevel, check_lock_order, release_lock};
pub use recovery::{RecoveryAnalyzer, TransactionState, AnalysisResult, RecoveryRedo, RedoResult, RecoveryUndo, UndoResult};