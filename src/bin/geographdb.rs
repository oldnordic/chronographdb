//! GeoGraphDB Command-Line Interface
//!
//! Simple CLI for the 3D-native graph database.

#![allow(unused)]

use clap::{Parser, Subcommand};
use std::io::{self, Write};

#[derive(Parser)]
#[command(name = "geographdb")]
#[command(about = "3D-Native Graph Database with MVCC and Octree indexing", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run all GeoGraphDB algorithms benchmark
    Benchmark,

    /// Show system information
    Info,

    /// Interactive demo mode
    Demo,

    /// Import data from CSV files
    Import {
        /// Path to nodes CSV file
        #[arg(long)]
        nodes: String,
        /// Path to edges CSV file (optional)
        #[arg(long)]
        edges: Option<String>,
        /// Database path
        #[arg(long, default_value = "./data/imported")]
        db_path: String,
    },
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Benchmark | Commands::Demo => {
            run_benchmark_example()?;
        }
        Commands::Info => {
            println!("GeoGraphDB - 3D-Native Graph Database");
            println!("Version: 0.1.0");
            println!("Features:");
            println!("  - MVCC with epoch-based snapshot isolation");
            println!("  - Octree 3D spatial indexing (replaced R-Tree)");
            println!("  - G3-A* Geometric-Graph pathfinding");
            println!("  - VFBFS Voxel-Frontier BFS traversal");
            println!("  - OAKN Octree-Accelerated k-hop queries");
            println!("  - D3-kNN k-Nearest Neighbor with spatial pruning");
            println!("  - SSRS-3D Spatial-Submodular Representative Sets");
            println!("  - Formal verification with Kani, Dafny, Lean");
            println!("  - Lock-free concurrent operations");
            println!("  - Spatial-graph duality with Morton ordering");
        }
        Commands::Import {
            nodes,
            edges,
            db_path,
        } => {
            run_import(&nodes, edges.as_deref(), &db_path)?;
        }
    }

    Ok(())
}

// Run the benchmark example from the main function
fn run_benchmark_example() -> anyhow::Result<()> {
    use geographdb_prototype::run_benchmark_demo;
    run_benchmark_demo()?;
    Ok(())
}

fn run_import(nodes_path: &str, edges_path: Option<&str>, db_path: &str) -> anyhow::Result<()> {
    use geographdb_prototype::GeoGraph;

    println!("📊 GeoGraphDB CSV Import");
    println!("Database: {}", db_path);
    println!();

    // Open database
    let mut db = GeoGraph::open(db_path)?;

    // Import nodes
    println!("📥 Importing nodes from {}...", nodes_path);
    let start = std::time::Instant::now();
    let node_count = db.import_nodes_csv(nodes_path)?;
    let nodes_elapsed = start.elapsed();
    println!("  ✓ Imported {} nodes in {:?}", node_count, nodes_elapsed);

    // Import edges if provided
    if let Some(edges_path) = edges_path {
        println!("\n📥 Importing edges from {}...", edges_path);
        let start = std::time::Instant::now();
        let edge_count = db.import_edges_csv(edges_path)?;
        let edges_elapsed = start.elapsed();
        println!("  ✓ Imported {} edges in {:?}", edge_count, edges_elapsed);
    }

    println!("\n✅ Import complete!");
    Ok(())
}
