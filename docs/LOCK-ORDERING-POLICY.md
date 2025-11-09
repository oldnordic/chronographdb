# Lock Ordering Policy

## 🔒 CRITICAL: Global Lock Ordering Rules

**Last Updated**: 2025-11-07 (Session 5 - Task 50: Transaction Hierarchy)

---

## Global Lock Order (MANDATORY)

**All code MUST acquire locks in this order:**

```
TxManager → WAL → Manifest → MVCC → Stores (Nodes/Edges/Octree) → Spatial Indexes
```

**Violating this order causes deadlocks!**

---

## Core Rules

### Rule 1: Acquire Locks in Order
Always acquire locks from left to right in the global order. Never skip or reverse the order.

```rust
// ✅ CORRECT
let wal_lock = self.wal.lock();
let manifest_lock = self.manifest.lock();
let nodes_lock = self.nodes.lock();
// ... use locks

// ❌ INCORRECT (Reversed order - DEADLOCK RISK!)
let nodes_lock = self.nodes.lock();
let manifest_lock = self.manifest.lock();  // 💥 Potential deadlock
```

### Rule 2: Re-entrant Locks PROHIBITED
**The same thread cannot lock the same mutex twice.** `parking_lot::Mutex` is NOT reentrant.

```rust
// ❌ RECURSIVE LOCK (Bug #4)
fn buggy_function(&self) {
    let lock = self.manifest.lock();
    self.another_function();  // ❌ another_function tries to lock manifest again
}

// ✅ CORRECT (Use _inner pattern)
fn correct_function(&self) {
    let mut lock = self.lock_manifest();
    self.another_function_inner(&mut lock.guard);  // ✅ Pass lock to inner helper
}

fn another_function_inner(&self, manifest: &mut MutexGuard<Manifest>) {
    // ✅ Use passed lock, don't acquire new one
}
```

### Rule 3: Internal Helpers Must NOT Acquire Parent Locks
Functions named `*_inner` must **never** acquire their parent lock. They accept the lock as a parameter.

```rust
// ✅ CORRECT PATTERN
pub fn update_manifest(&self) -> Result<()> {
    let mut lock = self.lock_manifest();  // Acquire lock
    self.update_manifest_inner(&mut lock.guard)?;  // Pass lock to inner
    Ok(())
}

fn update_manifest_inner(&self, manifest: &mut MutexGuard<Manifest>) -> Result<()> {
    // ✅ Use passed lock - no self.manifest.lock() here!
    manifest.some_field = new_value;
    Ok(())
}

// ❌ ANTI-PATTERN
fn buggy_inner(&self) {
    let lock = self.manifest.lock();  // ❌ NEVER do this in an _inner function!
}
```

### Rule 4: Drop Locks Explicitly Before Calling Functions
If a function might acquire locks, drop your locks explicitly before calling it.

```rust
// ✅ CORRECT
fn correct_caller(&self) -> Result<()> {
    {
        let mut lock = self.lock_manifest();
        lock.set_clean(false);
        self.update_manifest_inner(&mut lock.guard)?;
    } // Lock dropped here (RAII)

    // Now safe to call functions that might lock
    self.write_manifest_file()?;
    Ok(())
}

// ❌ INCORRECT
fn buggy_caller(&self) -> Result<()> {
    let lock = self.lock_manifest();
    self.write_manifest_file()?;  // ❌ Might try to lock manifest again!
    Ok(())
}
```

### Rule 5: Use lock_manifest() for Debug Safety
Use the `lock_manifest()` helper instead of direct `self.manifest.lock()` to get debug assertion checking.

```rust
// ✅ RECOMMENDED
let mut lock = self.lock_manifest();  // Detects recursive locks in debug builds

// ⚠️ NOT RECOMMENDED (No safety check)
let mut lock = self.manifest.lock();  // Silent deadlock in debug builds
```

---

## Transaction Manager Lock Hierarchy

### TxManager Locks (Highest Priority)

**TxManager locks** (highest priority in the hierarchy):
- `next_tx_id: Mutex<u64>` - Transaction ID allocation
- `next_lsn: Mutex<u64>` - Log Sequence Number allocation
- `active_transactions: RwLock<HashMap<...>>` - Transaction registry

**Lock order within TxManager operations**:
```rust
// ✅ CORRECT: TxManager locks before WAL
let tx_id = self.next_tx_id.lock();
let lsn = self.next_lsn.lock();
self.storage.append_wal_entry(entry)?;  // WAL locked inside

// ❌ INCORRECT: WAL before TxManager
self.storage.append_wal_entry(entry)?;  // WAL locked
let tx_id = self.next_tx_id.lock();      // 💥 Deadlock risk!
```

### Transaction Commit Path

**Lock ordering during transaction commit** (follows full hierarchy):

```rust
fn commit_transaction(&self, ...) -> Result<()> {
    // Phase 1: TxManager locks (validation)
    {
        let mut meta = metadata.write();  // TxManager level
        validate_transaction(...)?;
        meta.status = TransactionStatus::Committing;
    }

    // Phase 2: WAL locks (write log entries)
    {
        for op in &operations {
            storage.append_wal_entry(...)?;  // WAL level
        }
        storage.sync_all()?;  // Fsync durability
    }

    // Phase 3: Stores locks (apply to storage)
    {
        apply_operations(&operations)?;  // Stores level
    }

    // Phase 4: TxManager locks (update status)
    {
        let mut meta = metadata.write();  // TxManager level again
        meta.status = TransactionStatus::Committed;
        active_transactions.remove(&tx_id);
    }
}
```

**Key insight**: TxManager locks can be acquired multiple times in the same function, but only if:
1. Each lock is **explicitly released** before the next phase
2. Locks are released using explicit scope blocks `{ ... }`
3. No other locks are held between TxManager lock acquisitions

### Debug Assertions for Lock Ordering

**Lock ordering infrastructure** (`src/concurrency/lock_ordering.rs`):
- Tracks current lock level per thread (thread-local)
- Panics immediately if ordering is violated (debug builds only)
- Zero cost in release builds

```rust
#[cfg(debug_assertions)]
check_lock_order(LockLevel::TxManager);

let tx_id = self.next_tx_id.lock();
// ... use lock ...

#[cfg(debug_assertions)]
release_lock(LockLevel::TxManager);
```

**Panic message on violation**:
```
🚨 LOCK ORDERING VIOLATION! 🚨
Attempting to acquire Wal while holding Manifest.
Lock order must be: TxManager → WAL → Manifest → MVCC → Stores → Spatial
This will cause deadlock!
```

---

## Debug Assertion Guard

**Feature**: Thread-local recursive lock detector (debug builds only)

```rust
#[cfg(debug_assertions)]
thread_local! {
    static MANIFEST_LOCKED: std::cell::Cell<bool> = std::cell::Cell::new(false);
}
```

**What it does**:
- Panics immediately if `lock_manifest()` is called while the same thread already holds the lock
- Zero cost in release builds
- Prevents recursive lock bugs from becoming silent deadlocks

**Panic message**:
```
🚨 RECURSIVE MANIFEST LOCK DETECTED! 🚨
The manifest lock is already held by this thread.
This indicates a recursive lock bug that will deadlock in release builds.
Check the call stack for lock_manifest() → function → lock_manifest() patterns.
```

---

## Common Patterns

### Pattern 1: Public Wrapper + Inner Helper

```rust
// Public API - acquires its own lock
pub fn update_lengths(&self) -> Result<()> {
    let mut lock = self.lock_manifest();
    self.update_lengths_inner(&mut lock.guard)
}

// Internal helper - assumes lock already held
fn update_lengths_inner(&self, manifest: &mut MutexGuard<Manifest>) -> Result<()> {
    let nodes_lock = self.nodes.lock();
    // ... update manifest from nodes
    Ok(())
}
```

**Benefits**:
- Public API convenient for external callers
- Inner helper can be called by functions already holding the lock
- No recursive lock risk

### Pattern 2: Lock Scoping with Explicit Drop

```rust
fn complex_operation(&self) -> Result<()> {
    // Phase 1: Update manifest (with lock)
    {
        let mut manifest_lock = self.lock_manifest();
        manifest_lock.set_clean(false);
        self.update_manifest_inner(&mut manifest_lock.guard)?;
    } // Lock dropped here

    // Phase 2: Write to disk (might lock manifest again)
    self.write_manifest_file()?;

    Ok(())
}
```

### Pattern 3: Concurrent Access Without Blocking

```rust
// Reader pattern - take snapshot
pub fn read_node(&self, id: u64) -> Result<NodeRec> {
    let nodes_lock = self.nodes.lock();
    let node = self.read_node_raw_inner(&nodes_lock, id)?;
    drop(nodes_lock);  // Drop ASAP to unblock writers
    Ok(node)
}

// Writer pattern - minimize critical section
pub fn write_node(&self, node: &NodeRec) -> Result<()> {
    let mut nodes_lock = self.nodes.lock();
    // ... write node
    drop(nodes_lock);  // Drop before calling mark_dirty

    self.mark_dirty()?;  // Safe - nodes_lock already dropped
    Ok(())
}
```

---

## Historical Bugs (FIXED)

### Bug #1: ensure_node_capacity() Recursive Lock
**Problem**: `ensure_node_capacity()` held `nodes.lock()` and called `mark_dirty()` which tried to lock `nodes` again.

**Fix**: Drop `nodes.lock()` before calling `mark_dirty()`.

### Bug #2: write_node_at() Recursive Lock
**Problem**: `write_node_at()` held `nodes.lock()` and called `mark_dirty()` which tried to lock `nodes` again.

**Fix**: Drop `nodes.lock()` before calling `mark_dirty()`.

### Bug #3: append_wal_entry() Recursive Lock
**Problem**: `append_wal_entry()` held `wal.lock()` and called `mark_dirty()` which tried to lock `wal` again.

**Fix**: Drop `wal.lock()` before calling `mark_dirty()`.

### Bug #4: mark_dirty() Internal Recursive Lock (Session 4)
**Problem**: `mark_dirty()` held `manifest.lock()` and called `update_manifest_lengths()` which tried to lock `manifest` again.

**Fix**: Refactor using _inner pattern:
```rust
fn mark_dirty(&self) -> Result<()> {
    let mut lock = self.lock_manifest();
    lock.set_clean(false);
    self.update_manifest_lengths_inner(&mut lock.guard)?;  // Pass lock!
    drop(lock);
    self.write_manifest_file()
}
```

### Bug #5: append_edge_record() Recursive Lock (Session 5)
**Problem**: `append_edge_record()` held `edges.lock()` and called `write_edges_header()` (which locks edges) and `mark_dirty()` (which locks edges via `update_manifest_lengths_inner()`).

**Fix**: Drop `edges.lock()` before calling both functions:
```rust
{
    let mut edges_lock = self.edges.lock();
    // ... write edge data ...
} // Drop edges_lock

self.write_edges_header();  // Safe - no lock held
self.mark_dirty()?;         // Safe - no lock held
```

---

## Code Review Checklist

Before committing code that acquires locks, verify:

- [ ] **Lock order follows global policy** (TxManager → WAL → Manifest → MVCC → Stores → Spatial)
- [ ] **No recursive locks** (same lock not acquired twice by same thread)
- [ ] **_inner functions take lock as parameter** (don't acquire their parent lock)
- [ ] **Locks dropped before calling functions** that might acquire same lock
- [ ] **lock_manifest() used** instead of direct self.manifest.lock()
- [ ] **check_lock_order() added** for critical lock acquisitions in TransactionManager
- [ ] **release_lock() called** after lock is dropped (debug assertions)
- [ ] **Critical sections minimized** (lock held for shortest time possible)
- [ ] **Deadlock tested** with concurrent access tests

---

## Testing

### Regression Tests
- `tests/recursive_lock_regression.rs` - Catches recursive lock bugs
- `tests/cpu_optimization_regression.rs` - Catches CPU-related deadlocks

### Running Tests
```bash
# Run all tests (including deadlock detection)
cargo test

# Run specific recursive lock tests
cargo test recursive_lock

# Run with debug assertions (recommended)
cargo test --profile=dev
```

---

## Documentation References

- [SESSION-4-RECURSIVE-LOCK-FIX-COMPLETE.md](./SESSION-4-RECURSIVE-LOCK-FIX-COMPLETE.md) - Bug #4 fix details
- [SESSION-3-COMPLETE-SUMMARY.md](./SESSION-3-COMPLETE-SUMMARY.md) - Bugs #1-3 fixes
- [CPU-OPTIMIZATION-GUARDRAILS.md](./CPU-OPTIMIZATION-GUARDRAILS.md) - CPU-related deadlock prevention
- [CLAUDE.md](../CLAUDE.md) - Project instructions

---

## Summary

**Golden Rules**:
1. **Global order**: TxManager → WAL → Manifest → MVCC → Stores → Spatial
2. **No re-entrance**: Same lock cannot be acquired twice by same thread
3. **_inner pattern**: Internal helpers take locks as parameters
4. **Explicit drops**: Drop locks before calling functions that might lock
5. **Use lock_manifest()**: Get debug safety for manifest locks
6. **Use check_lock_order()**: Add debug assertions for all critical lock acquisitions

**Remember**: Deadlocks are **silent** in release builds but **panic** in debug builds with our safety guard.

---

**Last Updated**: 2025-11-07 (Session 5 - Task 50)
**Status**: ✅ Complete with TransactionManager lock hierarchy added
