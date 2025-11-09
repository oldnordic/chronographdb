# LSTS-MVCC Formal Verification

**Task 14**: Add LSTS Verification (Lean/Dafny)
**Status**: RED Phase Complete - Unproven specifications created
**TDD Methodology**: Test-Driven Development for Formal Verification

---

## Overview

This directory contains formal verification for the LSTS-MVCC (Log-Structured Temporal Slices with Multi-Version Concurrency Control) implementation. We use:

- **Lean 4**: Mathematical proofs for slice equivalence
- **Dafny**: Specifications for log monotonicity and termination

---

## TDD Workflow

### Phase 1: RED ✅ (Current)

**Goal**: Create failing verification scaffolds

**Status**: COMPLETE

**Files Created**:
1. `lsts/SliceEquivalence.lean` - Slice ⊕ roll-forward equivalence (3 theorems with `sorry`)
2. `lsts/LogMonotonicity.dfy` - Log monotonicity specifications (3 lemmas with `{:verify false}`)
3. `lsts/Termination.dfy` - Termination proofs (4 tests with `{:verify false}`)

**Expected Behavior**: All verification should FAIL or show warnings about unproven properties.

### Phase 2: GREEN (Next)

**Goal**: Implement proofs to make verification pass

**Tasks**:
1. Replace `sorry` in Lean with actual proofs
2. Remove `assume` and enable verification in Dafny (`{:verify true}`)
3. Provide termination metrics and loop invariants

### Phase 3: REFACTOR (Final)

**Goal**: Clean up and optimize proofs

**Tasks**:
1. Simplify proof steps
2. Extract common lemmas
3. Add documentation
4. Performance optimization

---

## Installation

### Lean 4

```bash
# Install elan (Lean version manager)
curl https://raw.githubusercontent.com/leanprover/elan/master/elan-init.sh -sSf | sh

# Install Lean 4
elan install leanprover/lean4:stable

# Verify installation
lean --version
```

### Dafny

```bash
# Download Dafny (https://github.com/dafny-lang/dafny/releases)
# For Linux:
wget https://github.com/dafny-lang/dafny/releases/download/v4.4.0/dafny-4.4.0-x64-ubuntu-20.04.zip
unzip dafny-4.4.0-x64-ubuntu-20.04.zip
sudo mv dafny /usr/local/

# Add to PATH
export PATH="/usr/local/dafny:$PATH"

# Verify installation
dafny --version
```

---

## Running Verification (RED Phase)

### Verify Lean Proofs FAIL

```bash
cd verification/lsts
lean SliceEquivalence.lean
```

**Expected Output**:
```
SliceEquivalence.lean:162:2: warning: declaration uses 'sorry'
SliceEquivalence.lean:172:2: warning: declaration uses 'sorry'
SliceEquivalence.lean:184:2: warning: declaration uses 'sorry'
```

**Status**: ❌ FAIL (RED) - 3 unproven theorems

### Verify Dafny Specs FAIL

```bash
cd verification/lsts
dafny verify LogMonotonicity.dfy
```

**Expected Output**:
```
LogMonotonicity.dfy(80,5): Warning: assume statement
LogMonotonicity.dfy(123,0): Warning: lemma marked {:verify false}
LogMonotonicity.dfy(133,0): Warning: lemma marked {:verify false}
```

**Status**: ❌ FAIL (RED) - Uses assumes, verification disabled

### Verify Termination Proofs FAIL

```bash
cd verification/lsts
dafny verify Termination.dfy
```

**Expected Output**:
```
Termination.dfy(183,0): Warning: lemma marked {:verify false}
Termination.dfy(192,0): Warning: lemma marked {:verify false}
Termination.dfy(200,0): Warning: lemma marked {:verify false}
```

**Status**: ❌ FAIL (RED) - Verification disabled for all lemmas

---

## Verification Properties

### 1. Slice Equivalence (Lean)

**Property**: `Slice_k ⊕ Log_k..ts = State@ts`

**File**: `lsts/SliceEquivalence.lean`

**What It Proves**:
- Reconstructing state by replaying logs from a slice produces the correct result
- Time-travel queries are mathematically sound
- Roll-forward operation is equivalent to having a complete snapshot

**Theorems**:
1. `test_roll_forward_simple` - Basic roll-forward produces valid state
2. `test_empty_log_equals_slice` - Empty log yields slice state exactly
3. `test_single_operation` - Single operation is applied correctly

**Status**: RED - All use `sorry` (unproven)

### 2. Log Monotonicity (Dafny)

**Property**: Log epochs never decrease

**File**: `lsts/LogMonotonicity.dfy`

**What It Proves**:
- Operations appended to log have monotonically increasing epochs
- No out-of-order writes possible
- Temporal ordering is maintained

**Methods**:
1. `Append` - Adding operation preserves monotonicity
2. `ReplayRange` - Filtered operations remain monotonic
3. `AllOperations` - Full log maintains monotonicity

**Lemmas**:
1. `AppendPreservesMonotonicity` - Formal proof of monotonicity preservation
2. `EmptyLogMonotonic` - Base case: empty log is trivially monotonic
3. `FilterPreservesMonotonicity` - Filtering doesn't break monotonicity

**Status**: RED - Methods use `assume`, lemmas have `{:verify false}`

### 3. Termination (Dafny)

**Property**: Time-travel queries always terminate

**File**: `lsts/Termination.dfy`

**What It Proves**:
- `FindNearestSlice` terminates (bounded by slice count)
- `FindLogsForReplay` terminates (bounded by log count)
- `QueryAtEpochWithReplay` terminates (composition)

**Methods**:
1. `FindNearestSlice` - Linear search over slices
2. `FindLogsForReplay` - Filter logs by epoch range
3. `QueryAtEpochWithReplay` - Complete time-travel query

**Decreases Clauses**:
- `FindNearestSlice`: `|slices| - i` (loop counter decreases)
- `FindLogsForReplay`: `|logs| - i` (loop counter decreases)
- `QueryAtEpochWithReplay`: `|slices| + |logs|` (composition bound)

**Status**: RED - Decreases clauses present but no termination proofs

---

## Mapping to Rust Implementation

### Slice Equivalence → `query_at_epoch_with_replay`

**Rust**: `src/acceleration/lsts_mvcc.rs:436-451`

```rust
pub fn query_at_epoch_with_replay(&self, target_epoch: Epoch) -> Result<TemporalView> {
    let base_slice = self.find_nearest_slice(target_epoch)?;
    let (_, slice_end) = base_slice.epoch_range();
    let logs_to_replay = self.find_logs_for_replay(slice_end, target_epoch);
    Ok(TemporalView { base_slice, replay_logs: logs_to_replay, target_epoch })
}
```

**Lean**: `SliceEquivalence.lean:179-188`

```lean
def rollForward (slice : TemporalSlice) (log : RollForwardLog) (target_epoch : Epoch) : State :=
  let base_state := sliceToState slice
  let ops_to_replay := filterLogsByEpochRange log.operations slice.end_epoch target_epoch
  let final_state := applyOperations base_state ops_to_replay
  { final_state with epoch := target_epoch }
```

### Log Monotonicity → `RollForwardLog::append`

**Rust**: `src/acceleration/lsts_mvcc.rs:197-215`

```rust
pub fn append(&self, operation: LogOperation) -> Result<()> {
    let op_epoch = operation.epoch();
    let mut end_epoch = self.end_epoch.write();
    if op_epoch > *end_epoch {
        *end_epoch = op_epoch;
    }
    let mut ops = self.operations.write();
    ops.push(operation);
    Ok(())
}
```

**Dafny**: `LogMonotonicity.dfy:63-82`

```dafny
method Append(op: LogOperation)
    requires Valid()
    modifies this
    ensures Valid()
    ensures forall i :: 0 <= i < |old(operations)| ==>
        GetEpoch(old(operations)[i]) <= GetEpoch(op)
{
    var op_epoch := GetEpoch(op);
    if op_epoch > end_epoch {
        end_epoch := op_epoch;
    }
    operations := operations + [op];
    assume Valid();  // RED: Needs proof
}
```

### Termination → `find_nearest_slice` + `find_logs_for_replay`

**Rust**: `src/acceleration/lsts_mvcc.rs:406-426`

```rust
pub fn find_nearest_slice(&self, epoch: Epoch) -> Option<Arc<TemporalSlice>> {
    let slices = self.slices.read();
    slices.values()
        .filter(|slice| slice.start_epoch <= epoch)
        .max_by_key(|slice| slice.start_epoch.0)
        .cloned()
}

pub fn find_logs_for_replay(&self, slice_end: Epoch, target_epoch: Epoch) -> Vec<Arc<RollForwardLog>> {
    let logs = self.logs.read();
    logs.values()
        .filter(|log| {
            let (log_start, log_end) = log.epoch_range();
            log_start < target_epoch && log_end >= slice_end
        })
        .cloned()
        .collect()
}
```

**Dafny**: `Termination.dfy:86-118` and `131-158`

```dafny
method FindNearestSlice(target_epoch: Epoch) returns (result: TemporalSlice?)
    requires Valid()
    decreases |slices|
{
    // Linear search with termination proof
    while i < |slices|
        decreases |slices| - i
    { ... }
}

method FindLogsForReplay(slice_end: Epoch, target_epoch: Epoch) returns (result: seq<RollForwardLog>)
    requires Valid()
    decreases |logs|
{
    // Filter with termination proof
    while i < |logs|
        decreases |logs| - i
    { ... }
}
```

---

## Success Criteria

### RED Phase (Current) ✅

- [x] Lean file with unproven theorems (`sorry`)
- [x] Dafny files with disabled verification (`{:verify false}`, `assume`)
- [x] All properties formally stated
- [x] Mapping to Rust implementation documented

### GREEN Phase (Next)

- [ ] All Lean theorems proven (no `sorry`)
- [ ] All Dafny methods verified (no `assume`)
- [ ] All Dafny lemmas enabled (`{:verify true}`)
- [ ] Verification passes without warnings

### REFACTOR Phase (Final)

- [ ] Proofs are clean and readable
- [ ] Common lemmas extracted
- [ ] Performance optimized
- [ ] Documentation complete

---

## Current Status

**Phase**: RED ✅
**Next**: GREEN (implement proofs)
**Files**: 3 verification files created
**Lines**: ~650 lines of specification code
**Properties**: 10 theorems/lemmas stated (all unproven)

**TDD Principle**: We have failing tests (unproven specifications). Next step is to make them pass (implement proofs).
