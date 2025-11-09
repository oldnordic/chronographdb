use crate::spatial::octree::Octree;
use crate::storage::data_structures::{
    NodePoint, NodeRec, WalEntry, NODE_FLAG_TOMBSTONE, WAL_ENTRY_NODE_CREATE, WAL_ENTRY_NODE_DELETE,
};
use crate::storage::manager::StorageManager;
use anyhow::{anyhow, Result};

pub struct NodeStore {}

impl NodeStore {
    pub fn new() -> Self {
        NodeStore {}
    }

    pub fn append(
        &self,
        storage_manager: &StorageManager,
        octree: &mut crate::spatial::octree::Octree,
        node: &mut NodeRec,
    ) -> Result<u64> {
        eprintln!("[NODESTORE] About to call reserve_node_slot()");
        let node_id = storage_manager.reserve_node_slot()?;
        eprintln!(
            "[NODESTORE] reserve_node_slot() returned node_id={}",
            node_id
        );
        node.id = node_id;

        eprintln!("[NODESTORE] About to call epoch_manager().next_timestamp()");
        let timestamp = storage_manager.epoch_manager().next_timestamp().as_u64();
        eprintln!("[NODESTORE] next_timestamp() returned {}", timestamp);

        let wal_entry = WalEntry {
            timestamp,
            node_id: node.id,
            edge_dst: 0, // Not applicable for node creation
            x: node.x,
            y: node.y,
            z: node.z,
            edge_w: 0.0, // Not applicable for node creation
            entry_type: WAL_ENTRY_NODE_CREATE,
            _padding: [0; 7],
            tx_id: 0,
            lsn: 0,
        };

        eprintln!("[NODESTORE] About to call append_wal_entry()");
        storage_manager.append_wal_entry(&wal_entry)?;
        eprintln!("[NODESTORE] append_wal_entry() returned");

        node.flags = 0;
        eprintln!("[NODESTORE] About to call write_node_at()");
        storage_manager.write_node_at(node)?;
        eprintln!("[NODESTORE] write_node_at() returned");

        let point = NodePoint {
            id: node.id,
            x: node.x,
            y: node.y,
            z: node.z,
        };
        eprintln!("[NODESTORE] About to call octree.insert()");
        octree.insert(point);
        eprintln!("[NODESTORE] octree.insert() returned");

        Ok(node_id)
    }

    pub fn append_octree(
        &self,
        storage_manager: &StorageManager,
        octree: &mut Octree,
        node: &mut NodeRec,
    ) -> Result<u64> {
        let node_id = storage_manager.reserve_node_slot()?;
        node.id = node_id;

        let wal_entry = WalEntry {
            timestamp: storage_manager.epoch_manager().next_timestamp().as_u64(), // Use timestamp from storage manager's epoch system
            node_id: node.id,
            edge_dst: 0, // Not applicable for node creation
            x: node.x,
            y: node.y,
            z: node.z,
            edge_w: 0.0, // Not applicable for node creation
            entry_type: WAL_ENTRY_NODE_CREATE,
            _padding: [0; 7],
            tx_id: 0,
            lsn: 0,
        };

        storage_manager.append_wal_entry(&wal_entry)?;

        node.flags = 0;
        storage_manager.write_node_at(node)?;

        let point = NodePoint {
            id: node.id,
            x: node.x,
            y: node.y,
            z: node.z,
        };
        octree.insert(point);

        Ok(node_id)
    }

    pub fn read_by_id(&self, storage_manager: &StorageManager, id: u64) -> Result<NodeRec> {
        storage_manager
            .get_node_record(id)
            .map_err(|e| anyhow!("Node with ID {} not found: {}", id, e))
    }

    pub fn load_existing(
        &self,
        storage_manager: &StorageManager,
        octree: &mut Octree,
    ) -> Result<()> {
        let node_size = std::mem::size_of::<NodeRec>() as u64;
        let total_nodes = storage_manager.nodes_logical_len() / node_size;

        for id in 0..total_nodes {
            let node_rec = storage_manager.get_node_record(id)?;
            if node_rec.flags & NODE_FLAG_TOMBSTONE != 0 {
                continue;
            }

            let point = NodePoint {
                id: node_rec.id,
                x: node_rec.x,
                y: node_rec.y,
                z: node_rec.z,
            };
            octree.insert(point);
        }
        Ok(())
    }

    pub fn load_existing_octree(
        &self,
        storage_manager: &StorageManager,
        octree: &mut Octree,
    ) -> Result<()> {
        let node_size = std::mem::size_of::<NodeRec>() as u64;
        let total_nodes = storage_manager.nodes_logical_len() / node_size;

        for id in 0..total_nodes {
            let node_rec = storage_manager.get_node_record(id)?;
            if node_rec.flags & NODE_FLAG_TOMBSTONE != 0 {
                continue;
            }

            let point = NodePoint {
                id: node_rec.id,
                x: node_rec.x,
                y: node_rec.y,
                z: node_rec.z,
            };
            octree.insert(point);
        }
        Ok(())
    }

    #[allow(dead_code)]
    pub fn tombstone(
        &self,
        storage_manager: &StorageManager,
        _octree: &mut Octree,
        node_id: u64,
    ) -> Result<()> {
        let wal_entry = WalEntry {
            timestamp: storage_manager.epoch_manager().next_timestamp().as_u64(), // Use proper timestamp from epoch manager
            node_id,
            edge_dst: 0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            edge_w: 0.0,
            entry_type: WAL_ENTRY_NODE_DELETE,
            _padding: [0; 7],
            tx_id: 0,
            lsn: 0,
        };

        storage_manager.append_wal_entry(&wal_entry)?;

        if let Ok(node) = storage_manager.get_node_record(node_id) {
            let point = NodePoint {
                id: node.id,
                x: node.x,
                y: node.y,
                z: node.z,
            };
            // In a full implementation, we would remove from octree too
            // For now, we just tombstone in the storage layer
            // Instead, we rely on the flags system in the storage layer
        }

        storage_manager.tombstone_node(node_id)?;
        Ok(())
    }

    #[allow(dead_code)]
    pub fn tombstone_octree(
        &self,
        storage_manager: &StorageManager,
        _octree: &mut Octree,
        node_id: u64,
    ) -> Result<()> {
        let wal_entry = WalEntry {
            timestamp: storage_manager.epoch_manager().next_timestamp().as_u64(), // Use proper timestamp from epoch manager
            node_id,
            edge_dst: 0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            edge_w: 0.0,
            entry_type: WAL_ENTRY_NODE_DELETE,
            _padding: [0; 7],
            tx_id: 0,
            lsn: 0,
        };

        storage_manager.append_wal_entry(&wal_entry)?;

        if let Ok(node) = storage_manager.get_node_record(node_id) {
            let point = NodePoint {
                id: node.id,
                x: node.x,
                y: node.y,
                z: node.z,
            };
            // In a full implementation, we would remove from octree too
            // For now, we just tombstone in the storage layer
            // Instead, we rely on the flags system in the storage layer
        }

        storage_manager.tombstone_node(node_id)?;
        Ok(())
    }

    #[allow(dead_code)]
    pub fn read_by_morton_range(
        &self,
        storage_manager: &StorageManager,
        start_morton: u64,
        end_morton: u64,
    ) -> Result<Vec<NodeRec>> {
        let node_size = std::mem::size_of::<NodeRec>() as u64;
        let total_nodes = storage_manager.nodes_logical_len() / node_size;
        let mut result = Vec::new();

        for id in 0..total_nodes {
            let node_rec = storage_manager.get_node_record(id)?;
            if node_rec.morton_code >= start_morton
                && node_rec.morton_code <= end_morton
                && node_rec.flags & NODE_FLAG_TOMBSTONE == 0
            {
                result.push(node_rec);
            }
        }

        Ok(result)
    }
}

impl Default for NodeStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spatial::octree::{BoundingBox, Octree};
    use crate::storage::data_structures::NODE_FLAG_TOMBSTONE;
    use glam::Vec3;
    use morton_encoding::morton_encode;
    use tempfile::tempdir;

    fn create_test_store(base_path: &std::path::Path) -> StorageManager {
        StorageManager::open(base_path, 4096, 4096, 4096, 4096).expect("open storage")
    }

    fn make_test_node(x: f32, y: f32, z: f32) -> NodeRec {
        let morton = morton_encode([
            (x.round() as i64).clamp(0, u32::MAX as i64) as u32,
            (y.round() as i64).clamp(0, u32::MAX as i64) as u32,
            (z.round() as i64).clamp(0, u32::MAX as i64) as u32,
        ])
        .try_into()
        .expect("morton fits in u64");

        NodeRec {
            id: 0,
            morton_code: morton,
            x,
            y,
            z,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        }
    }

    #[test]
    fn test_append_and_read_node() {
        let temp = tempdir().expect("tempdir");
        let base_path = temp.path().join("store");
        let mut storage = create_test_store(&base_path);
        let mut node_store = NodeStore::new();
        let mut octree = Octree::new(BoundingBox::new(
            Vec3::new(-10.0, -10.0, -10.0),
            Vec3::new(10.0, 10.0, 10.0),
        ));

        let mut node = make_test_node(1.0, 2.0, 3.0);
        let node_id = node_store
            .append(&mut storage, &mut octree, &mut node)
            .expect("append node");

        // Verify the node ID was assigned
        assert!(node_id > 0);
        assert_eq!(node.id, node_id);

        // Verify we can read it back
        let read_node = node_store.read_by_id(&storage, node_id).expect("read node");
        assert_eq!(read_node.id, node_id);
        assert_eq!(read_node.x, 1.0);
        assert_eq!(read_node.y, 2.0);
        assert_eq!(read_node.z, 3.0);
    }

    #[test]
    fn test_tombstone_node() {
        let temp = tempdir().expect("tempdir");
        let base_path = temp.path().join("store");
        let mut storage = create_test_store(&base_path);
        let mut node_store = NodeStore::new();
        let mut octree = Octree::new(BoundingBox::new(
            Vec3::new(-10.0, -10.0, -10.0),
            Vec3::new(10.0, 10.0, 10.0),
        ));

        let mut node = make_test_node(5.0, 6.0, 7.0);
        let node_id = node_store
            .append(&mut storage, &mut octree, &mut node)
            .expect("append node");

        // Tombstone the node
        node_store
            .tombstone(&mut storage, &mut octree, node_id)
            .expect("tombstone node");

        // Verify the node is tombstoned
        let tombstoned_node = node_store.read_by_id(&storage, node_id).expect("read node");
        assert!(tombstoned_node.flags & NODE_FLAG_TOMBSTONE != 0);
    }

    #[test]
    fn test_load_existing() {
        let temp = tempdir().expect("tempdir");
        let base_path = temp.path().join("store");
        let mut storage = create_test_store(&base_path);
        let mut node_store = NodeStore::new();
        let mut octree = Octree::new(BoundingBox::new(
            Vec3::new(-10.0, -10.0, -10.0),
            Vec3::new(10.0, 10.0, 10.0),
        ));

        // Add some nodes first
        let mut node1 = make_test_node(0.0, 0.0, 0.0);
        let mut node2 = make_test_node(1.0, 1.0, 1.0);
        node_store
            .append(&mut storage, &mut octree, &mut node1)
            .expect("append node 1");
        node_store
            .append(&mut storage, &mut octree, &mut node2)
            .expect("append node 2");

        // Create a new node store and load existing nodes
        let mut new_node_store = NodeStore::new();
        new_node_store
            .load_existing(&storage, &mut octree)
            .expect("load existing");

        // Verify we can read back the nodes
        let loaded_node1 = new_node_store.read_by_id(&storage, 0).expect("read node 1");
        let loaded_node2 = new_node_store.read_by_id(&storage, 1).expect("read node 2");
        assert_eq!(loaded_node1.x, 0.0);
        assert_eq!(loaded_node2.x, 1.0);
    }
}
