use bytemuck::{Pod, Zeroable};

// A wrapper struct for spatial indexing, containing the node's ID and its 3D position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodePoint {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct NodeRec {
    pub id: u64,
    pub morton_code: u64, // Changed back to u64 for alignment
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub edge_off: u32,
    pub edge_len: u32,
    pub flags: u32,
    // MVCC fields for Tuple-MVCC
    pub begin_ts: u64,  // Transaction timestamp when this version was created
    pub end_ts: u64,    // Transaction timestamp when this version was superseded (0 = current)
    // Transaction tracking fields (Phase 1: WAL-MVCC Integration)
    pub tx_id: u64,         // Transaction ID that created this version (0 = system/bootstrap)
    pub visibility: u8,     // VERSION_UNCOMMITTED(0), VERSION_COMMITTED(1), VERSION_ABORTED(2)
    pub _padding: [u8; 7],  // Padding for 8-byte alignment (Pod trait requirement)
}
// Size: 72 bytes (was 56 bytes, increased by 16 bytes for transaction tracking)

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct EdgeRec {
    pub dst: u64,
    pub w: f32, // Semantic weight
    pub flags: u32,
    // MVCC fields for Tuple-MVCC
    pub begin_ts: u64,  // Transaction timestamp when this version was created
    pub end_ts: u64,    // Transaction timestamp when this version was superseded (0 = current)
    // Transaction tracking fields (Phase 1: WAL-MVCC Integration)
    pub tx_id: u64,         // Transaction ID that created this version (0 = system/bootstrap)
    pub visibility: u8,     // VERSION_UNCOMMITTED(0), VERSION_COMMITTED(1), VERSION_ABORTED(2)
    pub _padding: [u8; 7],  // Padding for 8-byte alignment (Pod trait requirement)
}
// Size: 48 bytes (was 32 bytes, increased by 16 bytes for transaction tracking)

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
#[allow(dead_code)]
pub struct OctreeNode {
    pub min_x: f32,
    pub min_y: f32,
    pub min_z: f32,
    pub max_x: f32,
    pub max_y: f32,
    pub max_z: f32,
    pub children_ptr: u64, // Pointer to children nodes or 0 if leaf
    pub data_ptr: u64,     // Pointer to data (e.g., NodeRec offsets)
    pub data_len: u32,     // Number of data items
    pub _padding: u32,     // For Pod compatibility
}

pub const WAL_ENTRY_NODE_CREATE: u8 = 1;
pub const WAL_ENTRY_EDGE_CREATE: u8 = 2;
pub const WAL_ENTRY_NODE_DELETE: u8 = 3;
pub const WAL_ENTRY_EDGE_DELETE: u8 = 4;
pub const WAL_ENTRY_PROPERTY_UPDATE: u8 = 5;
pub const WAL_ENTRY_BEGIN_TX: u8 = 6;
pub const WAL_ENTRY_COMMIT_TX: u8 = 7;
pub const WAL_ENTRY_ABORT_TX: u8 = 8;

pub const NODE_FLAG_TOMBSTONE: u32 = 0x1;
pub const EDGE_FLAG_TOMBSTONE: u32 = 0x1;

// Version visibility states for transaction tracking
pub const VERSION_UNCOMMITTED: u8 = 0;  // Created by active transaction, invisible to others
pub const VERSION_COMMITTED: u8 = 1;    // Committed, visible to snapshots >= commit_ts
pub const VERSION_ABORTED: u8 = 2;      // Rolled back, should be GC'd

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct WalEntry {
    pub timestamp: u64,       // 8 bytes - Epoch when entry was created
    pub node_id: u64,         // 8 bytes - Node ID for node operations
    pub edge_dst: u64,        // 8 bytes - Edge destination for edge operations
    pub x: f32,               // 4 bytes - X coordinate
    pub y: f32,               // 4 bytes - Y coordinate
    pub z: f32,               // 4 bytes - Z coordinate
    pub edge_w: f32,          // 4 bytes - Edge weight
    pub entry_type: u8,       // 1 byte - Entry type (NODE_CREATE, BEGIN_TX, etc.)
    pub _padding: [u8; 7],    // 7 bytes - Padding for alignment
    pub tx_id: u64,           // 8 bytes - Transaction ID (0 = auto-commit)
    pub lsn: u64,             // 8 bytes - Log Sequence Number
}
