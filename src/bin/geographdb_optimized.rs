//! GeoGraphDB Optimized Command-Line Interface
//!
//! Memory-optimized CLI for the 3D-native graph database to avoid memory starvation during benchmarks.

use clap::{Parser, Subcommand};
use geographdb_prototype::api::rebuild_octree_from_path;

#[derive(Parser)]
#[command(name = "geographdb-optimized")]
#[command(about = "Memory-optimized 3D-Native Graph Database with MVCC and Octree indexing", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run memory-optimized benchmarks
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

    /// Rebuild the octree from LSTS slices for the given database path
    RebuildOctree {
        /// Database path
        #[arg(long, default_value = "./data")]
        db_path: String,
    },
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    execute_command(cli.command)
}

fn execute_command(command: Commands) -> anyhow::Result<()> {
    match command {
        Commands::Benchmark | Commands::Demo => {
            run_optimized_benchmark_example()?;
        }
        Commands::Info => {
            println!("GeoGraphDB - 3D-Native Graph Database (Memory Optimized)");
            println!("Version: 0.1.0");
            println!("Features:");
            println!("  - Memory-optimized MVCC with epoch-based snapshot isolation");
            println!("  - Octree 3D spatial indexing (replaced R-Tree)");
            println!("  - G3-A* Geometric-Graph pathfinding");
            println!("  - VFBFS Voxel-Frontier BFS traversal");
            println!("  - OAKN Octree-Accelerated k-hop queries");
            println!("  - D3-kNN k-Nearest Neighbor with spatial pruning");
            println!("  - SSRS-3D Spatial-Submodular Representative Sets");
            println!("  - Formal verification with Kani, Dafny, Lean");
            println!("  - Lock-free concurrent operations");
            println!("  - Spatial-graph duality with Morton ordering");
            println!();
            println!("Memory Optimizations:");
            println!("  - Reduced buffer sizes to prevent memory starvation");
            println!("  - Single MVCC mode instead of multiple modes");
            println!("  - Minimal compute backends to reduce memory overhead");
        }
        Commands::Import {
            nodes,
            edges,
            db_path,
        } => {
            run_import(&nodes, edges.as_deref(), &db_path)?;
        }
        Commands::RebuildOctree { db_path } => {
            rebuild_octree_from_path(&db_path)?;
            println!("✓ Rebuilt octree for {}", db_path);
        }
    }
    Ok(())
}

// Run the optimized benchmark example to avoid memory issues
fn run_optimized_benchmark_example() -> anyhow::Result<()> {
    use geographdb_prototype::run_optimized_benchmark_demo;
    run_optimized_benchmark_demo()?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use geographdb_prototype::GeoGraph;
    use tempfile::tempdir;

    #[test]
    fn rebuild_cli_command_runs_successfully() -> anyhow::Result<()> {
        let tmp = tempdir()?;
        let db_path = tmp.path().join("cli_rebuild");
        let db_str = db_path.to_str().expect("path utf8");

        std::env::set_var("GEODB_BASE_PATH", db_str);
        std::env::set_var("GEODB_RESET", "1");

        {
            let mut db = GeoGraph::open(db_str)?;
            db.insert_node(0.0, 0.0, 0.0, std::collections::HashMap::new())?;
        }

        execute_command(Commands::RebuildOctree {
            db_path: db_str.to_string(),
        })
    }
}
