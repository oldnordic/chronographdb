//! Concurrency primitives for GeoGraphDB.
//!
//! This module provides the foundation for concurrent access to the database,
//! including MVCC (Multi-Version Concurrency Control) support through epoch-based
//! snapshot isolation.

pub mod delta;
pub mod epoch;
pub mod garbage_collector;
pub mod lock_ordering;
pub mod recovery;
pub mod snapshot;
pub mod transaction_manager;

#[cfg(test)]
mod transaction_tests;

#[cfg(test)]
mod gc_integration_tests;

// Re-export the main types for convenience
pub use delta::{DeltaBuffer, PendingOperation};
pub use epoch::{Epoch, EpochManager, Snapshot};
pub use garbage_collector::{
    GarbageCollector, GcConfig, GcStatistics, VersionChainEntry, VersionChainManager,
};
pub use lock_ordering::{check_lock_order, release_lock, LockLevel};
pub use recovery::{
    AnalysisResult, RecoveryAnalyzer, RecoveryRedo, RecoveryUndo, RedoResult, TransactionState,
    UndoResult,
};
pub use snapshot::{ReadSnapshot, Transaction, TransactionBuilder};
pub use transaction_manager::{
    ManagedTransaction, TransactionId, TransactionManager, TransactionStatus, WriteSet,
};
