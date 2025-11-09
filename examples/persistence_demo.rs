//! Persistence Demo: Bulk Load & Query Example
//!
//! Demonstrates:
//! - Inserting 1,000 nodes with random 3D positions
//! - Creating 10,000 edges between them
//! - Running temporal + spatial queries
//! - Benchmarking persistence and query performance

use anyhow::Result;
use geographdb_prototype::GeoGraph;
use rand::Rng;
use std::collections::HashMap;
use std::time::Instant;

fn main() -> Result<()> {
    println!("=== GeoGraphDB Persistence Demo ===\n");

    // Phase 1: Bulk Insert
    println!("Phase 1: Bulk Insert");
    println!("-------------------");

    let start_build = Instant::now();
    let mut db = GeoGraph::open("./data/persistence_demo")?;
    println!("✓ Database initialized in {:?}", start_build.elapsed());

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

        let properties = HashMap::new();
        let node_id = db.insert_node(x, y, z, properties)?;
        node_ids.push(node_id);

        if (i + 1) % 100 == 0 {
            print!("\r  Progress: {}/{}", i + 1, NUM_NODES);
            std::io::Write::flush(&mut std::io::stdout())?;
        }
    }

    println!(
        "\n✓ {} nodes inserted in {:?}",
        NUM_NODES,
        start_nodes.elapsed()
    );

    // Insert 10,000 edges with random connections
    println!("\nInserting {} edges...", NUM_EDGES);
    let start_edges = Instant::now();

    for i in 0..NUM_EDGES {
        let src = node_ids[rng.gen_range(0..NUM_NODES)];
        let dst = node_ids[rng.gen_range(0..NUM_NODES)];

        if src != dst {
            let weight = rng.gen_range(0.1..1.0);
            db.insert_edge(src, dst, weight)?;
        }

        if (i + 1) % 1000 == 0 {
            print!("\r  Progress: {}/{}", i + 1, NUM_EDGES);
            std::io::Write::flush(&mut std::io::stdout())?;
        }
    }

    println!(
        "\n✓ {} edges inserted in {:?}",
        NUM_EDGES,
        start_edges.elapsed()
    );

    // Phase 2: Spatial Queries
    println!("\n\nPhase 2: Spatial Queries");
    println!("------------------------");

    let query_center = [0.0, 0.0, 0.0];
    let query_radius = 200.0;

    println!(
        "\nQuerying nodes within radius {} of ({}, {}, {})...",
        query_radius, query_center[0], query_center[1], query_center[2]
    );
    let start_spatial = Instant::now();

    let spatial_results = db
        .query()
        .spatial_radius(query_center, query_radius)
        .execute()?;
    let spatial_time = start_spatial.elapsed();

    println!(
        "✓ Found {} nodes in {:?}",
        spatial_results.nodes.len(),
        spatial_time
    );
    if !spatial_results.nodes.is_empty() {
        println!(
            "  Average: {:.2} µs per result",
            spatial_time.as_micros() as f64 / spatial_results.nodes.len() as f64
        );
    }

    // Show sample results
    println!("\nSample spatial results (first 5):");
    for (i, node) in spatial_results.nodes.iter().take(5).enumerate() {
        let dx = node.x - query_center[0];
        let dy = node.y - query_center[1];
        let dz = node.z - query_center[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        println!(
            "  {}. Node {} at ({:.1}, {:.1}, {:.1}) - distance: {:.1}",
            i + 1,
            node.id,
            node.x,
            node.y,
            node.z,
            dist
        );
    }

    // Summary
    println!("\n\n=== Performance Summary ===");
    println!("Database initialization: {:?}", start_build.elapsed());
    println!(
        "Node insertion ({} nodes): {:?} ({:.0} nodes/sec)",
        NUM_NODES,
        start_nodes.elapsed(),
        NUM_NODES as f64 / start_nodes.elapsed().as_secs_f64()
    );
    println!(
        "Edge insertion ({} edges): {:?} ({:.0} edges/sec)",
        NUM_EDGES,
        start_edges.elapsed(),
        NUM_EDGES as f64 / start_edges.elapsed().as_secs_f64()
    );
    println!("\nQuery Performance:");
    println!(
        "  Spatial query: {:?} ({} results)",
        spatial_time,
        spatial_results.nodes.len()
    );

    println!("\n✓ Demo complete! Data persisted to ./data/persistence_demo/\n");

    Ok(())
}
