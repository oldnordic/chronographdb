use bytemuck::{Pod, Zeroable};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct NodeRec {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub edge_off: u32,
    pub edge_len: u32,
    pub _padding: u32, // Added for Pod compatibility (28 + 4 = 32 bytes)
    // Add morton_code here later in sub-task 3.1
    // pub morton_code: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct EdgeRec {
    pub dst: u64,
    pub w: f32, // Semantic weight
    pub _padding: u32, // Added for Pod compatibility (12 + 4 = 16 bytes)
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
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