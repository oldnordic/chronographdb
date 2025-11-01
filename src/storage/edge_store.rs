use anyhow::{Result, anyhow};
use bytemuck::{bytes_of, from_bytes};
use crate::storage::data_structures::{EdgeRec, NodeRec};
use crate::storage::manager::StorageManager;

pub struct EdgeStore<'a> {
    storage_manager: &'a mut StorageManager,
    current_size: u64, // Current size of edges.csr in bytes
}

impl<'a> EdgeStore<'a> {
    pub fn new(storage_manager: &'a mut StorageManager) -> Self {
        let initial_size = storage_manager.edges_mmap.len() as u64;
        EdgeStore {
            storage_manager,
            current_size: initial_size,
        }
    }

    pub fn append(&mut self, edge: &EdgeRec) -> Result<u64> {
        let edge_bytes = bytes_of(edge);
        let edge_size = edge_bytes.len() as u64;

        // Ensure enough space in the mmap
        if self.current_size + edge_size > self.storage_manager.edges_mmap.len() as u64 {
            let new_size = (self.current_size + edge_size).next_power_of_two();
            self.storage_manager.resize_edges(new_size)?; // Use resize_edges
        }

        let offset = self.current_size;
        let mmap_slice = &mut self.storage_manager.edges_mmap[offset as usize..(offset + edge_size) as usize];
        mmap_slice.copy_from_slice(edge_bytes);

        self.current_size += edge_size;
        Ok(offset)
    }

    pub fn read_adjacency(&self, node: &NodeRec) -> Result<&[EdgeRec]> {
        let edge_size = std::mem::size_of::<EdgeRec>();
        let start_offset = node.edge_off as usize * edge_size;
        let end_offset = start_offset + node.edge_len as usize * edge_size;

        if end_offset > self.current_size as usize {
            return Err(anyhow!("Edge data for node {} out of bounds", node.id));
        }

        let mmap_slice = &self.storage_manager.edges_mmap[start_offset..end_offset];
        let edges = bytemuck::cast_slice(mmap_slice);
        Ok(edges)
    }
}
