//! Deterministic crash point injection for recovery testing
//!
//! Provides controlled fault injection at specific points in the transaction
//! lifecycle to test recovery behavior under various crash scenarios.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

/// Deterministic crash points in transaction lifecycle
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrashPoint {
    /// After WAL entry appended to buffer, before fsync
    AfterAppend,

    /// Before COMMIT_TX fsync
    BeforeCommitFsync,

    /// After COMMIT_TX fsync completes, before MVCC publish
    AfterCommitFsyncBeforePublish,

    /// During checkpoint (mid-checkpoint)
    MidCheckpoint,

    /// After checkpoint starts, before completion
    AfterCheckpointStart,

    /// Before manifest update
    BeforeManifestUpdate,
}

/// WAL corruption modes for testing recovery error handling
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WalCorruption {
    /// Truncate WAL tail (simulate partial write)
    TailTruncation { bytes_to_remove: usize },

    /// Flip CRC checksum (simulate corruption)
    CrcFlip { entry_index: usize },

    /// Zero out entry (simulate disk corruption)
    ZeroEntry { entry_index: usize },

    /// Partial entry write
    PartialEntry {
        entry_index: usize,
        bytes_written: usize,
    },
}

/// Fault injector for deterministic crash testing
#[derive(Clone)]
pub struct FaultInjector {
    /// Crash point to trigger
    crash_point: Arc<AtomicUsize>,

    /// Whether crash is enabled
    crash_enabled: Arc<AtomicBool>,

    /// Operation counter for determining when to crash
    operation_count: Arc<AtomicUsize>,

    /// Crash after N operations (0 = disabled)
    crash_after_operations: Arc<AtomicUsize>,
}

impl FaultInjector {
    /// Create a new fault injector
    pub fn new() -> Self {
        Self {
            crash_point: Arc::new(AtomicUsize::new(CrashPoint::AfterAppend as usize)),
            crash_enabled: Arc::new(AtomicBool::new(false)),
            operation_count: Arc::new(AtomicUsize::new(0)),
            crash_after_operations: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Enable crash at specific point
    pub fn enable_crash_at(&self, point: CrashPoint) {
        self.crash_point.store(point as usize, Ordering::SeqCst);
        self.crash_enabled.store(true, Ordering::SeqCst);
    }

    /// Enable crash after N operations
    pub fn enable_crash_after_ops(&self, n: usize) {
        self.crash_after_operations.store(n, Ordering::SeqCst);
        self.crash_enabled.store(true, Ordering::SeqCst);
    }

    /// Disable crash injection
    pub fn disable_crash(&self) {
        self.crash_enabled.store(false, Ordering::SeqCst);
        self.operation_count.store(0, Ordering::SeqCst);
    }

    /// Check if should crash at given point
    pub fn should_crash_at(&self, point: CrashPoint) -> bool {
        if !self.crash_enabled.load(Ordering::SeqCst) {
            return false;
        }

        let current_point = self.crash_point.load(Ordering::SeqCst);
        if current_point == point as usize {
            return true;
        }

        false
    }

    /// Increment operation counter and check if should crash
    pub fn check_operation_crash(&self) -> bool {
        if !self.crash_enabled.load(Ordering::SeqCst) {
            return false;
        }

        let crash_after = self.crash_after_operations.load(Ordering::SeqCst);
        if crash_after == 0 {
            return false;
        }

        let count = self.operation_count.fetch_add(1, Ordering::SeqCst) + 1;
        count >= crash_after
    }

    /// Reset operation counter
    pub fn reset_counter(&self) {
        self.operation_count.store(0, Ordering::SeqCst);
    }

    /// Apply WAL corruption for testing
    pub fn apply_wal_corruption(
        wal_path: &std::path::Path,
        corruption: WalCorruption,
    ) -> std::io::Result<()> {
        use std::fs::OpenOptions;
        use std::io::{Read, Seek, SeekFrom, Write};

        match corruption {
            WalCorruption::TailTruncation { bytes_to_remove } => {
                let file = OpenOptions::new().write(true).open(wal_path)?;
                let len = file.metadata()?.len();
                if len > bytes_to_remove as u64 {
                    file.set_len(len - bytes_to_remove as u64)?;
                }
            }

            WalCorruption::CrcFlip { entry_index } => {
                // Read WAL, flip CRC of specific entry, write back
                let mut file = OpenOptions::new().read(true).write(true).open(wal_path)?;
                let mut data = Vec::new();
                file.read_to_end(&mut data)?;

                // Simple CRC flip: just flip a byte in the entry
                // (Real implementation would locate exact CRC field)
                let entry_size = 64; // WalEntry size
                let offset = 64 + (entry_index * entry_size); // Skip header

                if offset < data.len() {
                    data[offset] ^= 0xFF; // Flip byte
                    file.seek(SeekFrom::Start(0))?;
                    file.write_all(&data)?;
                }
            }

            WalCorruption::ZeroEntry { entry_index } => {
                let mut file = OpenOptions::new().read(true).write(true).open(wal_path)?;
                let entry_size = 64;
                let offset = 64 + (entry_index * entry_size);

                file.seek(SeekFrom::Start(offset as u64))?;
                file.write_all(&vec![0u8; entry_size])?;
            }

            WalCorruption::PartialEntry {
                entry_index,
                bytes_written,
            } => {
                let file = OpenOptions::new().write(true).open(wal_path)?;
                let entry_size = 64;
                let offset = 64 + (entry_index * entry_size);
                let truncate_at = offset + bytes_written;

                file.set_len(truncate_at as u64)?;
            }
        }

        Ok(())
    }
}

impl Default for FaultInjector {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crash_point_detection() {
        let injector = FaultInjector::new();

        // Initially disabled
        assert!(!injector.should_crash_at(CrashPoint::AfterAppend));

        // Enable crash at specific point
        injector.enable_crash_at(CrashPoint::AfterAppend);
        assert!(injector.should_crash_at(CrashPoint::AfterAppend));
        assert!(!injector.should_crash_at(CrashPoint::BeforeCommitFsync));

        // Disable
        injector.disable_crash();
        assert!(!injector.should_crash_at(CrashPoint::AfterAppend));
    }

    #[test]
    fn test_operation_counter_crash() {
        let injector = FaultInjector::new();

        injector.enable_crash_after_ops(3);

        assert!(!injector.check_operation_crash()); // op 1
        assert!(!injector.check_operation_crash()); // op 2
        assert!(injector.check_operation_crash()); // op 3 - crash!

        // Reset and test again
        injector.reset_counter();
        assert!(!injector.check_operation_crash()); // op 1
    }
}
