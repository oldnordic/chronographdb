pub mod data_structures;
pub mod edge_store;
pub mod manager;
pub mod node_store;
pub mod wal;  // Write-Ahead Log for crash recovery

#[cfg(test)]
mod crash_recovery_tests;  // Comprehensive crash recovery tests
