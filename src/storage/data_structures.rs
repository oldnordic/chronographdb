use bytemuck::{Pod, Zeroable};
use rstar::Point;

// A wrapper struct for rstar, containing the node's ID and its 3D position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodePoint {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

// R-Tree needs to know how to get a 3D point from our struct.
impl Point for NodePoint {
    type Scalar = f32;
    const DIMENSIONS: usize = 3;

    fn generate(mut generator: impl FnMut(usize) -> Self::Scalar) -> Self {
        NodePoint { id: 0, x: generator(0), y: generator(1), z: generator(2) }
    }

    fn nth(&self, index: usize) -> Self::Scalar {
        match index {
            0 => self.x,
            1 => self.y,
            2 => self.z,
            _ => unreachable!(),
        }
    }

    fn nth_mut(&mut self, index: usize) -> &mut Self::Scalar {
        match index {
            0 => &mut self.x,
            1 => &mut self.y,
            2 => &mut self.z,
            _ => unreachable!(),
        }
    }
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
    pub _padding: [u8; 4], // Adjusted for Pod compatibility (36 + 4 = 40 bytes)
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
