use crate::storage::data_structures::{
    EdgeRec, NodeRec, WalEntry, NODE_FLAG_TOMBSTONE, WAL_ENTRY_EDGE_CREATE, WAL_ENTRY_EDGE_DELETE,
};
use crate::storage::manager::StorageManager;
use anyhow::Result;

pub struct EdgeStore {}

impl EdgeStore {
    pub fn new() -> Self {
        EdgeStore {}
    }

    pub fn append(
        &self,
        storage_manager: &StorageManager,
        src_node_id: u64,
        dst_node_id: u64,
        weight: f32,
    ) -> Result<()> {
        if let Ok(node) = storage_manager.get_node_record(src_node_id) {
            if node.flags & NODE_FLAG_TOMBSTONE != 0 {
                return Ok(());
            }
        }

        let wal_entry = WalEntry {
            timestamp: storage_manager.epoch_manager().next_timestamp().as_u64(), // Use proper timestamp from epoch manager
            node_id: src_node_id,
            edge_dst: dst_node_id,
            x: 0.0, // Not applicable for edge creation
            y: 0.0, // Not applicable for edge creation
            z: 0.0, // Not applicable for edge creation
            edge_w: weight,
            entry_type: WAL_ENTRY_EDGE_CREATE,
            _padding: [0; 7],
            tx_id: 0,
            lsn: 0,
        };

        storage_manager.append_wal_entry(&wal_entry)?;
        let edge_rec = EdgeRec {
            dst: dst_node_id,
            w: weight,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        };
        let edge_index = storage_manager.append_edge_record(&edge_rec)?;
        storage_manager.register_edge_for_node(src_node_id, edge_index)?;
        Ok(())
    }

    pub fn tombstone(
        &self,
        storage_manager: &StorageManager,
        src_node_id: u64,
        dst_node_id: u64,
    ) -> Result<()> {
        let wal_entry = WalEntry {
            timestamp: storage_manager.epoch_manager().next_timestamp().as_u64(), // Use proper timestamp from epoch manager
            node_id: src_node_id,
            edge_dst: dst_node_id,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            edge_w: 0.0,
            entry_type: WAL_ENTRY_EDGE_DELETE,
            _padding: [0; 7],
            tx_id: 0,
            lsn: 0,
        };

        storage_manager.append_wal_entry(&wal_entry)?;
        storage_manager.tombstone_edge(src_node_id, dst_node_id)?;
        Ok(())
    }

    pub fn read_adjacency(
        &self,
        storage_manager: &StorageManager,
        node: &NodeRec,
    ) -> Result<Vec<EdgeRec>> {
        let start_idx = node.edge_off as usize;
        let num_edges = node.edge_len as usize;

        let mut edges = Vec::with_capacity(num_edges);
        for i in 0..num_edges {
            let edge = storage_manager.read_edge_raw((start_idx + i) as u32)?;
            if edge.flags & crate::storage::data_structures::EDGE_FLAG_TOMBSTONE == 0 {
                edges.push(edge);
            }
        }

        Ok(edges)
    }
}

impl Default for EdgeStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spatial::octree::{BoundingBox, Octree};
    use crate::storage::node_store::NodeStore;
    use glam::Vec3;
    use morton_encoding::morton_encode;
    use tempfile::tempdir;

    fn open_storage(base_path: &std::path::Path) -> StorageManager {
        StorageManager::open(base_path, 4096, 4096, 4096, 4096).expect("open storage")
    }

    fn make_node(x: f32, y: f32, z: f32) -> NodeRec {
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
    fn append_and_read_adjacency() {
        let temp = tempdir().expect("tempdir");
        let base_path = temp.path().join("store");
        let mut storage = open_storage(&base_path);
        let mut node_store = NodeStore::new();
        let mut octree = Octree::new(BoundingBox::centered(Vec3::ZERO, 20.0));
        node_store
            .load_existing_octree(&storage, &mut octree)
            .expect("load existing");

        let mut src = make_node(0.0, 0.0, 0.0);
        let mut dst = make_node(5.0, 0.0, 0.0);
        let src_id = node_store
            .append_octree(&mut storage, &mut octree, &mut src)
            .expect("append src");
        let dst_id = node_store
            .append_octree(&mut storage, &mut octree, &mut dst)
            .expect("append dst");

        let mut edge_store = EdgeStore::new();
        edge_store
            .append(&mut storage, src_id, dst_id, 1.25)
            .expect("append edge");

        let src_node = node_store
            .read_by_id(&storage, src_id)
            .expect("read src node");
        assert_eq!(src_node.edge_len, 1);

        let edges = edge_store
            .read_adjacency(&storage, &src_node)
            .expect("read adjacency");
        assert_eq!(edges.len(), 1);
        assert_eq!(edges[0].dst, dst_id);
        assert_eq!(edges[0].w, 1.25);
    }

    #[test]
    fn tombstone_removes_edge() {
        let temp = tempdir().expect("tempdir");
        let base_path = temp.path().join("store");
        let mut storage = open_storage(&base_path);
        let mut node_store = NodeStore::new();
        let mut octree = Octree::new(BoundingBox::centered(Vec3::ZERO, 20.0));
        node_store
            .load_existing_octree(&storage, &mut octree)
            .expect("load existing");

        let mut src = make_node(0.0, 0.0, 0.0);
        let mut dst = make_node(1.0, 1.0, 1.0);
        let src_id = node_store
            .append_octree(&mut storage, &mut octree, &mut src)
            .expect("append src");
        let dst_id = node_store
            .append_octree(&mut storage, &mut octree, &mut dst)
            .expect("append dst");

        let mut edge_store = EdgeStore::new();
        edge_store
            .append(&mut storage, src_id, dst_id, 1.0)
            .expect("append edge");

        edge_store
            .tombstone(&mut storage, src_id, dst_id)
            .expect("tombstone edge");

        let src_node = node_store
            .read_by_id(&storage, src_id)
            .expect("read src node");
        let edges = edge_store
            .read_adjacency(&storage, &src_node)
            .expect("read adjacency");
        assert!(edges.is_empty());
    }
}
