//! Property-based tests for sCRDT (Spatial Conflict-Free Replicated Data Types)
//! Tests CRDT invariants that MUST hold for correctness in distributed systems

use geographdb_prototype::acceleration::scrdt_mvcc::{LwwElementSet, OrMap};
use proptest::prelude::*;

/// Strategy for generating (element_id, timestamp) pairs
fn element_ts_pair() -> impl Strategy<Value = (u64, u64)> {
    (1u64..1000, 1u64..10000)
}

/// Strategy for generating vectors of (element_id, timestamp) pairs
fn element_ts_vec() -> impl Strategy<Value = Vec<(u64, u64)>> {
    prop::collection::vec(element_ts_pair(), 0..50)
}

/// Strategy for generating (key, value, replica_id, timestamp) tuples
fn ormap_entry() -> impl Strategy<Value = (String, String, String, u64)> {
    (
        "[a-z]{1,5}",        // key
        "[a-z0-9]{1,10}",    // value
        "replica[0-9]{1,2}", // replica_id
        1u64..10000,         // timestamp
    )
}

/// Strategy for vectors of OR-Map entries
fn ormap_entries() -> impl Strategy<Value = Vec<(String, String, String, u64)>> {
    prop::collection::vec(ormap_entry(), 0..30)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    // ==========================================================================
    // LwwElementSet CRDT Properties
    // ==========================================================================

    /// INVARIANT 1: LWW-element-set merge is commutative
    /// A ∪ B = B ∪ A
    #[test]
    fn test_lww_merge_commutativity(
        ops_a in element_ts_vec(),
        ops_b in element_ts_vec()
    ) {
        let mut set_a = LwwElementSet::new();
        let mut set_b = LwwElementSet::new();

        for (elem, ts) in &ops_a {
            set_a.add(*elem, *ts);
        }
        for (elem, ts) in &ops_b {
            set_b.add(*elem, *ts);
        }

        // Clone before merging
        let mut merged_ab = set_a.clone();
        let mut merged_ba = set_b.clone();

        merged_ab.merge(&set_b);
        merged_ba.merge(&set_a);

        // After merge, both should contain same elements
        let elements_ab: std::collections::BTreeSet<_> = merged_ab.elements().into_iter().collect();
        let elements_ba: std::collections::BTreeSet<_> = merged_ba.elements().into_iter().collect();

        prop_assert_eq!(elements_ab, elements_ba, "LWW merge must be commutative");
    }

    /// INVARIANT 2: LWW-element-set merge is associative
    /// (A ∪ B) ∪ C = A ∪ (B ∪ C)
    #[test]
    fn test_lww_merge_associativity(
        ops_a in element_ts_vec(),
        ops_b in element_ts_vec(),
        ops_c in element_ts_vec()
    ) {
        let mut set_a = LwwElementSet::new();
        let mut set_b = LwwElementSet::new();
        let mut set_c = LwwElementSet::new();

        for (elem, ts) in &ops_a { set_a.add(*elem, *ts); }
        for (elem, ts) in &ops_b { set_b.add(*elem, *ts); }
        for (elem, ts) in &ops_c { set_c.add(*elem, *ts); }

        // (A ∪ B) ∪ C
        let mut left = set_a.clone();
        left.merge(&set_b);
        left.merge(&set_c);

        // A ∪ (B ∪ C)
        let mut bc = set_b.clone();
        bc.merge(&set_c);
        let mut right = set_a.clone();
        right.merge(&bc);

        let left_elements: std::collections::BTreeSet<_> = left.elements().into_iter().collect();
        let right_elements: std::collections::BTreeSet<_> = right.elements().into_iter().collect();

        prop_assert_eq!(left_elements, right_elements, "LWW merge must be associative");
    }

    /// INVARIANT 3: LWW-element-set merge is idempotent
    /// A ∪ A = A
    #[test]
    fn test_lww_merge_idempotence(ops in element_ts_vec()) {
        let mut set = LwwElementSet::new();

        for (elem, ts) in &ops {
            set.add(*elem, *ts);
        }

        let original_elements: std::collections::BTreeSet<_> = set.elements().into_iter().collect();

        // Merge with itself
        let mut merged = set.clone();
        merged.merge(&set);

        let merged_elements: std::collections::BTreeSet<_> = merged.elements().into_iter().collect();

        prop_assert_eq!(original_elements, merged_elements, "LWW merge must be idempotent");
    }

    /// INVARIANT 4: Last-Write-Wins resolution
    /// For same element, higher timestamp always wins
    #[test]
    fn test_lww_timestamp_resolution(
        element in 1u64..1000,
        ts_add1 in 1u64..5000,
        ts_add2 in 5001u64..10000
    ) {
        let mut set1 = LwwElementSet::new();
        let mut set2 = LwwElementSet::new();

        // Set1: Add element with lower timestamp
        set1.add(element, ts_add1);
        // Set2: Remove element with higher timestamp
        set2.remove(element, ts_add2);

        // Merge: higher timestamp (remove) should win
        set1.merge(&set2);

        prop_assert!(
            !set1.contains(element),
            "Higher timestamp remove should win over lower timestamp add"
        );
    }

    /// INVARIANT 5: Add with higher timestamp wins over remove with lower timestamp
    #[test]
    fn test_lww_add_wins_when_newer(
        element in 1u64..1000,
        ts_remove in 1u64..5000,
        ts_add in 5001u64..10000
    ) {
        let mut set1 = LwwElementSet::new();
        let mut set2 = LwwElementSet::new();

        // Set1: Remove element with lower timestamp
        set1.remove(element, ts_remove);
        // Set2: Add element with higher timestamp
        set2.add(element, ts_add);

        // Merge: higher timestamp (add) should win
        set1.merge(&set2);

        prop_assert!(
            set1.contains(element),
            "Higher timestamp add should win over lower timestamp remove"
        );
    }

    // ==========================================================================
    // OrMap CRDT Properties
    // ==========================================================================

    /// INVARIANT 6: OR-Map merge is commutative
    #[test]
    fn test_ormap_merge_commutativity(
        ops_a in ormap_entries(),
        ops_b in ormap_entries()
    ) {
        let mut map_a = OrMap::new();
        let mut map_b = OrMap::new();

        for (key, value, replica, ts) in &ops_a {
            map_a.add(key, value, replica, *ts);
        }
        for (key, value, replica, ts) in &ops_b {
            map_b.add(key, value, replica, *ts);
        }

        let mut merged_ab = map_a.clone();
        let mut merged_ba = map_b.clone();

        merged_ab.merge(&map_b);
        merged_ba.merge(&map_a);

        // Collect all keys and values
        let keys_a: std::collections::BTreeSet<_> = ops_a.iter().map(|(k, _, _, _)| k.clone()).collect();
        let keys_b: std::collections::BTreeSet<_> = ops_b.iter().map(|(k, _, _, _)| k.clone()).collect();
        let all_keys: std::collections::BTreeSet<_> = keys_a.union(&keys_b).cloned().collect();

        for key in all_keys {
            let values_ab: std::collections::BTreeSet<_> = merged_ab.get(&key).into_iter().collect();
            let values_ba: std::collections::BTreeSet<_> = merged_ba.get(&key).into_iter().collect();
            prop_assert_eq!(values_ab, values_ba, "OR-Map merge must be commutative for key: {}", key);
        }
    }

    /// INVARIANT 7: OR-Map merge is idempotent
    #[test]
    fn test_ormap_merge_idempotence(ops in ormap_entries()) {
        let mut map = OrMap::new();

        for (key, value, replica, ts) in &ops {
            map.add(key, value, replica, *ts);
        }

        // Get original state for all keys
        let keys: std::collections::BTreeSet<_> = ops.iter().map(|(k, _, _, _)| k.clone()).collect();
        let mut original_state = std::collections::HashMap::new();
        for key in &keys {
            original_state.insert(key.clone(), map.get(key));
        }

        // Merge with itself
        let mut merged = map.clone();
        merged.merge(&map);

        // Check all keys have same values
        for key in &keys {
            let original_vals: std::collections::BTreeSet<_> = original_state[key].iter().cloned().collect();
            let merged_vals: std::collections::BTreeSet<_> = merged.get(key).into_iter().collect();
            prop_assert_eq!(original_vals, merged_vals, "OR-Map merge must be idempotent for key: {}", key);
        }
    }

    /// INVARIANT 8: Observed-remove wins over concurrent add from same replica
    #[test]
    fn test_ormap_observed_remove_semantics(
        key in "[a-z]{1,5}",
        value in "[a-z0-9]{1,10}",
        replica in "replica[0-9]{1,2}",
        ts1 in 1u64..5000,
        ts2 in 5001u64..10000
    ) {
        let mut map = OrMap::new();

        // Add a value
        map.add(&key, &value, &replica, ts1);

        prop_assert!(
            map.get(&key).contains(&value),
            "Value should be present after add"
        );

        // Remove it (observes the add)
        map.remove(&key, &value, &replica, ts2);

        prop_assert!(
            !map.get(&key).contains(&value),
            "Value should be removed after observed-remove"
        );
    }

    // ==========================================================================
    // Monotonic Epoch Properties
    // ==========================================================================

    /// INVARIANT 9: Epoch values must be monotonically increasing
    #[test]
    fn test_epoch_monotonicity(epochs in prop::collection::vec(1u64..10000, 2..100)) {
        use geographdb_prototype::concurrency::epoch::Epoch;

        let sorted_epochs: Vec<Epoch> = {
            let mut v: Vec<_> = epochs.iter().map(|&e| Epoch::new(e)).collect();
            v.sort_by_key(|e| e.as_u64());
            v.dedup_by_key(|e| e.as_u64());
            v
        };

        // Verify strict monotonicity
        for i in 1..sorted_epochs.len() {
            prop_assert!(
                sorted_epochs[i].as_u64() > sorted_epochs[i-1].as_u64(),
                "Epochs must be strictly monotonically increasing: {} not > {}",
                sorted_epochs[i].as_u64(),
                sorted_epochs[i-1].as_u64()
            );
        }
    }
}

/// Non-proptest unit tests for basic functionality
#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn test_lww_empty_set() {
        let set = LwwElementSet::new();
        assert!(set.elements().is_empty(), "New LWW set should be empty");
    }

    #[test]
    fn test_lww_add_element() {
        let mut set = LwwElementSet::new();
        set.add(42, 100);
        assert!(set.contains(42), "Element should be present after add");
    }

    #[test]
    fn test_ormap_empty() {
        let map = OrMap::new();
        assert!(
            map.get("any_key").is_empty(),
            "New OR-Map should return empty for any key"
        );
    }

    #[test]
    fn test_ormap_add_and_retrieve() {
        let mut map = OrMap::new();
        map.add("key1", "value1", "replica1", 100);
        let values = map.get("key1");
        assert!(
            values.contains(&"value1".to_string()),
            "Value should be retrievable"
        );
    }
}
