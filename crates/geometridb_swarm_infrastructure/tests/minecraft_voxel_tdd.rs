//! TDD: Minecraft Voxel Navigation Contract
//!
//! User Journey:
//! As a drone navigation system, I want to traverse a city-scale graph by 
//! only loading the physical 1000m voxels I am actually passing through,
//! so that I can maintain sub-millisecond pathfinding on cold-start disk data.

use geometridb_swarm_infrastructure::{SwarmNode, VoxelBlock, VoxelNode};
use geometridb_swarm_infrastructure::algorithms::g3_a_star_persistent;
use std::path::PathBuf;
use std::sync::Arc;
use glam::Vec3;
use std::sync::atomic::Ordering;

#[tokio::test]
async fn test_voxel_boundary_efficiency() -> anyhow::Result<()> {
    let base_path = PathBuf::from("data/tdd_minecraft_voxel");
    if base_path.exists() { std::fs::remove_dir_all(&base_path)?; }
    std::fs::create_dir_all(&base_path)?;

    // 1. Arrange: Setup 1 node with 2 adjacent voxels
    // Voxel A: (0,0,0) -> 10 nodes
    // Voxel B: (1,0,0) -> 10 nodes
    let node = SwarmNode::new(1, base_path)?;
    
    println!("Populating test voxels...");
    for x_chunk in 0..2 {
        let chunk_id = memoria_spatial_core::chunk::ChunkId::new(x_chunk, 0, 0);
        let mut block = VoxelBlock::new(chunk_id);
        for i in 0..10 {
            let id = (x_chunk as u64 * 100) + i;
            let x = (x_chunk as f32 * 1000.0) + (i as f32 * 50.0);
            block.add_node(VoxelNode { id, x, y: 0.0, z: 0.0, community_id: 0, properties: std::collections::HashMap::new() });
            
            let mut db_lock = node.db.lock();
            let _ = db_lock.insert_node(x, 0.0, 0.0, std::collections::HashMap::new())?;
        }
        node.handle_block_update(block);
    }

    // 2. Force Cold Start
    node.clear_cache();
    node.persistent_store.storage_manager.node_reads.store(0, Ordering::Relaxed);

    // 3. Act: Run pathfinding from center of Voxel A to center of Voxel B
    let start_pos = Vec3::new(250.0, 0.0, 0.0); // Inside Voxel 0
    let goal_pos = Vec3::new(1250.0, 0.0, 0.0); // Inside Voxel 1
    
    println!("Executing pathfinding across boundary...");
    let _path = g3_a_star_persistent(&node, start_pos, goal_pos, 0.5);

    let total_disk_reads = node.persistent_store.storage_manager.node_reads.load(Ordering::Relaxed);
    println!("TOTAL DISK READS: {}", total_disk_reads);

    // 4. Assert: Minecraft Theory Contract
    // We crossed exactly 1 boundary (Voxel 0 -> Voxel 1).
    // Each voxel contains 10 nodes. 
    // In a "Cheating" engine (Current), we read the Octree + Disk for every step.
    // In a "Minecraft" engine (Goal), we should only trigger ~20 disk reads (10 nodes per voxel * 2 voxels).
    // Currently, it will likely be in the hundreds.
    
    assert!(total_disk_reads < 50, "FAIL: Minecraft Theory Violated! Engine triggered {} reads for a 2-voxel path.", total_disk_reads);

    Ok(())
}
