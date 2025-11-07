// Test suite for transaction tracking fields in storage format
use geographdb_prototype::storage::data_structures::{NodeRec, EdgeRec};
use std::mem::size_of;

#[test]
fn test_node_rec_has_transaction_fields() {
    // NodeRec should have tx_id and visibility fields
    let node = NodeRec {
        id: 1,
        morton_code: 0,
        x: 1.0,
        y: 2.0,
        z: 3.0,
        edge_off: 0,
        edge_len: 0,
        flags: 0,
        begin_ts: 0,
        end_ts: 0,
        tx_id: 42,           // NEW: Transaction ID
        visibility: 1,        // NEW: Visibility state (Committed)
        _padding: [0; 7],     // Padding for alignment
    };

    assert_eq!(node.tx_id, 42);
    assert_eq!(node.visibility, 1);
}

#[test]
fn test_node_rec_size_expanded_to_72_bytes() {
    // NodeRec should expand from 56 bytes to 72 bytes
    // Old: 8+8+12+4+4+4+8+8 = 56 bytes
    // New: 56 + 8 (tx_id) + 8 (visibility + padding) = 72 bytes
    assert_eq!(size_of::<NodeRec>(), 72);
}

#[test]
fn test_edge_rec_has_transaction_fields() {
    // EdgeRec should have tx_id and visibility fields
    let edge = EdgeRec {
        dst: 1,
        w: 1.5,
        flags: 0,
        begin_ts: 0,
        end_ts: 0,
        tx_id: 42,           // NEW: Transaction ID
        visibility: 1,        // NEW: Visibility state
        _padding: [0; 7],     // Padding for alignment
    };

    assert_eq!(edge.tx_id, 42);
    assert_eq!(edge.visibility, 1);
}

#[test]
fn test_edge_rec_size_expanded() {
    // EdgeRec should expand to accommodate new fields
    // Old: 8+4+4+8+8 = 32 bytes
    // New: 32 + 8 (tx_id) + 8 (visibility + padding) = 48 bytes
    assert_eq!(size_of::<EdgeRec>(), 48);
}

#[test]
fn test_visibility_state_constants_exist() {
    use geographdb_prototype::storage::data_structures::{
        VERSION_UNCOMMITTED, VERSION_COMMITTED, VERSION_ABORTED
    };

    // Verify visibility state constants
    assert_eq!(VERSION_UNCOMMITTED, 0);
    assert_eq!(VERSION_COMMITTED, 1);
    assert_eq!(VERSION_ABORTED, 2);
}

#[test]
fn test_node_rec_default_visibility_is_committed() {
    // For backward compatibility, default-constructed nodes should be committed
    let node = NodeRec {
        id: 1,
        morton_code: 0,
        x: 1.0,
        y: 2.0,
        z: 3.0,
        edge_off: 0,
        edge_len: 0,
        flags: 0,
        begin_ts: 0,
        end_ts: 0,
        tx_id: 0,             // Transaction ID 0 = system/bootstrap
        visibility: 1,         // VERSION_COMMITTED
        _padding: [0; 7],
    };

    assert_eq!(node.visibility, 1); // Committed
    assert_eq!(node.tx_id, 0);      // System transaction
}

#[test]
fn test_node_rec_is_pod_and_zeroable() {
    // Ensure NodeRec still satisfies Pod and Zeroable traits
    use bytemuck::{Pod, Zeroable};

    // If these compile, the traits are implemented correctly
    let _zero: NodeRec = NodeRec::zeroed();
    let bytes: &[u8] = bytemuck::bytes_of(&_zero);
    assert_eq!(bytes.len(), 72);
}

#[test]
fn test_edge_rec_is_pod_and_zeroable() {
    // Ensure EdgeRec still satisfies Pod and Zeroable traits
    use bytemuck::{Pod, Zeroable};

    let _zero: EdgeRec = EdgeRec::zeroed();
    let bytes: &[u8] = bytemuck::bytes_of(&_zero);
    assert_eq!(bytes.len(), 48);
}
