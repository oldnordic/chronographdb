# CRITICAL BUG: WAL Replay Infinite Loop Blocks All Benchmarks

**Date**: 2025-11-07
**Severity**: P0 - BLOCKS Task 31 (Performance Benchmarking)
**Status**: UNRESOLVED
**Affected Component**: Storage Manager (`src/storage/manager.rs:replay_wal()`)

---

## Executive Summary

The Write-Ahead Log (WAL) replay function in StorageManager hangs indefinitely when `needs_replay = true`, blocking ALL benchmarks from running. This is NOT specific to LSTS - it affects the first benchmark that tries to initialize storage.

---

## Problem Statement

### Symptom

All benchmarks hang at the message:
```
Before replay: needs replay = true
[PROCESS HANGS INDEFINITELY]
```

### Evidence

1. **LSTS Unit Tests**: ✅ All 11 tests pass
2. **Benchmark Execution**: ❌ All benchmarks hang at WAL replay
3. **Dataset Size**: ❌ Not related (hangs with 20 or 100 nodes)
4. **Benchmark Selection**: ❌ Not related (even with LSTS disabled, RCU-SI hangs)

### Root Cause Location

**File**: `src/storage/manager.rs`
**Function**: `replay_wal()`
**Line**: 1156-1224

```rust
pub fn replay_wal(&self) -> Result<()> {
    // ...
    while current_wal_offset + wal_entry_size <= usable_bytes {  // Line 1156
        // Process WAL entries
        // ...
        current_wal_offset += wal_entry_size;  // Line 1217
    }
    // ...
}
```

---

## Investigation Timeline

### 2025-11-07: Discovery Phase

1. **Initial Attempt**: Standard benchmark run
   - Result: Process killed at "Before replay: needs replay = true"
   - Hypothesis: LSTS benchmark issue

2. **Dataset Reduction**: Reduced nodes from 100 → 20
   - Result: Still hangs
   - Conclusion: Not a data size issue

3. **Native CPU Build**: RUSTFLAGS="-C target-cpu=native"
   - Result: Build stuck at dependency compilation (30+ min)
   - Action: Killed and abandoned

4. **LSTS Isolation**: Commented out LSTS benchmark
   - Result: RCU-SI benchmark still hangs
   - Conclusion: NOT LSTS-specific, WAL replay bug

5. **Clean Data**: Deleted `./bench_data` directory
   - Result: Still hangs on fresh WAL files
   - File created: `./bench_data/rcu_si/store.wal` (4.1K)
   - Conclusion: Bug in replay logic itself

6. **LSTS Unit Tests**: Ran `cargo test lsts --lib`
   - Result: ✅ 11/11 passed
   - Conclusion: LSTS implementation is correct

---

## Technical Analysis

### WAL Replay Loop Logic

**Location**: `src/storage/manager.rs:1156-1218`

```rust
let wal_header: WalHeader = *from_bytes(&wal_lock.mmap[0..std::mem::size_of::<WalHeader>()]);
let usable_bytes = wal_header.logical_len as usize;  // Line 1151

while current_wal_offset + wal_entry_size <= usable_bytes {  // Line 1156
    let start = SEGMENT_HEADER_LEN + current_wal_offset;
    let wal_lock = self.wal.lock();
    let wal_entry = {
        let wal_slice = &wal_lock.mmap[start..start + wal_entry_size];
        *bytemuck::from_bytes::<WalEntry>(wal_slice)
    };
    drop(wal_lock);

    match wal_entry.entry_type {
        WAL_ENTRY_NODE_CREATE => {
            self.write_node_from_wal(&node_rec)?;  // Could hang here
        }
        WAL_ENTRY_EDGE_CREATE => {
            self.append_edge_record(&edge_rec)?;  // Or here
            self.register_edge_for_node(wal_entry.node_id, edge_index)?;
        }
        WAL_ENTRY_NODE_DELETE => {
            self.tombstone_node(wal_entry.node_id)?;  // Or here
        }
        WAL_ENTRY_EDGE_DELETE => {
            self.tombstone_edge(wal_entry.node_id, wal_entry.edge_dst)?;  // Or here
        }
        _ => {}
    }

    current_wal_offset += wal_entry_size;  // Line 1217
}
```

### Possible Causes

1. **Corrupted `usable_bytes`**: If `wal_header.logical_len` is incorrect, loop could run forever
2. **Infinite Recursion**: One of the called functions might recurse back to replay_wal
3. **Lock Deadlock**: Lock contention in nested operations
4. **Operation Hang**: One of the operations (`write_node_from_wal`, `append_edge_record`, etc.) hangs
5. **Memory Corruption**: WAL entries have corrupted data causing undefined behavior

### Debug Println Location

**File**: `src/storage/manager.rs:536`
```rust
println!("Before replay: needs replay = {needs_replay}");
if needs_replay {
    storage_manager.replay_wal()?;  // Hangs here
}
```

This debug print confirms the hang is IN `replay_wal()`, not before it.

---

## Impact Assessment

### Blocked Tasks

- ❌ **Task 31 (Performance Benchmarking)**: Cannot run ANY benchmarks
  - RCU-SI read throughput: Blocked
  - LSTS time-travel latency: Blocked
  - sCRDT merge overhead: Blocked
  - Cross-mode snapshot overhead: Blocked
  - Phase 1 vs Phase 2 comparison: Blocked

### Working Components

- ✅ **LSTS Unit Tests**: All pass
- ✅ **Compilation**: Benchmark infrastructure compiles
- ✅ **Test Data Creation**: Nodes and edges can be added
- ✅ **Storage Initialization** (without replay): Works

### Workaround Attempts

1. **Reduce Dataset Size**: ❌ Failed (still hangs)
2. **Comment Out LSTS**: ❌ Failed (RCU-SI hangs)
3. **Clean Data Directories**: ❌ Failed (recreates WAL, still hangs)
4. **Native CPU Build**: ❌ Failed (build stuck)

---

## Reproduction Steps

1. Clean all data directories:
   ```bash
   rm -rf ./bench_data ./data
   ```

2. Run any benchmark:
   ```bash
   cargo bench --bench mvcc_performance
   ```

3. Observe hang at:
   ```
   Before replay: needs replay = true
   [PROCESS HANGS]
   ```

---

## Recommended Fix Strategy

### Immediate (Debug Mode)

1. **Add Detailed Logging**:
   ```rust
   pub fn replay_wal(&self) -> Result<()> {
       eprintln!("[WAL] Starting replay...");
       eprintln!("[WAL] usable_bytes = {}", usable_bytes);

       while current_wal_offset + wal_entry_size <= usable_bytes {
           eprintln!("[WAL] Processing offset {}/{}", current_wal_offset, usable_bytes);
           // ... existing code ...
           eprintln!("[WAL] Entry type: {}", wal_entry.entry_type);
           // ... process entry ...
           current_wal_offset += wal_entry_size;
       }
       eprintln!("[WAL] Replay complete");
   }
   ```

2. **Add Timeout Protection**:
   ```rust
   use std::time::{Duration, Instant};

   let start_time = Instant::now();
   while current_wal_offset + wal_entry_size <= usable_bytes {
       if start_time.elapsed() > Duration::from_secs(5) {
           bail!("WAL replay timeout after 5s at offset {}", current_wal_offset);
       }
       // ... existing code ...
   }
   ```

3. **Add Iteration Limit**:
   ```rust
   let mut iteration_count = 0;
   let max_iterations = 10000;

   while current_wal_offset + wal_entry_size <= usable_bytes {
       iteration_count += 1;
       if iteration_count > max_iterations {
           bail!("WAL replay exceeded {} iterations", max_iterations);
       }
       // ... existing code ...
   }
   ```

### Medium-term (Root Cause Fix)

1. **Validate WAL Header**:
   - Check `wal_header.logical_len` is reasonable
   - Verify it doesn't exceed file size
   - Add checksums for WAL header integrity

2. **Add Entry Validation**:
   - Validate `wal_entry.entry_type` is in valid range
   - Check referenced IDs exist
   - Validate offsets and lengths

3. **Prevent Recursive Replay**:
   - Ensure called functions don't trigger another replay
   - Add replay guard flag (already exists: `is_replaying`)
   - Verify guard is checked before replay

### Long-term (Architecture Improvement)

1. **WAL Checkpointing**:
   - Truncate WAL after successful checkpoint
   - Prevents unbounded WAL growth

2. **Incremental Replay**:
   - Track last replayed offset
   - Only replay new entries

3. **WAL Corruption Recovery**:
   - Detect corrupted entries
   - Skip/repair instead of hang

---

## Test Data Artifact

**Location**: `./bench_data/rcu_si/`

```
-rw-r--r-- 1 feanor feanor 4,1K 11-07 07:44 edges.csr
-rw-r--r-- 1 feanor feanor   48 11-07 07:44 manifest.meta
-rw-r--r-- 1 feanor feanor 4,1K 11-07 07:44 nodes.dat
-rw-r--r-- 1 feanor feanor 4,1K 11-07 07:44 octree.idx
-rw-r--r-- 1 feanor feanor 4,1K 11-07 07:44 store.wal  ← Causes hang
```

This 4.1K WAL file was created fresh during benchmark initialization and causes immediate hang on replay.

---

## Files Modified (Benchmark Infrastructure - Ready to Commit)

### Created Files ✅

1. `benches/mvcc_performance.rs` (366 lines)
   - 5 comprehensive benchmark groups
   - LSTS temporarily disabled (line 339)
   - Performance targets documented

2. `docs/TASK31-ARCHITECTURE-NOTES.md` (190 lines)
   - GPU-native architecture vision
   - Transitional vs target architecture

3. `docs/TASK31-RED-PHASE-FINDINGS.md` (650 lines)
   - Complete RED phase analysis
   - Architectural bottleneck identification

4. `docs/TASK31-SESSION-SUMMARY.md`
   - Session work summary
   - Blocking issues documented

5. `docs/BUG-WAL-REPLAY-HANGS.md` (this file)
   - Comprehensive bug report

6. `verification/lsts/VERIFICATION-STATUS.md`
   - Task 14 GREEN phase status
   - Lean proofs implementation summary

### Modified Files ✅

1. `src/lib.rs`:
   - Made `build_store()` public (line 905)
   - Added `add_test_node()` method (lines 95-99)
   - **CRITICAL**: Removed `dbg!()` macros from `node_at()` hot path

2. `Cargo.toml`:
   - Added criterion benchmarking framework
   - Added benchmark configuration

3. `verification/lsts/SliceEquivalence.lean`:
   - Implemented 3/3 test theorem proofs (GREEN phase)

---

## Next Session Actions

### Priority 1: Fix WAL Replay

1. Add detailed logging to `replay_wal()` to identify exact hang point
2. Add timeout protection (5-10 seconds)
3. Add iteration counter with reasonable limit
4. Run benchmark with logging to see where it hangs

### Priority 2: Validate Fix

1. Run single benchmark: `cargo bench --bench mvcc_performance -- rcu_si_read_throughput`
2. Verify completes without hanging
3. Check criterion HTML reports for baseline measurements

### Priority 3: Establish Baseline

1. Run all 4 enabled benchmarks
2. Document baseline performance measurements
3. Begin Task 31 GREEN phase optimization

---

## References

- **Task 31 Definition**: ai-dev-tasks/task_31_performance_benchmarking_suite.md
- **Storage Manager**: src/storage/manager.rs
- **WAL Implementation**: src/storage/wal.rs
- **Session Summary**: docs/TASK31-SESSION-SUMMARY.md
- **Architecture Notes**: docs/TASK31-ARCHITECTURE-NOTES.md

---

**Status**: BLOCKING - Task 31 cannot proceed until WAL replay bug is fixed

**Estimated Fix Time**: 1-2 hours (add logging, identify root cause, implement fix, verify)

**Task-Master Status**: Task 31 remains `in-progress` until this blocker is resolved
