use anyhow::Result;
use geographdb_prototype::spatial::octree::{BoundingBox, Octree};
use geographdb_prototype::storage::data_structures::{
    EdgeRec, NodeRec, WalEntry, NODE_FLAG_TOMBSTONE, WAL_ENTRY_EDGE_CREATE, WAL_ENTRY_EDGE_DELETE,
    WAL_ENTRY_NODE_CREATE, WAL_ENTRY_NODE_DELETE,
};
use geographdb_prototype::storage::edge_store::EdgeStore;
use geographdb_prototype::storage::manager::StorageManager;
use geographdb_prototype::storage::node_store::NodeStore;
use glam::Vec3;
use std::path::PathBuf;

fn integration_lock() -> std::sync::MutexGuard<'static, ()> {
    use std::sync::{Mutex, OnceLock};
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(())).lock().unwrap()
}

#[test]
fn wal_replay_restores_nodes_after_truncation() -> Result<()> {
    let _guard = integration_lock();

    let base_path = PathBuf::from("./data/test_wal_replay");
    let _ = std::fs::remove_dir_all(&base_path);

    let mut storage_manager = StorageManager::open(&base_path, 4096, 4096, 4096, 4096)?;
    let mut node_store = NodeStore::new();
    let mut octree = Octree::new(BoundingBox::new(
        Vec3::new(-1.0, -1.0, -1.0),
        Vec3::new(1.0, 1.0, 1.0),
    ));
    node_store.load_existing_octree(&storage_manager, &mut octree)?;

    let mut node = NodeRec {
        id: 0,
        morton_code: 0,
        x: 42.0,
        y: 84.0,
        z: 126.0,
        edge_off: 0,
        edge_len: 0,
        flags: 0,
        begin_ts: 0,
        end_ts: 0,
        tx_id: 0,         // Added for Task 38
        visibility: 1,    // VERSION_COMMITTED
        _padding: [0; 7], // Added for alignment
    };
    let node_id = node_store.append_octree(&mut storage_manager, &mut octree, &mut node)?;

    storage_manager.sync_all()?;
    drop(storage_manager);

    // Simulate data loss while WAL entries remain
    let _ = std::fs::remove_file(base_path.join("nodes.dat"));

    let mut recovered_manager = StorageManager::open(&base_path, 4096, 4096, 4096, 4096)?;
    let mut recovered_node_store = NodeStore::new();
    let mut recovered_octree = Octree::new(BoundingBox::new(
        Vec3::new(-1.0, -1.0, -1.0),
        Vec3::new(1.0, 1.0, 1.0),
    ));
    recovered_node_store.load_existing_octree(&recovered_manager, &mut recovered_octree)?;

    let recovered = recovered_node_store.read_by_id(&recovered_manager, node_id)?;
    assert_eq!(recovered.x, 42.0);
    assert_eq!(recovered.y, 84.0);
    assert_eq!(recovered.z, 126.0);
    assert_eq!(recovered.flags & NODE_FLAG_TOMBSTONE, 0);

    recovered_manager.sync_all()?;
    drop(recovered_manager);
    let _ = std::fs::remove_dir_all(&base_path);

    Ok(())
}

#[test]
fn wal_replay_restores_edges_after_crash_during_edge_creation() -> Result<()> {
    let _guard = integration_lock();

    let base_path = PathBuf::from("./data/test_wal_replay_crash_edge_create");
    let _ = std::fs::remove_dir_all(&base_path);

    // --- Simulate crash during edge creation ---
    let mut storage_manager = StorageManager::open(&base_path, 4096, 4096, 4096, 4096)?;
    let mut node_store = NodeStore::new();
    let mut edge_store = EdgeStore::new();
    let mut octree = Octree::new(BoundingBox::new(
        Vec3::new(-1.0, -1.0, -1.0),
        Vec3::new(1.0, 1.0, 1.0),
    ));
    node_store.load_existing_octree(&storage_manager, &mut octree)?;

    let mut node = NodeRec {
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
        tx_id: 0,         // Added for Task 38
        visibility: 1,    // VERSION_COMMITTED
        _padding: [0; 7], // Added for alignment
    };
    let node_id = node_store.append_octree(&mut storage_manager, &mut octree, &mut node)?;
    let dst_node_id = 2;
    let edge_weight = 1.5;

    // Add the new node to WAL directly to simulate a crash during creation
    let node_wal_entry = WalEntry {
        timestamp: 0, // Use proper timestamp
        node_id,
        edge_dst: dst_node_id,
        x: node.x,
        y: node.y,
        z: node.z,
        edge_w: edge_weight,
        entry_type: WAL_ENTRY_NODE_CREATE,
        _padding: [0; 7],
        tx_id: 0, // Added for Task 38 - auto-commit mode
        lsn: 0,   // Added for Task 38
    };
    storage_manager.append_wal_entry(&node_wal_entry)?;

    let edge_wal_entry = WalEntry {
        timestamp: 0, // Use proper timestamp
        node_id,
        edge_dst: dst_node_id,
        x: 0.0, // Not applicable for edge creation
        y: 0.0,
        z: 0.0,
        edge_w: edge_weight,
        entry_type: WAL_ENTRY_EDGE_CREATE,
        _padding: [0; 7],
        tx_id: 0, // Added for Task 38 - auto-commit mode
        lsn: 0,   // Added for Task 38
    };
    storage_manager.append_wal_entry(&edge_wal_entry)?;

    storage_manager.sync_all()?;
    drop(storage_manager);

    // The edge should exist after WAL replay
    let mut recovered_manager = StorageManager::open(&base_path, 4096, 4096, 4096, 4096)?;
    let mut recovered_node_store = NodeStore::new();
    let mut recovered_edge_store = EdgeStore::new();
    let mut recovered_octree = Octree::new(BoundingBox::new(
        Vec3::new(-1.0, -1.0, -1.0),
        Vec3::new(1.0, 1.0, 1.0),
    ));
    recovered_node_store.load_existing_octree(&recovered_manager, &mut recovered_octree)?;

    // Verify the node is recovered
    let recovered_node = recovered_node_store.read_by_id(&recovered_manager, node_id)?;
    assert_eq!(recovered_node.x, 1.0);
    assert_eq!(recovered_node.y, 2.0);
    assert_eq!(recovered_node.z, 3.0);

    // Verify the edge was created
    let edges = recovered_edge_store.read_adjacency(&recovered_manager, &recovered_node)?;
    assert!(!edges.is_empty());
    let edge_found = edges
        .iter()
        .any(|e| e.dst == dst_node_id && (e.w - edge_weight).abs() < f32::EPSILON);
    assert!(edge_found, "Edge should exist after WAL replay");

    recovered_manager.sync_all()?;
    drop(recovered_manager);
    let _ = std::fs::remove_dir_all(&base_path);

    Ok(())
}

#[test]
fn wal_replay_restores_edges_after_crash_during_edge_deletion() -> Result<()> {
    let _guard = integration_lock();

    let base_path = PathBuf::from("./data/test_wal_replay_crash_edge_delete");
    let _ = std::fs::remove_dir_all(&base_path);

    // --- Step 1: Create nodes and edges normally ---
    let mut storage_manager = StorageManager::open(&base_path, 4096, 4096, 4096, 4096)?;
    let mut node_store = NodeStore::new();
    let mut edge_store = EdgeStore::new();
    let mut octree = Octree::new(BoundingBox::new(
        Vec3::new(-1.0, -1.0, -1.0),
        Vec3::new(1.0, 1.0, 1.0),
    ));
    node_store.load_existing_octree(&storage_manager, &mut octree)?;

    let mut node1 = NodeRec {
        id: 1,
        morton_code: 0,
        x: 1.0,
        y: 1.0,
        z: 1.0,
        edge_off: 0,
        edge_len: 0,
        flags: 0,
        begin_ts: 0,
        end_ts: 0,
        tx_id: 0,         // Added for Task 38
        visibility: 1,    // VERSION_COMMITTED
        _padding: [0; 7], // Added for alignment
    };
    let node1_id = node_store.append_octree(&mut storage_manager, &mut octree, &mut node1)?;
    let mut node2 = NodeRec {
        id: 2,
        morton_code: 0,
        x: 2.0,
        y: 2.0,
        z: 2.0,
        edge_off: 0,
        edge_len: 0,
        flags: 0,
        begin_ts: 0,
        end_ts: 0,
        tx_id: 0,         // Added for Task 38
        visibility: 1,    // VERSION_COMMITTED
        _padding: [0; 7], // Added for alignment
    };
    let node2_id = node_store.append_octree(&mut storage_manager, &mut octree, &mut node2)?;

    // Create an edge
    edge_store.append(&mut storage_manager, node1_id, node2_id, 1.0)?;

    storage_manager.sync_all()?;
    drop(storage_manager);

    // --- Step 2: Simulate crash during edge deletion ---
    let mut storage_manager = StorageManager::open(&base_path, 4096, 4096, 4096, 4096)?;
    edge_store.tombstone(&mut storage_manager, node1_id, node2_id)?; // Mark edge for deletion

    // Add tombstone to WAL directly to simulate crash during deletion
    let edge_tombstone_wal_entry = WalEntry {
        timestamp: 0, // Use proper timestamp
        node_id: node1_id,
        edge_dst: node2_id,
        x: 0.0,
        y: 0.0,
        z: 0.0,
        edge_w: 0.0,
        entry_type: WAL_ENTRY_EDGE_DELETE,
        _padding: [0; 7],
        tx_id: 0, // Added for Task 38 - auto-commit mode
        lsn: 0,   // Added for Task 38
    };
    storage_manager.append_wal_entry(&edge_tombstone_wal_entry)?;

    storage_manager.sync_all()?;
    drop(storage_manager);

    // --- Step 3: Verify that WAL replay handles the tombstone correctly ---
    let mut recovered_manager = StorageManager::open(&base_path, 4096, 4096, 4096, 4096)?;
    let mut recovered_node_store = NodeStore::new();
    let mut recovered_edge_store = EdgeStore::new();
    let mut recovered_octree = Octree::new(BoundingBox::new(
        Vec3::new(-1.0, -1.0, -1.0),
        Vec3::new(1.0, 1.0, 1.0),
    ));
    recovered_node_store.load_existing_octree(&recovered_manager, &mut recovered_octree)?;

    // Verify node1 is still present
    let recovered_node1 = recovered_manager.get_node_record(node1_id)?;
    assert_eq!(recovered_node1.x, 1.0);

    // Verify that the adjacency list for node1 no longer contains the deleted edge
    let edges = recovered_edge_store.read_adjacency(&recovered_manager, &recovered_node1)?;
    let edge_exists = edges.iter().any(|e| e.dst == node2_id);
    assert!(
        !edge_exists,
        "Deleted edge should not exist after WAL replay"
    );

    recovered_manager.sync_all()?;
    drop(recovered_manager);
    let _ = std::fs::remove_dir_all(&base_path);

    Ok(())
}

#[test]
fn wal_replay_restores_nodes_after_crash_during_node_deletion() -> Result<()> {
    let _guard = integration_lock();

    let base_path = PathBuf::from("./data/test_wal_replay_crash_node_delete");
    let _ = std::fs::remove_dir_all(&base_path);

    // --- Step 1: Create node normally ---
    let mut storage_manager = StorageManager::open(&base_path, 4096, 4096, 4096, 4096)?;
    let mut node_store = NodeStore::new();
    let mut octree = Octree::new(BoundingBox::new(
        Vec3::new(-1.0, -1.0, -1.0),
        Vec3::new(1.0, 1.0, 1.0),
    ));
    node_store.load_existing_octree(&storage_manager, &mut octree)?;

    let mut node = NodeRec {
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
        tx_id: 0,         // Added for Task 38
        visibility: 1,    // VERSION_COMMITTED
        _padding: [0; 7], // Added for alignment
    };
    let node_id = node_store.append_octree(&mut storage_manager, &mut octree, &mut node)?;

    storage_manager.sync_all()?;
    drop(storage_manager);

    // Verify node exists initially
    let mut storage_manager = StorageManager::open(&base_path, 4096, 4096, 4096, 4096)?;
    let initial_node = storage_manager.get_node_record(node_id)?;
    assert_eq!(initial_node.x, 1.0);
    drop(storage_manager);

    // --- Step 2: Simulate crash during node deletion ---
    let mut storage_manager = StorageManager::open(&base_path, 4096, 4096, 4096, 4096)?;
    node_store.tombstone_octree(&mut storage_manager, &mut octree, node_id)?; // Mark node for deletion

    // Add tombstone to WAL directly to simulate crash during deletion
    let node_tombstone_wal_entry = WalEntry {
        timestamp: 0, // Use proper timestamp
        node_id: node_id,
        edge_dst: 0, // Not applicable for node deletion
        x: 0.0,
        y: 0.0,
        z: 0.0,
        edge_w: 0.0,
        entry_type: WAL_ENTRY_NODE_DELETE,
        _padding: [0; 7],
        tx_id: 0, // Added for Task 38 - auto-commit mode
        lsn: 0,   // Added for Task 38
    };
    storage_manager.append_wal_entry(&node_tombstone_wal_entry)?;

    storage_manager.sync_all()?;
    drop(storage_manager);

    // --- Step 3: Verify that WAL replay handles the tombstone correctly ---
    let mut recovered_manager = StorageManager::open(&base_path, 4096, 4096, 4096, 4096)?;
    let mut recovered_node_store = NodeStore::new();
    let mut recovered_octree = Octree::new(BoundingBox::new(
        Vec3::new(-1.0, -1.0, -1.0),
        Vec3::new(1.0, 1.0, 1.0),
    ));
    recovered_node_store.load_existing_octree(&recovered_manager, &mut recovered_octree)?;

    // Verify the node is still accessible but marked as tombstoned
    let recovered = recovered_manager.get_node_record(node_id)?;
    assert_eq!(recovered.x, 1.0);
    assert_eq!(recovered.y, 2.0);
    assert_eq!(recovered.z, 3.0);
    assert_eq!(
        recovered.flags & geographdb_prototype::storage::data_structures::NODE_FLAG_TOMBSTONE,
        geographdb_prototype::storage::data_structures::NODE_FLAG_TOMBSTONE
    );

    recovered_manager.sync_all()?;
    drop(recovered_manager);
    let _ = std::fs::remove_dir_all(&base_path);

    Ok(())
}
