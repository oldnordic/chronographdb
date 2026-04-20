//! Property-based tests for LSTS (Log-Structured Temporal Slices)
//! Tests invariants for temporal data management and log operations

use geographdb_prototype::acceleration::lsts_mvcc::{LogOperation, TemporalSlice};
use geographdb_prototype::concurrency::epoch::Epoch;
use geographdb_prototype::spatial::octree::BoundingBox;
use geographdb_prototype::storage::data_structures::{EdgeRec, NodeRec};
use glam::Vec3;
use proptest::prelude::*;

/// Strategy for generating epochs (monotonically increasing)
fn epoch_strategy() -> impl Strategy<Value = u64> {
    1u64..100000
}

/// Strategy for generating a valid NodeRec
fn node_rec_strategy() -> impl Strategy<Value = NodeRec> {
    (
        1u64..10000,      // id
        -100.0f32..100.0, // x
        -100.0f32..100.0, // y
        -100.0f32..100.0, // z
        0u32..1000,       // edge_off (u32)
        0u32..100,        // edge_len
        0u64..1000000,    // morton_code
        epoch_strategy(), // begin_ts
    )
        .prop_map(|(id, x, y, z, edge_off, edge_len, morton_code, begin_ts)| {
            NodeRec {
                id,
                morton_code,
                x,
                y,
                z,
                edge_off,
                edge_len,
                flags: 0,
                begin_ts,
                end_ts: u64::MAX,
                tx_id: 0,
                visibility: 1, // COMMITTED
                _padding: [0u8; 7],
            }
        })
}

/// Strategy for generating a valid EdgeRec
fn edge_rec_strategy() -> impl Strategy<Value = EdgeRec> {
    (
        1u64..10000,      // dst
        0.1f32..10.0,     // weight
        epoch_strategy(), // begin_ts
    )
        .prop_map(|(dst, w, begin_ts)| {
            EdgeRec {
                dst,
                w,
                flags: 0,
                begin_ts,
                end_ts: u64::MAX,
                tx_id: 0,
                visibility: 1, // COMMITTED
                _padding: [0u8; 7],
            }
        })
}

/// Strategy for generating LogOperation::NodeWrite
fn node_write_op_strategy() -> impl Strategy<Value = LogOperation> {
    (
        1u64..10000,         // node_id
        node_rec_strategy(), // node
        epoch_strategy(),    // epoch
        1u64..1000,          // tx_id
    )
        .prop_map(|(node_id, node, epoch_val, tx_id)| {
            LogOperation::NodeWrite {
                node_id,
                node,
                epoch: Epoch::new(epoch_val),
                tx_id,
                visibility: 1, // COMMITTED
            }
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    // ==========================================================================
    // TemporalSlice Properties
    // ==========================================================================

    /// INVARIANT 1: Temporal slice contains_epoch is consistent
    #[test]
    fn test_slice_epoch_containment(
        start in 1u64..10000,
        range in 1u64..1000,
        test_epoch in 1u64..15000
    ) {
        let end = start.saturating_add(range);
        let bounds = BoundingBox {
            min: Vec3::new(-1000.0, -1000.0, -1000.0),
            max: Vec3::new(1000.0, 1000.0, 1000.0),
        };
        let slice = TemporalSlice::new(Epoch::new(start), Epoch::new(end), bounds);

        let contains = slice.contains_epoch(Epoch::new(test_epoch));
        let expected = test_epoch >= start && test_epoch < end;

        prop_assert_eq!(
            contains, expected,
            "Slice [{}, {}) contains_epoch({}) = {}, expected {}",
            start, end, test_epoch, contains, expected
        );
    }

    /// INVARIANT 2: Temporal slice epoch_range returns correct bounds
    #[test]
    fn test_slice_epoch_range_consistency(
        start in 1u64..10000,
        range in 1u64..1000
    ) {
        let end = start.saturating_add(range);
        let bounds = BoundingBox {
            min: Vec3::new(-1000.0, -1000.0, -1000.0),
            max: Vec3::new(1000.0, 1000.0, 1000.0),
        };
        let slice = TemporalSlice::new(Epoch::new(start), Epoch::new(end), bounds);

        let (returned_start, returned_end) = slice.epoch_range();

        prop_assert_eq!(
            returned_start.as_u64(),
            start,
            "Start epoch mismatch"
        );
        prop_assert_eq!(
            returned_end.as_u64(),
            end,
            "End epoch mismatch"
        );
    }

    /// INVARIANT 3: Adding nodes increases item_count and size_bytes
    #[test]
    fn test_slice_node_addition_metrics(
        start in 1u64..10000,
        nodes in prop::collection::vec(node_rec_strategy(), 1..20)
    ) {
        let bounds = BoundingBox {
            min: Vec3::new(-1000.0, -1000.0, -1000.0),
            max: Vec3::new(1000.0, 1000.0, 1000.0),
        };
        let slice = TemporalSlice::new(Epoch::new(start), Epoch::new(start + 1000), bounds);

        let initial_count = slice.item_count();
        let initial_size = slice.size_bytes();

        for node in &nodes {
            let _ = slice.add_node(node.clone());
        }

        prop_assert!(
            slice.item_count() > initial_count,
            "Item count must increase after adding nodes"
        );
        prop_assert!(
            slice.size_bytes() > initial_size,
            "Size bytes must increase after adding nodes"
        );
    }

    /// INVARIANT 4: Node retrieval consistency
    #[test]
    fn test_slice_node_retrieval_consistency(
        start in 1u64..10000,
        node in node_rec_strategy()
    ) {
        let bounds = BoundingBox {
            min: Vec3::new(-1000.0, -1000.0, -1000.0),
            max: Vec3::new(1000.0, 1000.0, 1000.0),
        };
        let slice = TemporalSlice::new(Epoch::new(start), Epoch::new(start + 1000), bounds);

        let _ = slice.add_node(node.clone());

        let retrieved = slice.get_node(node.id);

        prop_assert!(
            retrieved.is_some(),
            "Added node {} should be retrievable",
            node.id
        );

        let retrieved_node = retrieved.unwrap();
        prop_assert_eq!(
            retrieved_node.id,
            node.id,
            "Retrieved node ID should match"
        );
        prop_assert_eq!(
            retrieved_node.x,
            node.x,
            "Retrieved node X should match"
        );
        prop_assert_eq!(
            retrieved_node.y,
            node.y,
            "Retrieved node Y should match"
        );
        prop_assert_eq!(
            retrieved_node.z,
            node.z,
            "Retrieved node Z should match"
        );
    }

    /// INVARIANT 5: Spatial query returns nodes within radius
    #[test]
    fn test_slice_spatial_query_bounds(
        start in 1u64..10000,
        node in node_rec_strategy(),
        query_radius in 1.0f32..100.0
    ) {
        let bounds = BoundingBox {
            min: Vec3::new(-1000.0, -1000.0, -1000.0),
            max: Vec3::new(1000.0, 1000.0, 1000.0),
        };
        let slice = TemporalSlice::new(Epoch::new(start), Epoch::new(start + 1000), bounds);

        let _ = slice.add_node(node.clone());

        // Query at the exact node position should return the node
        let center = Vec3::new(node.x, node.y, node.z);
        let results = slice.query_sphere(center, query_radius);

        prop_assert!(
            results.contains(&node.id),
            "Node {} at ({}, {}, {}) should be found by query at same position with radius {}",
            node.id, node.x, node.y, node.z, query_radius
        );
    }

    /// INVARIANT 6: LogOperation epoch extraction is consistent
    #[test]
    fn test_log_operation_epoch_consistency(op in node_write_op_strategy()) {
        let epoch = op.epoch();
        // Epoch should be a valid positive value
        prop_assert!(
            epoch.as_u64() > 0,
            "LogOperation epoch should be positive"
        );
    }

    /// INVARIANT 7: Edge addition to slice is consistent
    #[test]
    fn test_slice_edge_addition(
        start in 1u64..10000,
        src_id in 1u64..1000,
        dst_id in 1u64..1000,
        edge in edge_rec_strategy()
    ) {
        let bounds = BoundingBox {
            min: Vec3::new(-1000.0, -1000.0, -1000.0),
            max: Vec3::new(1000.0, 1000.0, 1000.0),
        };
        let slice = TemporalSlice::new(Epoch::new(start), Epoch::new(start + 1000), bounds);

        let initial_count = slice.item_count();
        let _ = slice.add_edge(src_id, dst_id, edge.clone());

        prop_assert_eq!(
            slice.item_count(),
            initial_count + 1,
            "Item count should increase by 1 after adding edge"
        );

        let retrieved = slice.get_edge(src_id, dst_id);
        prop_assert!(
            retrieved.is_some(),
            "Added edge should be retrievable"
        );

        let retrieved_edge = retrieved.unwrap();
        prop_assert_eq!(
            retrieved_edge.dst,
            edge.dst,
            "Retrieved edge dst should match"
        );
    }

    /// INVARIANT 8: Epoch ordering property
    #[test]
    fn test_epoch_ordering(
        epochs in prop::collection::vec(1u64..10000, 2..50)
    ) {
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

/// Non-proptest unit tests
#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn test_temporal_slice_creation() {
        let bounds = BoundingBox {
            min: Vec3::new(-100.0, -100.0, -100.0),
            max: Vec3::new(100.0, 100.0, 100.0),
        };
        let slice = TemporalSlice::new(Epoch::new(1), Epoch::new(100), bounds);
        assert_eq!(slice.item_count(), 0, "New slice should be empty");
        assert_eq!(slice.size_bytes(), 0, "New slice should have zero size");
    }

    #[test]
    fn test_slice_non_existent_node() {
        let bounds = BoundingBox {
            min: Vec3::new(-100.0, -100.0, -100.0),
            max: Vec3::new(100.0, 100.0, 100.0),
        };
        let slice = TemporalSlice::new(Epoch::new(1), Epoch::new(100), bounds);
        assert!(
            slice.get_node(999).is_none(),
            "Non-existent node should return None"
        );
    }

    #[test]
    fn test_log_operation_epoch_extraction() {
        let node = NodeRec {
            id: 1,
            morton_code: 0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 100,
            end_ts: u64::MAX,
            tx_id: 0,
            visibility: 1,
            _padding: [0u8; 7],
        };

        let op = LogOperation::NodeWrite {
            node_id: 1,
            node: node.clone(),
            epoch: Epoch::new(42),
            tx_id: 1,
            visibility: 1,
        };

        assert_eq!(
            op.epoch().as_u64(),
            42,
            "Operation epoch should be extractable"
        );
    }

    #[test]
    fn test_slice_boundary_epoch_containment() {
        let bounds = BoundingBox {
            min: Vec3::new(-100.0, -100.0, -100.0),
            max: Vec3::new(100.0, 100.0, 100.0),
        };
        let slice = TemporalSlice::new(Epoch::new(10), Epoch::new(20), bounds);

        // Test boundaries
        assert!(
            slice.contains_epoch(Epoch::new(10)),
            "Start epoch should be contained"
        );
        assert!(
            slice.contains_epoch(Epoch::new(19)),
            "Last valid epoch should be contained"
        );
        assert!(
            !slice.contains_epoch(Epoch::new(20)),
            "End epoch should NOT be contained (exclusive)"
        );
        assert!(
            !slice.contains_epoch(Epoch::new(9)),
            "Epoch before start should NOT be contained"
        );
    }
}
