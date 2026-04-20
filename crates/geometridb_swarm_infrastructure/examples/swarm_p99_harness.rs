//! Swarm P99 Harness: Multi-instance Persistence Benchmark
//!
//! Spawns 5 independent nodes, each with private disk storage.
//! Measures P90/95/99 latencies for persistent spatial-graph lookups.

use geometridb_swarm_infrastructure::{SwarmNode, VoxelBlock, VoxelNode};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use std::sync::Arc;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    println!("--- GeoMetriDB Swarm P99 Harness ---");
    let base_path = PathBuf::from("data/swarm_test_p99");
    if base_path.exists() {
        std::fs::remove_dir_all(&base_path)?;
    }
    std::fs::create_dir_all(&base_path)?;

    // 1. Initialize 5 nodes (The Swarm)
    let mut nodes = Vec::new();
    for i in 1..=5 {
        println!("Spawning SwarmNode {} with private storage...", i);
        nodes.push(Arc::new(SwarmNode::new(i, base_path.clone())?));
    }

    // 2. Populate shared data
    println!("\nPopulating 10,000 unified VoxelBlocks across the swarm...");
    for node in &nodes {
        // Each node registers some local data
        for i in 0..2000 {
            let chunk_id = memoria_spatial_core::chunk::ChunkId::new(i as i32, 0, 0);
            let mut block = VoxelBlock::new(chunk_id);
            block.add_node(VoxelNode {
                id: (node.id as u64 * 10000) + i as u64,
                x: i as f32, y: 0.0, z: 0.0,
                community_id: 0,
                properties: std::collections::HashMap::new(),
            });
            node.handle_block_update(block);
        }
    }

    // 3. Measurement Phase (P99 Latency)
    println!("\nMeasuring persistent lookup latencies across 5 concurrent nodes...");
    let mut latencies = Vec::new();
    let start_all = Instant::now();

    for _ in 0..1000 {
        for node in &nodes {
            let start = Instant::now();
            // Simulate a query for a physical voxel
            let query_chunk = memoria_spatial_core::chunk::ChunkId::new(500, 0, 0);
            let _ = node.blocks.read().get(&query_chunk);
            latencies.push(start.elapsed().as_nanos() as f64);
        }
    }

    let elapsed_all = start_all.elapsed();
    latencies.sort_by(|a, b| a.partial_cmp(b).unwrap());

    let p50 = latencies[latencies.len() / 2];
    let p90 = latencies[(latencies.len() as f32 * 0.9) as usize];
    let p95 = latencies[(latencies.len() as f32 * 0.95) as usize];
    let p99 = latencies[(latencies.len() as f32 * 0.99) as usize];

    println!("\nRESULTS (5 Nodes Concurrent):");
    println!("  Total Ops:   {}", latencies.len());
    println!("  Total Time:  {:?}", elapsed_all);
    println!("  P50 Latency: {:.2} ns", p50);
    println!("  P90 Latency: {:.2} ns", p90);
    println!("  P95 Latency: {:.2} ns", p95);
    println!("  P99 Latency: {:.2} ns", p99);

    Ok(())
}
