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
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct EdgeRec {
    pub dst: u64,
    pub w: f32, // Semantic weight
    pub flags: u32,
    // MVCC fields for Tuple-MVCC
    pub begin_ts: u64,  // Transaction timestamp when this version was created
    pub end_ts: u64,    // Transaction timestamp when this version was superseded (0 = current)
}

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

pub const NODE_FLAG_TOMBSTONE: u32 = 0x1;
pub const EDGE_FLAG_TOMBSTONE: u32 = 0x1;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct WalEntry {
    pub timestamp: u64,
    pub node_id: u64,
    pub edge_dst: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub edge_w: f32,
    pub entry_type: u8,
    pub _padding: [u8; 7], // Pad to 8 bytes for Pod compatibility
}
