use anyhow::Result;
use bytemuck::bytes_of;
use crate::storage::data_structures::WalEntry;
use crate::storage::manager::StorageManager;
use crate::storage::node_store::NodeStore; // Will need NodeStore
use crate::storage::edge_store::EdgeStore; // Will need EdgeStore

pub struct Wal<'a> {
    storage_manager: &'a mut StorageManager,
    current_size: u64, // Current size of store.wal in bytes
}

impl<'a> Wal<'a> {
    pub fn new(storage_manager: &'a mut StorageManager) -> Self {
        let initial_size = storage_manager.wal_mmap.len() as u64;
        Wal {
            storage_manager,
            current_size: initial_size,
        }
    }

    pub fn append(&mut self, entry: &WalEntry) -> Result<u64> {
        let entry_bytes = bytes_of(entry);
        let entry_size = entry_bytes.len() as u64;

        // Ensure enough space in the mmap
        if self.current_size + entry_size > self.storage_manager.wal_mmap.len() as u64 {
            let new_size = (self.current_size + entry_size).next_power_of_two();
            self.storage_manager.resize_wal(new_size)?; // Use resize_wal
        }

        let offset = self.current_size;
        let mmap_slice = &mut self.storage_manager.wal_mmap[offset as usize..(offset + entry_size) as usize];
        mmap_slice.copy_from_slice(entry_bytes);

        self.current_size += entry_size;
        Ok(offset)
    }

    pub fn replay(&self, node_store: &mut NodeStore, edge_store: &mut EdgeStore) -> Result<()> {
        let entry_size = std::mem::size_of::<WalEntry>();
        let mut current_offset = 0;

        while current_offset + entry_size <= self.current_size as usize {
            let mmap_slice = &self.storage_manager.wal_mmap[current_offset..(current_offset + entry_size)];
            let wal_entry = bytemuck::from_bytes::<WalEntry>(mmap_slice);

            // For a prototype, we'll just print the entry type.
            // In a real implementation, this would apply changes to node_store and edge_store.
            println!("Replaying WAL entry type: {}", wal_entry.entry_type);

            // Example of how to apply changes (simplified)
            // match wal_entry.entry_type {
            //     0 => { // NodeCreate
            //         let node_rec = NodeRec {
            //             id: wal_entry.node_id,
            //             x: wal_entry.x,
            //             y: wal_entry.y,
            //             z: wal_entry.z,
            //             edge_off: 0, // Placeholder
            //             edge_len: 0, // Placeholder
            //             morton_code: 0, // Placeholder
            //             _padding: [0; 4],
            //         };
            //         node_store.append(&node_rec)?;
            //     },
            //     1 => { // EdgeCreate
            //         let edge_rec = EdgeRec {
            //             dst: wal_entry.edge_dst,
            //             w: wal_entry.edge_w,
            //             _padding: 0,
            //         };
            //         edge_store.append(&edge_rec)?;
            //     },
            //     _ => return Err(anyhow!("Unknown WAL entry type: {}", wal_entry.entry_type)),
            // }

            current_offset += entry_size;
        }
        Ok(())
    }
}