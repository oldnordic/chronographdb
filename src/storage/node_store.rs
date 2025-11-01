use anyhow::{Result, anyhow};
use bytemuck::{bytes_of, from_bytes};
use crate::storage::data_structures::{NodeRec, NodePoint}; // Import NodePoint
use crate::storage::manager::StorageManager;
use rstar::RTree; // Import RTree

pub struct NodeStore<'a> {
    storage_manager: &'a mut StorageManager,
    rtree: &'a mut RTree<NodePoint>, // Added RTree
    current_size: u64, // Current size of nodes.dat in bytes
}

impl<'a> NodeStore<'a> {
    pub fn new(storage_manager: &'a mut StorageManager, rtree: &'a mut RTree<NodePoint>) -> Self {
        let initial_size = storage_manager.nodes_mmap.len() as u64;
        NodeStore {
            storage_manager,
            rtree,
            current_size: initial_size,
        }
    }

    pub fn append(&mut self, node: &NodeRec) -> Result<u64> {
        let node_bytes = bytes_of(node);
        let node_size = node_bytes.len() as u64;

        if self.current_size + node_size > self.storage_manager.nodes_mmap.len() as u64 {
            let new_size = (self.current_size + node_size).next_power_of_two();
            self.storage_manager.resize_nodes(new_size)?; // Use resize_nodes
        }

        let offset = self.current_size;
        let mmap_slice = &mut self.storage_manager.nodes_mmap[offset as usize..(offset + node_size) as usize];
        mmap_slice.copy_from_slice(node_bytes);

        // Insert into RTree
        self.rtree.insert(NodePoint {
            id: node.id,
            x: node.x,
            y: node.y,
            z: node.z,
        });

        self.current_size += node_size;
        Ok(offset)
    }

    pub fn read_by_id(&self, id: u64) -> Result<NodeRec> {
        let node_size = std::mem::size_of::<NodeRec>() as u64;
        let offset = id * node_size;

        if offset + node_size > self.current_size {
            return Err(anyhow!("Node with ID {} not found or out of bounds", id));
        }

        let mmap_slice = &self.storage_manager.nodes_mmap[offset as usize..(offset + node_size) as usize];
        let node_rec = from_bytes(mmap_slice);
        Ok(*node_rec)
    }

    pub fn read_by_morton_range(&self, start_morton: u64, end_morton: u64) -> Result<Vec<NodeRec>> {
        let node_size = std::mem::size_of::<NodeRec>();
        let mut result = Vec::new();

        let mut current_offset = 0;
        while current_offset + node_size <= self.current_size as usize {
            let mmap_slice = &self.storage_manager.nodes_mmap[current_offset..(current_offset + node_size)];
            let node_rec = from_bytes::<NodeRec>(mmap_slice);

            if node_rec.morton_code >= start_morton && node_rec.morton_code <= end_morton {
                result.push(*node_rec);
            } else if node_rec.morton_code > end_morton {
                break;
            }
            current_offset += node_size;
        }
        Ok(result)
    }
}