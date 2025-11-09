# Bug #5: Recursive Lock in append_edge_record()

## Status: ✅ FIXED

**Discovered**: 2025-11-07 (Session 5)
**Fixed**: 2025-11-07 (Session 5)
**Session**: 5 (Continuation from Session 4)
**Blocker**: Test `test_no_deadlock_on_append_edge` timing out >60s

---

## Root Cause

**File**: `src/storage/manager.rs:1487-1525`

The `append_edge_record()` function had **TWO recursive lock bugs**:

### Bug #5a: Recursive Lock via write_edges_header()

```rust
// ❌ BUGGY CODE
pub fn append_edge_record(&self, record: &EdgeRec) -> Result<u32> {
    // ... earlier code ...

    let mut edges_lock = self.edges.lock();  // Line 1517 - Acquires edges lock
    let mmap_slice = &mut edges_lock.mmap[...];
    mmap_slice.copy_from_slice(bytes_of(record));

    self.write_edges_header();  // Line 1521 - Tries to lock edges AGAIN! 💥
    self.mark_dirty()?;
    Ok(edge_index)
}

fn write_edges_header(&self) {
    let mut edges_lock = self.edges.lock();  // Line 676 - DEADLOCK!
    // ...
}
```

### Bug #5b: Recursive Lock via mark_dirty()

Even if `write_edges_header()` didn't have a recursive lock, `mark_dirty()` would still cause a deadlock:

```rust
let mut edges_lock = self.edges.lock();  // Line 1517
// ...
self.mark_dirty()?;  // Line 1522

// mark_dirty() calls update_manifest_lengths_inner() which does:
fn update_manifest_lengths_inner(...) {
    let edges_lock = self.edges.lock();  // Line 697 - DEADLOCK!
    // ...
}
```

---

## Why This Wasn't Caught Earlier

This is the **same pattern as Bugs #1-3** (Session 1-3), but in a different function:

- **Bug #1**: `ensure_node_capacity()` held `nodes.lock()` → called `mark_dirty()`
- **Bug #2**: `write_node_at()` held `nodes.lock()` → called `mark_dirty()`
- **Bug #3**: `append_wal_entry()` held `wal.lock()` → called `mark_dirty()`
- **Bug #4**: `mark_dirty()` held `manifest.lock()` → called `update_manifest_lengths()`
- **Bug #5**: `append_edge_record()` held `edges.lock()` → called `write_edges_header()` + `mark_dirty()` ⭐ **THIS BUG**

---

## The Fix

**Solution**: Drop `edges_lock` before calling functions that might lock edges.

```rust
// ✅ FIXED CODE
pub fn append_edge_record(&self, record: &EdgeRec) -> Result<u32> {
    // ... calculate offset ...

    {
        let mut edges_lock = self.edges.lock();
        let mmap_slice = &mut edges_lock.mmap[...];
        mmap_slice.copy_from_slice(bytes_of(record));
    } // Drop edges_lock BEFORE calling write_edges_header() and mark_dirty()

    self.write_edges_header();  // ✅ Safe - no edges_lock held
    self.mark_dirty()?;         // ✅ Safe - no edges_lock held
    Ok(edge_index)
}
```

---

## Verification

### Before Fix
```bash
$ cargo test --test recursive_lock_regression
running 3 tests
test test_recursive_manifest_lock_detection ... ok
test test_concurrent_writes_no_deadlock ... ok
test test_no_deadlock_on_append_edge has been running for over 60 seconds
[TIMEOUT - DEADLOCK]
```

**Result**: 2/3 tests passing (67%)

### After Fix
```bash
$ cargo test --test recursive_lock_regression
running 3 tests
test test_recursive_manifest_lock_detection ... ok
test test_concurrent_writes_no_deadlock ... ok
test test_no_deadlock_on_append_edge ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

**Result**: 3/3 tests passing (100%) ✅

---

## Historical Context

### All 5 Recursive Lock Bugs (Sessions 1-5)

**Bug #1** (Session 1): `ensure_node_capacity()` → `mark_dirty()`
- **Pattern**: Held `nodes.lock()` while calling `mark_dirty()`
- **Fix**: Drop `nodes.lock()` before calling `mark_dirty()`

**Bug #2** (Session 1): `write_node_at()` → `mark_dirty()`
- **Pattern**: Held `nodes.lock()` while calling `mark_dirty()`
- **Fix**: Drop `nodes.lock()` before calling `mark_dirty()`

**Bug #3** (Session 1): `append_wal_entry()` → `mark_dirty()`
- **Pattern**: Held `wal.lock()` while calling `mark_dirty()`
- **Fix**: Drop `wal.lock()` before calling `mark_dirty()`

**Bug #4** (Session 4): `mark_dirty()` → `update_manifest_lengths()`
- **Pattern**: Internal recursive lock within `mark_dirty()` itself
- **Fix**: Use _inner pattern with lock parameter passing

**Bug #5** (Session 5): `append_edge_record()` → `write_edges_header()` + `mark_dirty()` ⭐ **THIS BUG**
- **Pattern**: Held `edges.lock()` while calling functions that lock edges
- **Fix**: Drop `edges.lock()` before calling `write_edges_header()` and `mark_dirty()`

---

## Key Lessons

### Technical Insights

1. **The pattern repeats**: Holding a lock while calling functions that might acquire the same lock is a common anti-pattern

2. **Lock ordering must be documented**: Without explicit rules, these bugs are easy to introduce

3. **Debug assertions catch them early**: The `ManifestGuard` from Bug #4 would have caught similar patterns if applied to all locks

### Process Insights

4. **Comprehensive testing is essential**: Regression tests caught this bug that benchmarks might have missed

5. **Timeout = Deadlock**: When a test times out consistently, it's likely a deadlock

6. **Pattern recognition matters**: This bug followed the exact same pattern as Bugs #1-3, just in a different location

---

## Implementation Details

### Files Modified

- `src/storage/manager.rs` (line 1516-1525)
  - Added explicit scope block around `edges_lock`
  - Added comment explaining why lock is dropped

### Tests

- `tests/recursive_lock_regression.rs::test_no_deadlock_on_append_edge`
  - **Before fix**: Timeout >60s (deadlock)
  - **After fix**: Passes in <1s

---

## Related Documentation

### Session History
- [SESSION-1-WAL-FIX.md](./SESSION-1-WAL-FIX.md) - Bugs #1-3
- [SESSION-3-COMPLETE-SUMMARY.md](./SESSION-3-COMPLETE-SUMMARY.md) - CPU optimization
- [SESSION-4-RECURSIVE-LOCK-FIX-COMPLETE.md](./SESSION-4-RECURSIVE-LOCK-FIX-COMPLETE.md) - Bug #4
- [SESSION-4-FINAL-SUMMARY.md](./SESSION-4-FINAL-SUMMARY.md) - Session 4 summary
- [SESSION-5-CONTINUATION-SUMMARY.md](./SESSION-5-CONTINUATION-SUMMARY.md) - Session 5 summary

### Architecture
- [LOCK-ORDERING-POLICY.md](./LOCK-ORDERING-POLICY.md) - Lock ordering rules
- [CLAUDE.md](../CLAUDE.md) - Project instructions

---

## Conclusion

Bug #5 was discovered during test verification in Session 5 when `test_no_deadlock_on_append_edge` consistently timed out. Analysis revealed it followed the exact same pattern as Bugs #1-3: holding a lock while calling functions that try to acquire the same lock.

The fix is simple and follows established patterns: drop the lock before calling potentially recursive functions.

**Status**: ✅ **FIXED & VERIFIED** (3/3 regression tests now passing)

---

**Session**: 5
**Date**: 2025-11-07
**Bug**: Recursive lock #5 in `append_edge_record()`
**Fix**: Drop `edges.lock()` before calling `write_edges_header()` and `mark_dirty()`
**Verification**: 🎯 **3/3 TESTS PASSING**
