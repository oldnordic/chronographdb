//! Persistence Demo: Bulk Load & Query Example
//!
//! Demonstrates:
//! - Inserting 1,000 nodes with random 3D positions
//! - Creating 10,000 edges between them
//! - Running temporal + spatial queries
//! - Benchmarking persistence and query performance

use geographdb_prototype::{build_store, storage::data_structures::NodeRec};
use rand::Rng;
use std::time::Instant;
use anyhow::Result;
use glam::Vec3;

fn main() -> Result<()> {
    println!("=== GeoGraphDB Persistence Demo ===\n");

    // Set up clean environment
    std::env::set_var("GEODB_BASE_PATH", "./data/persistence_demo");
    std::env::set_var("GEODB_RESET", "1"); // Clean start

    // Phase 1: Bulk Insert
    println!("Phase 1: Bulk Insert");
    println!("-------------------");

    let start_build = Instant::now();
    let mut store = build_store()?;
    println!("✓ Store initialized in {:?}", start_build.elapsed());

    // Insert 1,000 nodes with random 3D positions
    const NUM_NODES: usize = 1_000;
    const NUM_EDGES: usize = 10_000;
    const WORLD_SIZE: f32 = 1000.0;

    let mut rng = rand::thread_rng();
    let mut node_ids = Vec::with_capacity(NUM_NODES);

    println!("\nInserting {} nodes...", NUM_NODES);
    let start_nodes = Instant::now();

    for i in 0..NUM_NODES {
        let x = rng.gen_range(-WORLD_SIZE..WORLD_SIZE);
        let y = rng.gen_range(-WORLD_SIZE..WORLD_SIZE);
        let z = rng.gen_range(-WORLD_SIZE..WORLD_SIZE);

        let node = NodeRec {
            id: i as u64,
            x,
            y,
            z,
            edge_off: 0,
            edge_len: 0,
            morton_code: 0,
            flags: 0,
            begin_ts: 1000,
            end_ts: u64::MAX,
            visibility: 0, // VERSION_COMMITTED
        };

        store.write_node_raw(&node)?;
        node_ids.push(i as u64);

        if (i + 1) % 100 == 0 {
            print!("\r  Progress: {}/{}", i + 1, NUM_NODES);
            std::io::Write::flush(&mut std::io::stdout())?;
        }
    }

    println!("\n✓ {} nodes inserted in {:?}", NUM_NODES, start_nodes.elapsed());

    // Insert 10,000 edges with random connections
    println!("\nInserting {} edges...", NUM_EDGES);
    let start_edges = Instant::now();

    for i in 0..NUM_EDGES {
        let src = node_ids[rng.gen_range(0..NUM_NODES)];
        let dst = node_ids[rng.gen_range(0..NUM_NODES)];

        if src != dst {
            let weight = rng.gen_range(0.1..1.0);
            store.add_edge(src, dst, weight)?;
        }

        if (i + 1) % 1000 == 0 {
            print!("\r  Progress: {}/{}", i + 1, NUM_EDGES);
            std::io::Write::flush(&mut std::io::stdout())?;
        }
    }

    println!("\n✓ {} edges inserted in {:?}", NUM_EDGES, start_edges.elapsed());

    // Phase 2: Spatial Queries (use octree query_sphere)
    println!("\n\nPhase 2: Spatial Queries");
    println!("------------------------");

    let query_center = Vec3::new(0.0, 0.0, 0.0);
    let query_radius = 200.0;

    println!("\nQuerying nodes within radius {} of ({}, {}, {})...",
        query_radius, query_center.x, query_center.y, query_center.z);
    let start_spatial = Instant::now();

    let spatial_results = store.octree.query_sphere(query_center, query_radius);
    let spatial_time = start_spatial.elapsed();

    println!("✓ Found {} nodes in {:?}", spatial_results.len(), spatial_time);
    if !spatial_results.is_empty() {
        println!("  Average: {:.2} µs per result",
            spatial_time.as_micros() as f64 / spatial_results.len() as f64);
    }

    // Show sample results
    println!("\nSample spatial results (first 5):");
    for (i, node_point) in spatial_results.iter().take(5).enumerate() {
        let dist = query_center.distance(Vec3::new(node_point.x, node_point.y, node_point.z));
        println!("  {}. Node {} at ({:.1}, {:.1}, {:.1}) - distance: {:.1}",
            i + 1, node_point.id, node_point.x, node_point.y, node_point.z, dist);
    }

    // Phase 3: Spatiotemporal Queries
    println!("\n\nPhase 3: Spatiotemporal Queries");
    println!("-------------------------------");

    let start_ts = 900;
    let end_ts = 1100;

    println!("\nQuerying nodes within spatial sphere (radius {}) and time range [{}, {})...",
        query_radius, start_ts, end_ts);
    let start_spatiotemporal = Instant::now();

    let spatiotemporal_results = store.query_nodes_temporal_spatial(
        query_center,
        query_radius,
        start_ts,
        end_ts,
    )?;
    let spatiotemporal_time = start_spatiotemporal.elapsed();

    println!("✓ Found {} spatiotemporal results in {:?}",
        spatiotemporal_results.len(), spatiotemporal_time);
    if !spatiotemporal_results.is_empty() {
        println!("  Average: {:.2} µs per result",
            spatiotemporal_time.as_micros() as f64 / spatiotemporal_results.len() as f64);
    }

    // Show sample results
    println!("\nSample spatiotemporal results (first 5):");
    for (i, node) in spatiotemporal_results.iter().take(5).enumerate() {
        println!("  {}. Node {} at ({:.1}, {:.1}, {:.1}) - timestamp: {}",
            i + 1, node.id, node.x, node.y, node.z, node.begin_ts);
    }

    // Phase 4: k-NN Queries
    println!("\n\nPhase 4: k-NN Queries");
    println!("---------------------");

    let query_point = Vec3::new(50.0, 50.0, 50.0);
    let k = 10;

    println!("\nFinding {} nearest neighbors to ({}, {}, {})...",
        k, query_point.x, query_point.y, query_point.z);
    let start_knn = Instant::now();

    let knn_results = store.knn_query(query_point, k);
    let knn_time = start_knn.elapsed();

    println!("✓ Found {} nearest neighbors in {:?}", knn_results.len(), knn_time);

    // Show all k-NN results with distances
    println!("\nk-NN results:");
    for (i, node_id) in knn_results.iter().enumerate() {
        if let Ok(node) = store.storage_manager.get_node_record(*node_id) {
            let dist = query_point.distance(Vec3::new(node.x, node.y, node.z));
            println!("  {}. Node {} at ({:.1}, {:.1}, {:.1}) - distance: {:.1}",
                i + 1, node.id, node.x, node.y, node.z, dist);
        }
    }

    // Phase 5: Edge Queries
    println!("\n\nPhase 5: Edge Queries");
    println!("---------------------");

    if !node_ids.is_empty() {
        let src_id = node_ids[0];
        println!("\nQuerying edges from node {}...", src_id);
        let start_edge = Instant::now();

        if let Ok(src_node) = store.storage_manager.get_node_record(src_id) {
            let edges = store.edges_for(&src_node);
            let edge_time = start_edge.elapsed();

            println!("✓ Found {} edges in {:?}", edges.len(), edge_time);

            // Show sample edges
            println!("\nSample edges (first 5):");
            for (i, edge) in edges.iter().take(5).enumerate() {
                println!("  {}. {} -> {} (weight: {:.2})",
                    i + 1, src_id, edge.dst, edge.w);
            }
        }
    }

    // Summary
    println!("\n\n=== Performance Summary ===");
    println!("Store initialization: {:?}", start_build.elapsed());
    println!("Node insertion ({} nodes): {:?} ({:.0} nodes/sec)",
        NUM_NODES, start_nodes.elapsed(),
        NUM_NODES as f64 / start_nodes.elapsed().as_secs_f64());
    println!("Edge insertion ({} edges): {:?} ({:.0} edges/sec)",
        NUM_EDGES, start_edges.elapsed(),
        NUM_EDGES as f64 / start_edges.elapsed().as_secs_f64());
    println!("\nQuery Performance:");
    println!("  Spatial query: {:?} ({} results)", spatial_time, spatial_results.len());
    println!("  k-NN query (k={}): {:?}", k, knn_time);
    println!("  Spatiotemporal query: {:?} ({} results)",
        spatiotemporal_time, spatiotemporal_results.len());

    println!("\n✓ Demo complete! Data persisted to ./data/persistence_demo/");
    println!("  Rerun without GEODB_RESET=1 to query existing data\n");

    Ok(())
}
