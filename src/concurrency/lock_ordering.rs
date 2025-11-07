//! Lock Ordering Infrastructure
//!
//! Enforces global lock ordering to prevent deadlocks.
//! In debug builds, panics immediately if lock order is violated.
//! Zero cost in release builds.

use std::cell::Cell;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum LockLevel {
    TxManager = 0,
    Wal = 1,
    Manifest = 2,
    Mvcc = 3,
    Stores = 4,      // NodeStore, EdgeStore, Octree
    Spatial = 5,
}

#[cfg(debug_assertions)]
thread_local! {
    /// Tracks the current lock level held by this thread.
    /// None = no locks held
    /// Some(level) = holding lock at this level
    static CURRENT_LOCK_LEVEL: Cell<Option<LockLevel>> = Cell::new(None);
}

/// Check if acquiring a lock at `new_level` would violate lock ordering.
/// Panics in debug builds if ordering is violated.
#[cfg(debug_assertions)]
pub fn check_lock_order(new_level: LockLevel) {
    CURRENT_LOCK_LEVEL.with(|current| {
        if let Some(held_level) = current.get() {
            if new_level <= held_level {
                panic!(
                    "🚨 LOCK ORDERING VIOLATION! 🚨\n\
                    Attempting to acquire {:?} while holding {:?}.\n\
                    Lock order must be: TxManager → WAL → Manifest → MVCC → Stores → Spatial\n\
                    This will cause deadlock!",
                    new_level, held_level
                );
            }
        }
        current.set(Some(new_level));
    });
}

/// Mark that a lock at this level has been released.
#[cfg(debug_assertions)]
pub fn release_lock(_level: LockLevel) {
    CURRENT_LOCK_LEVEL.with(|current| {
        current.set(None);
    });
}

/// No-op in release builds
#[cfg(not(debug_assertions))]
#[inline(always)]
pub fn check_lock_order(_new_level: LockLevel) {}

#[cfg(not(debug_assertions))]
#[inline(always)]
pub fn release_lock(_level: LockLevel) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(debug_assertions)]
    fn test_correct_lock_order() {
        // Should not panic - correct order
        check_lock_order(LockLevel::TxManager);
        release_lock(LockLevel::TxManager);

        check_lock_order(LockLevel::Wal);
        release_lock(LockLevel::Wal);

        check_lock_order(LockLevel::Manifest);
        release_lock(LockLevel::Manifest);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "LOCK ORDERING VIOLATION")]
    fn test_reverse_order_panics() {
        // Should panic - reversed order
        check_lock_order(LockLevel::Manifest);
        check_lock_order(LockLevel::Wal); // 💥 Panic!
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "LOCK ORDERING VIOLATION")]
    fn test_same_level_panics() {
        // Should panic - same level (re-entrance)
        check_lock_order(LockLevel::Stores);
        check_lock_order(LockLevel::Stores); // 💥 Panic!
    }

    #[test]
    #[cfg(debug_assertions)]
    fn test_full_hierarchy() {
        // Should not panic - correct full order
        check_lock_order(LockLevel::TxManager);
        release_lock(LockLevel::TxManager);

        check_lock_order(LockLevel::TxManager);
        check_lock_order(LockLevel::Wal);
        release_lock(LockLevel::Wal);
        release_lock(LockLevel::TxManager);

        check_lock_order(LockLevel::TxManager);
        check_lock_order(LockLevel::Wal);
        check_lock_order(LockLevel::Manifest);
        check_lock_order(LockLevel::Mvcc);
        check_lock_order(LockLevel::Stores);
        check_lock_order(LockLevel::Spatial);
        release_lock(LockLevel::Spatial);
        release_lock(LockLevel::Stores);
        release_lock(LockLevel::Mvcc);
        release_lock(LockLevel::Manifest);
        release_lock(LockLevel::Wal);
        release_lock(LockLevel::TxManager);
    }
}
