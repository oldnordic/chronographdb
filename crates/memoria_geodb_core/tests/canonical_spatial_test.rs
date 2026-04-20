//! Cross-crate integration test proving memoria_geodb_core uses canonical spatial types
//!
//! This test verifies that:
//! 1. memoria_geodb_core re-exports spatial types from memoria_spatial_core
//! 2. NodePoint is the canonical definition from memoria_spatial_core
//! 3. No duplicate definitions exist between crates
//! 4. Types work together without conversion

use memoria_geodb_core::{
    ChunkConfig, ChunkId, ChunkIndex, ChunkNodeData, ChunkPhysicalLayout, NodeHotData, NodePoint,
};

/// Test that NodePoint has the expected fields and derives
#[test]
fn test_nodepoint_is_canonical() {
    // Use the constructor-like pattern (struct literal)
    let point = NodePoint {
        id: 1,
        x: 1.0,
        y: 2.0,
        z: 3.0,
    };
    assert_eq!(point.id, 1);
    assert_eq!(point.x, 1.0);
    assert_eq!(point.y, 2.0);
    assert_eq!(point.z, 3.0);

    // Verify it derives Serialize (from memoria_spatial_core)
    // This would fail to compile if NodePoint didn't have serde::Serialize
    fn check_serialize<T: serde::Serialize>(_: T) {}
    check_serialize(point);
}

/// Test that spatial types work together without conversion
#[test]
fn test_spatial_types_integration() {
    let nodes = vec![
        NodePoint {
            id: 1,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        NodePoint {
            id: 2,
            x: 50.0,
            y: 50.0,
            z: 50.0,
        },
        NodePoint {
            id: 3,
            x: 100.0,
            y: 100.0,
            z: 100.0,
        },
    ];

    let config = ChunkConfig::default();
    let index = ChunkIndex::from_nodes(&nodes, config);

    // Should have at least one chunk
    assert!(index.len() > 0);

    // Build physical layout from the index
    let _layout = ChunkPhysicalLayout::from_chunk_index(&index);

    // Build node data from the same nodes
    let _node_data = ChunkNodeData::from_nodes(&nodes, |_| 0, config);
}

/// Test that all spatial types come from the same source
/// This ensures no accidental duplication via different import paths
#[test]
fn test_spatial_types_are_from_canonical_crate() {
    // These should all compile using types from memoria_geodb_core's re-exports
    // which ultimately come from memoria_spatial_core

    fn takes_node_point(_: NodePoint) {}
    fn takes_chunk_id(_: ChunkId) {}
    fn takes_chunk_index(_: ChunkIndex) {}
    fn takes_chunk_config(_: ChunkConfig) {}
    fn takes_chunk_node_data(_: ChunkNodeData) {}
    fn takes_chunk_physical(_: ChunkPhysicalLayout) {}
    fn takes_node_hot_data(_: NodeHotData) {}

    let point = NodePoint {
        id: 1,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    takes_node_point(point);

    let chunk = ChunkId::new(0, 0, 0);
    takes_chunk_id(chunk);

    let config = ChunkConfig::default();
    takes_chunk_config(config);

    let nodes = vec![point];
    let index = ChunkIndex::from_nodes(&nodes, config);
    takes_chunk_index(index.clone());

    let layout = ChunkPhysicalLayout::from_chunk_index(&index);
    takes_chunk_physical(layout);

    let data = ChunkNodeData::from_nodes(&nodes, |_| 0, config);
    takes_chunk_node_data(data);

    let hot = NodeHotData::new(1, 0.0, 0.0, 0.0, 0);
    takes_node_hot_data(hot);
}

/// Regression test: ensure only one NodePoint definition exists
/// This test documents the expected state after canonicalization
#[test]
fn test_nodepoint_type_identity() {
    // TypeId should be the same regardless of how we access NodePoint
    use std::any::TypeId;

    // From memoria_geodb_core re-export (which comes from memoria_spatial_core)
    type NpFromGeodb = NodePoint;

    // Directly from memoria_spatial_core
    type NpFromSpatial = memoria_spatial_core::NodePoint;

    assert_eq!(
        TypeId::of::<NpFromGeodb>(),
        TypeId::of::<NpFromSpatial>(),
        "NodePoint from memoria_geodb_core and memoria_spatial_core should be the same type"
    );
}

/// Test that spatial re-export module contains all expected types
#[test]
fn test_spatial_module_reexports() {
    // Access through the spatial module
    let point: memoria_geodb_core::spatial::NodePoint = NodePoint {
        id: 1,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    let _chunk: memoria_geodb_core::spatial::ChunkId =
        memoria_geodb_core::spatial::ChunkId::new(0, 0, 0);
    let _config: memoria_geodb_core::spatial::ChunkConfig =
        memoria_geodb_core::spatial::ChunkConfig::default();

    // Just need to compile - if this compiles, the re-exports are correct
    drop(point);
}

/// Test that ChunkId::new works and produces the expected values
#[test]
fn test_chunk_id_basic() {
    let chunk = ChunkId::new(1, 2, 3);
    assert_eq!(chunk.x, 1);
    assert_eq!(chunk.y, 2);
    assert_eq!(chunk.z, 3);
}

/// Test that ChunkConfig::default produces 64.0 chunk size (the canonical 64-block)
#[test]
fn test_chunk_config_default_is_64() {
    let config = ChunkConfig::default();
    // The default chunk size should be 64.0
    // This is the "64-block" canonical size
    assert_eq!(config.chunk_size, 64.0);
}
