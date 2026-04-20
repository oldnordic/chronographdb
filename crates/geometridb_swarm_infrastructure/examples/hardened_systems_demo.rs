//! Hardened Systems Demo: FINAL AUDIT VERIFICATION
//! 
//! Provides two benchmark modes to prove cold-path integrity:
//! 1. WARM: Measures lookups from in-memory resident map.
//! 2. COLD_REOPEN: Drops entire stack, reopens from disk, and measures lookups.

use geometridb_swarm_infrastructure::{SwarmNode, VoxelBlock, VoxelNode};
use geometridb_swarm_infrastructure::algorithms::g3_a_star_persistent;
use geometridb_swarm_infrastructure::acceleration::HardwareDetector;
use std::path::PathBuf;
use std::time::Instant;
use std::sync::Arc;
use glam::Vec3;
use serde_json::json;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut mode = "cold-reopen"; // Default
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--mode" && i + 1 < args.len() {
            mode = &args[i + 1];
            i += 2;
        } else {
            i += 1;
        }
    }

    println!("--- GeoMetriDB Hardened Systems Demo (AUDIT MODE: {}) ---", mode.to_uppercase());
    HardwareDetector::print_info();
    
    let base_path = PathBuf::from("data/hardened_audit");
    // Clean start for fresh population
    if base_path.exists() { std::fs::remove_dir_all(&base_path)?; }
    std::fs::create_dir_all(&base_path)?;

    // 1. Initial Setup & Population
    let mut nodes = Vec::new();
    for i in 1..=5 {
        nodes.push(Arc::new(SwarmNode::new(i, base_path.clone())?));
    }

    println!("\n[PHASE 1] Populating 1,000,000 nodes (100x100x100)...");
    let start_pop = Instant::now();
    for x in 0..100 {
        for y in 0..100 { 
            for z in 0..100 {
                let id = (x * 10000 + y * 100 + z) as u64;
                let pos = Vec3::new(x as f32 * 100.0, y as f32 * 100.0, z as f32 * 100.0);
                let chunk_id = memoria_spatial_core::chunk::ChunkId::new(x, y, z);
                let mut block = VoxelBlock::new(chunk_id);
                block.add_node(VoxelNode { id, x: pos.x, y: pos.y, z: pos.z, community_id: (x+y+z) as u32, properties: std::collections::HashMap::new() });
                nodes[0].handle_block_update(block);
            }
        }
    }
    println!("  ✅ Populated in {:?}", start_pop.elapsed());

    // 2. Byzantine Injection
    println!("\n[PHASE 2] Byzantine Injection (100 blocks)...");
    for i in 0..100 {
        let mut b = VoxelBlock::new(memoria_spatial_core::chunk::ChunkId::new(i, 99, 99));
        b.metadata.trust_score = -1.0;
        nodes[0].handle_block_update(b);
    }

    // 3. APPLY MODE LOGIC
    if mode == "cold-reopen" {
        println!("\n[PHASE 3] PERFORMING FULL STACK REOPEN (Drop -> Disk Sync -> Re-Init)...");
        drop(nodes); // Destroy all instances, closing mmaps and WALs
        
        // Wait for OS handles to clear
        std::thread::sleep(std::time::Duration::from_millis(500));
        
        // Re-spawn Node 1 from scratch
        let node_1 = Arc::new(SwarmNode::new(1, base_path.clone())?);
        
        println!("  - Resident block map size: {}", node_1.blocks.read().len());
        assert_eq!(node_1.blocks.read().len(), 0, "Audit Failed: Resident blocks found after reopen!");
        println!("  - Storage manager nodes: {}", node_1.persistent_store.storage_manager.node_count());
        
        run_benchmarks(node_1, "cold_reopen")?;
    } else {
        println!("\n[PHASE 3] RUNNING WARM CACHE BENCHMARK...");
        let node_1 = nodes.remove(0);
        println!("  - Resident block map size: {}", node_1.blocks.read().len());
        run_benchmarks(node_1, "warm")?;
    }

    Ok(())
}

fn run_benchmarks(node: Arc<SwarmNode>, cache_state: &str) -> anyhow::Result<()> {
    // Pathfinding Stress Test (10 iterations)
    println!("\n[PHASE 4] G3-A* Persistent Pathfinding (10 iterations)...");
    let mut path_durations = Vec::new();
    let start_pos = Vec3::new(10.0, 10.0, 10.0);
    let goal_pos = Vec3::new(9500.0, 9500.0, 9500.0);

    for _ in 0..10 {
        if cache_state == "cold_reopen" { node.clear_cache(); }
        let start = Instant::now();
        let _ = g3_a_star_persistent(&node, start_pos, goal_pos, 0.5);
        path_durations.push(start.elapsed().as_micros());
    }
    let avg_path = path_durations.iter().sum::<u128>() / 10;

    // Lookup P99 Stress Test (1,000 random voxels)
    println!("\n[PHASE 5] Measuring P99 lookup latency (1,000 samples)...");
    let mut latencies = Vec::new();
    for _ in 0..1000 {
        let chunk = memoria_spatial_core::chunk::ChunkId::new(rand::random::<i32>() % 100, rand::random::<i32>() % 100, rand::random::<i32>() % 100);
        let start = Instant::now();
        let _ = node.get_block(&chunk);
        latencies.push(start.elapsed().as_nanos() as f64);
    }
    latencies.sort_by(|a, b| a.partial_cmp(b).unwrap());

    // Export JSON
    let p99 = latencies[(latencies.len() as f32 * 0.99) as usize];
    let results = json!({
        "audit_version": "1.3.0-final",
        "nodes": 1000000,
        "cache_state": cache_state,
        "pathfinding_avg_us": avg_path,
        "lookup_p99_ns": p99,
        "benchmark_iterations": 10
    });
    let filename = format!("../../results/audit_{}.json", cache_state);
    std::fs::write(&filename, serde_json::to_string_pretty(&results)?)?;
    println!("\n💾 Audit artifact saved to {}", filename);

    // Telemetry Report
    println!("\n--- AUDIT TELEMETRY REPORT ---");
    println!("| Disk Reads | Disk Writes | Gossip Recv | Malicious Blocked | Cache Hits |");
    println!("|------------|-------------|-------------|-------------------|------------|");
    println!(
        "| {:<10} | {:<11} | {:<11} | {:<17} | {:<10} |",
        node.persistent_store.storage_manager.node_reads.load(std::sync::atomic::Ordering::Relaxed),
        node.persistent_store.storage_manager.node_writes.load(std::sync::atomic::Ordering::Relaxed),
        node.telemetry.gossip_received.load(std::sync::atomic::Ordering::Relaxed),
        node.telemetry.malicious_blocked.load(std::sync::atomic::Ordering::Relaxed),
        node.telemetry.cache_hits.load(std::sync::atomic::Ordering::Relaxed),
    );

    Ok(())
}
