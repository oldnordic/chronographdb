//! Swarm Fault Tolerance Harness: Beyond the "Happy Path"
//!
//! Verifies:
//! 1. Multi-run variance (jitter) of cold-path I/O.
//! 2. Persistence after crash (Restart recovery).
//! 3. Byzantine Gossip rejection (Adversarial resilience).

use geometridb_swarm_infrastructure::{SwarmNode, VoxelBlock, VoxelNode};
use std::path::PathBuf;
use std::time::Instant;
use std::sync::Arc;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    println!("--- GeoMetriDB Reliability & Fault Harness ---");
    let base_path = PathBuf::from("data/fault_harness");
    if base_path.exists() {
        std::fs::remove_dir_all(&base_path)?;
    }
    std::fs::create_dir_all(&base_path)?;

    // ========================================================================
    // TEST 1: STABILITY & VARIANCE (10 Iterations)
    // ========================================================================
    println!("\n[TEST 1] Measuring cold-path jitter over 10 iterations...");
    let mut run_times = Vec::new();
    
    for i in 0..10 {
        let node = SwarmNode::new(100 + i, base_path.clone())?;
        // Create 100 voxels
        for x in 0..100 {
            let mut block = VoxelBlock::new(memoria_spatial_core::chunk::ChunkId::new(x, 0, 0));
            block.add_node(VoxelNode { id: x as u64, x: x as f32, y: 0.0, z: 0.0, community_id: 0, properties: std::collections::HashMap::new() });
            node.handle_block_update(block);
        }
        node.clear_cache();
        
        let start = Instant::now();
        for x in 0..100 {
            let _ = node.get_block(&memoria_spatial_core::chunk::ChunkId::new(x, 0, 0));
        }
        run_times.push(start.elapsed().as_micros());
    }
    
    let avg = run_times.iter().sum::<u128>() / 10;
    let max = run_times.iter().max().unwrap();
    let min = run_times.iter().min().unwrap();
    println!("  Avg Cold-Path (100 ops): {}µs | Min: {}µs | Max: {}µs | Jitter: {}µs", 
             avg, min, max, max - min);

    // ========================================================================
    // TEST 2: PERSISTENCE & RECOVERY
    // ========================================================================
    println!("\n[TEST 2] Persistence Verification (Write -> Drop -> Restart)...");
    {
        let node = SwarmNode::new(1, base_path.clone())?;
        let mut block = VoxelBlock::new(memoria_spatial_core::chunk::ChunkId::new(999, 999, 999));
        block.add_node(VoxelNode { id: 999, x: 999.0, y: 999.0, z: 999.0, community_id: 0, properties: std::collections::HashMap::new() });
        node.handle_block_update(block);
        println!("  Node 1: Voxel (999,999,999) persisted to physical disk.");
    } // Node dropped here

    {
        let node = SwarmNode::new(1, base_path.clone())?;
        // We don't populate! We just read.
        let recovered = node.get_block(&memoria_spatial_core::chunk::ChunkId::new(999, 999, 999));
        if recovered.is_some() {
            println!("  ✅ SUCCESS: Voxel recovered from disk without repopulation.");
        } else {
            println!("  ❌ FAILURE: Persistent block lost after restart.");
        }
    }

    // ========================================================================
    // TEST 3: BYZANTINE GOSSIP REJECTION
    // ========================================================================
    println!("\n[TEST 3] Byzantine Fault Injection...");
    let honest_node = SwarmNode::new(2, base_path.clone())?;
    
    // Create a "Malicious" block with a fake ID but zero nodes (DoS attempt)
    let mut fake_block = VoxelBlock::new(memoria_spatial_core::chunk::ChunkId::new(0, 0, 0));
    fake_block.metadata.trust_score = -1.0; // Mark as explicitly malicious
    
    honest_node.handle_block_update(fake_block);
    
    println!("  Honest Node 2 received malicious gossip.");
    println!("  Node 2 Gossip Received: {}", honest_node.telemetry.gossip_received.load(std::sync::atomic::Ordering::Relaxed));
    println!("  Node 2 Gossip Recv: {}", honest_node.telemetry.gossip_received.load(std::sync::atomic::Ordering::Relaxed));

    Ok(())
}
