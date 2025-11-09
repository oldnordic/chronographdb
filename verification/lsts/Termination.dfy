/*
 * LSTS-MVCC Verification: Termination Proofs
 *
 * Property: Time-travel queries always terminate
 *
 * This specification verifies that:
 * 1. find_nearest_slice terminates (bounded search over slices)
 * 2. replay_range terminates (bounded iteration over log operations)
 * 3. query_at_epoch_with_replay terminates (composition)
 *
 * Status: RED - Unproven termination (TDD Phase 1)
 */

newtype Epoch = x: nat

datatype LogOperation =
    | NodeWrite(node_id: nat, epoch: Epoch)
    | EdgeWrite(src_id: nat, dst_id: nat, epoch: Epoch)
    | NodeDelete(node_id: nat, epoch: Epoch)
    | EdgeDelete(src_id: nat, dst_id: nat, epoch: Epoch)

function method GetEpoch(op: LogOperation): Epoch
{
    match op
        case NodeWrite(_, e) => e
        case EdgeWrite(_, _, e) => e
        case NodeDelete(_, e) => e
        case EdgeDelete(_, _, e) => e
}

// Temporal slice
class TemporalSlice
{
    var start_epoch: Epoch;
    var end_epoch: Epoch;
    var node_count: nat;

    ghost predicate Valid()
        reads this
    {
        start_epoch <= end_epoch
    }

    predicate ContainsEpoch(e: Epoch)
        reads this
    {
        start_epoch <= e < end_epoch
    }

    constructor(s_epoch: Epoch, e_epoch: Epoch)
        requires s_epoch <= e_epoch
        ensures start_epoch == s_epoch
        ensures end_epoch == e_epoch
        ensures Valid()
    {
        start_epoch := s_epoch;
        end_epoch := e_epoch;
        node_count := 0;
    }
}

// Roll-forward log
class RollForwardLog
{
    var start_epoch: Epoch;
    var end_epoch: Epoch;
    var operations: seq<LogOperation>;

    ghost predicate Valid()
        reads this
    {
        start_epoch <= end_epoch &&
        forall i :: 0 <= i < |operations| ==>
            start_epoch <= GetEpoch(operations[i]) <= end_epoch
    }

    constructor(s_epoch: Epoch)
        ensures start_epoch == s_epoch
        ensures end_epoch == s_epoch
        ensures operations == []
        ensures Valid()
    {
        start_epoch := s_epoch;
        end_epoch := s_epoch;
        operations := [];
    }
}

// Slice manager
class SliceManager
{
    var slices: seq<TemporalSlice>;
    var logs: seq<RollForwardLog>;

    ghost predicate Valid()
        reads this, slices, logs
    {
        // All slices are valid
        (forall s :: s in slices ==> s.Valid()) &&
        // All logs are valid
        (forall l :: l in logs ==> l.Valid()) &&
        // Slices are sorted by start_epoch
        (forall i, j :: 0 <= i < j < |slices| ==>
            slices[i].start_epoch < slices[j].start_epoch)
    }

    constructor()
        ensures slices == []
        ensures logs == []
        ensures Valid()
    {
        slices := [];
        logs := [];
    }

    // METHOD 1: Find nearest slice (TERMINATION UNPROVEN - RED)
    method FindNearestSlice(target_epoch: Epoch) returns (result: TemporalSlice?)
        requires Valid()
        ensures result == null || result in slices
        ensures result != null ==> result.start_epoch <= target_epoch
        // TERMINATION: Must terminate for any finite slice collection
        decreases |slices|
    {
        if |slices| == 0 {
            return null;
        }

        var best: TemporalSlice? := null;
        var best_epoch: Epoch := 0;
        var i := 0;

        // Linear search for slice with largest start_epoch <= target_epoch
        while i < |slices|
            invariant 0 <= i <= |slices|
            invariant best == null || best in slices
            invariant best != null ==> best.start_epoch <= target_epoch
            // TERMINATION: Loop variable increases, bounded by |slices|
            decreases |slices| - i
        {
            var slice := slices[i];

            if slice.start_epoch <= target_epoch {
                if best == null || slice.start_epoch > best_epoch {
                    best := slice;
                    best_epoch := slice.start_epoch;
                }
            }

            i := i + 1;
            // TODO: Prove termination decreases metric (currently unproven - RED)
        }

        return best;
    }

    // METHOD 2: Find logs for replay (TERMINATION UNPROVEN - RED)
    method FindLogsForReplay(slice_end: Epoch, target_epoch: Epoch)
        returns (result: seq<RollForwardLog>)
        requires Valid()
        requires slice_end <= target_epoch
        ensures forall log :: log in result ==> log in logs
        // TERMINATION: Must terminate for any finite log collection
        decreases |logs|
    {
        result := [];
        var i := 0;

        while i < |logs|
            invariant 0 <= i <= |logs|
            invariant forall log :: log in result ==> log in logs
            // TERMINATION: Loop variable increases, bounded by |logs|
            decreases |logs| - i
        {
            var log := logs[i];

            // Check if log overlaps with [slice_end, target_epoch)
            if log.start_epoch < target_epoch && log.end_epoch >= slice_end {
                result := result + [log];
            }

            i := i + 1;
            // TODO: Prove termination decreases metric (currently unproven - RED)
        }
    }

    // METHOD 3: Query at epoch with replay (TERMINATION UNPROVEN - RED)
    // This is the main time-travel query method
    method QueryAtEpochWithReplay(target_epoch: Epoch)
        returns (success: bool, slice: TemporalSlice?, replay_logs: seq<RollForwardLog>)
        requires Valid()
        ensures success ==> slice != null
        ensures success ==> slice in slices
        ensures success ==> forall log :: log in replay_logs ==> log in logs
        // TERMINATION: Composition of terminating methods
        decreases |slices| + |logs|
    {
        // Step 1: Find nearest slice (terminates with |slices|)
        slice := FindNearestSlice(target_epoch);

        if slice == null {
            return false, null, [];
        }

        // Step 2: Find logs to replay (terminates with |logs|)
        replay_logs := FindLogsForReplay(slice.end_epoch, target_epoch);

        return true, slice, replay_logs;
        // TODO: Prove composition terminates (currently unproven - RED)
    }
}

// LEMMA 1: Linear search terminates (UNPROVEN - RED)
lemma {:verify false} LinearSearchTerminates(n: nat)
    ensures exists i :: i >= n
{
    // TODO: Provide actual proof
    // Status: RED - Lemma marked with {:verify false}
}

// LEMMA 2: Filtering terminates (UNPROVEN - RED)
lemma {:verify false} FilteringTerminates(n: nat)
    ensures exists i :: i >= n
{
    // TODO: Provide actual proof
    // Status: RED - Lemma marked with {:verify false}
}

// LEMMA 3: Composition of terminating functions terminates (UNPROVEN - RED)
lemma {:verify false} CompositionTerminates(n1: nat, n2: nat)
    ensures exists i :: i >= n1 + n2
{
    // TODO: Provide actual proof
    // Status: RED - Lemma marked with {:verify false}
}

// TEST 1: Find nearest slice terminates on empty collection (UNPROVEN - RED)
method {:verify false} TestFindNearestSliceEmpty()
{
    var manager := new SliceManager();
    var result := manager.FindNearestSlice(100);

    assert result == null;  // Should hold - RED
    // Verification will time out or fail without termination proof
}

// TEST 2: Find nearest slice terminates on non-empty collection (UNPROVEN - RED)
method {:verify false} TestFindNearestSliceNonEmpty()
{
    var manager := new SliceManager();
    var slice1 := new TemporalSlice(0, 100);
    var slice2 := new TemporalSlice(100, 200);

    manager.slices := [slice1, slice2];

    var result := manager.FindNearestSlice(150);

    assert result != null;  // Should hold - RED
    assert result == slice2;  // Should hold - RED
    // Verification will time out or fail without termination proof
}

// TEST 3: Query at epoch terminates (UNPROVEN - RED)
method {:verify false} TestQueryAtEpochTerminates()
{
    var manager := new SliceManager();
    var slice := new TemporalSlice(0, 100);
    var log := new RollForwardLog(100);

    manager.slices := [slice];
    manager.logs := [log];

    var success, result_slice, replay_logs := manager.QueryAtEpochWithReplay(150);

    assert success;  // Should hold - RED
    assert result_slice == slice;  // Should hold - RED
    // Verification will time out or fail without termination proof
}

// TEST 4: Large collection terminates (STRESS TEST - UNPROVEN - RED)
method {:verify false} TestLargeCollectionTerminates()
{
    var manager := new SliceManager();

    // Create 1000 slices
    var i := 0;
    while i < 1000
        decreases 1000 - i
    {
        var slice := new TemporalSlice(i * 100, (i + 1) * 100);
        manager.slices := manager.slices + [slice];
        i := i + 1;
    }

    // Query should still terminate
    var result := manager.FindNearestSlice(50000);

    // Should find slice covering epoch 50000
    assert result != null;  // Should hold - RED
    // Verification will time out or fail without termination proof
}

/*
 * Status: All methods have decreases clauses but no actual termination proofs
 * All lemmas marked {:verify false}
 * Verification will FAIL or TIMEOUT (RED phase)
 * Next: GREEN phase - provide actual termination proofs and enable verification
 */
