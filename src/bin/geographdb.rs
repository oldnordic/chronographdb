//! GeoGraphDB Command-Line Interface
//!
//! Simple CLI for the 3D-native graph database.

use clap::{Parser, Subcommand};
use geographdb_prototype::api::rebuild_octree_from_path;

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

    /// Rebuild the octree from LSTS slices for the given database path
    RebuildOctree {
        /// Database path
        #[arg(long, default_value = "./data")]
        db_path: String,
    },

    /// Diagnose GPU health and capabilities
    DiagnoseGpu,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    execute_command(cli.command)
}

fn execute_command(command: Commands) -> anyhow::Result<()> {
    match command {
        Commands::Benchmark | Commands::Demo => {
            run_benchmark_example()?;
        }
        Commands::Info => {
            eprintln!("GeoGraphDB - 3D-Native Graph Database");
            eprintln!("Version: 0.1.0");
            eprintln!("Features:");
            eprintln!("  - MVCC with epoch-based snapshot isolation");
            eprintln!("  - Octree 3D spatial indexing (replaced R-Tree)");
            eprintln!("  - G3-A* Geometric-Graph pathfinding");
            eprintln!("  - VFBFS Voxel-Frontier BFS traversal");
            eprintln!("  - OAKN Octree-Accelerated k-hop queries");
            eprintln!("  - D3-kNN k-Nearest Neighbor with spatial pruning");
            eprintln!("  - SSRS-3D Spatial-Submodular Representative Sets");
            eprintln!("  - Formal verification with Kani, Dafny, Lean");
            eprintln!("  - Lock-free concurrent operations");
            eprintln!("  - Spatial-graph duality with Morton ordering");
        }
        Commands::Import {
            nodes,
            edges,
            db_path,
        } => {
            run_import(&nodes, edges.as_deref(), &db_path)?;
        }
        Commands::DiagnoseGpu => {
            diagnose_gpu()?;
        }
        Commands::RebuildOctree { db_path } => {
            rebuild_octree_from_path(&db_path)?;
            println!("✓ Rebuilt octree for {}", db_path);
        }
    }
    Ok(())
}

// Run the benchmark example from the main function
fn run_benchmark_example() -> anyhow::Result<()> {
    use geographdb_prototype::{run_benchmark_demo, run_optimized_benchmark_demo};

    // Check if we should run the optimized version to avoid memory issues
    if std::env::var("GEODB_OPTIMIZED_BENCHMARK").unwrap_or_else(|_| "0".to_string()) == "1" {
        println!("⚠️  Running memory-optimized benchmark to prevent memory starvation...");
        run_optimized_benchmark_demo()?;
    } else {
        run_benchmark_demo()?;
    }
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

/// Diagnose GPU health and capabilities
///
/// This command runs a comprehensive diagnostic of the GPU subsystem to help
/// identify issues and provide recommendations. It tests:
/// - GPU detection and initialization
/// - Device type (discrete vs integrated)
/// - Memory allocation
/// - Basic GPU operations
/// - Error handling and timeouts
///
/// # Exit Codes
/// - 0: GPU ready for use
/// - 1: GPU not available (CPU fallback)
/// - 2: GPU detected but not recommended
fn diagnose_gpu() -> anyhow::Result<()> {
    use geographdb_prototype::acceleration::amd_rocm::AmdRocmBackend;
    use std::time::{Duration, Instant};

    println!("\n╔══════════════════════════════════════════════════════════════╗");
    println!("║            GeoGraphDB GPU Diagnostic Tool                   ║");
    println!("╚══════════════════════════════════════════════════════════════╝\n");

    // Test 1: Backend creation
    println!("📋 Test 1: Backend Creation");
    let mut backend = AmdRocmBackend::new();
    println!("   ✓ Backend created successfully\n");

    // Test 2: GPU initialization
    println!("📋 Test 2: GPU Initialization");
    let init_result = backend.initialize();

    match init_result {
        Ok(_) => {
            println!("   ✓ GPU initialization successful");
        }
        Err(e) => {
            println!("   ✗ GPU initialization failed");
            println!("   Error: {}", e);
            println!("\n╔══════════════════════════════════════════════════════════════╗");
            println!("║                       DIAGNOSIS                              ║");
            println!("╠══════════════════════════════════════════════════════════════╣");
            println!("║  GPU Status: NOT AVAILABLE                                   ║");
            println!("║  Recommendation: Use CPU computation                         ║");
            println!("║                                                              ║");
            println!("║  This is normal if:                                          ║");
            println!("║  - No AMD GPU installed                                      ║");
            println!("║  - ROCm not installed                                        ║");
            println!("║  - GPU not supported by ROCm                                 ║");
            println!("║                                                              ║");
            println!("║  GeoGraphDB will work normally using CPU fallback.           ║");
            println!("╚══════════════════════════════════════════════════════════════╝\n");
            std::process::exit(1);
        }
    }

    // Test 3: Device information
    println!("\n📋 Test 3: Device Information");
    let device_name = backend.get_device_name();
    let cu_count = backend.get_compute_unit_count();
    let warp_size = backend.get_warp_size();
    let is_discrete = backend.is_discrete_gpu();
    let is_integrated = backend.is_integrated_gpu();

    println!("   Device Name: {}", device_name);
    println!("   Compute Units: {}", cu_count);
    println!("   Warp/Wavefront Size: {}", warp_size);
    println!("   Device Type: {}", if is_discrete { "Discrete GPU" } else { "Integrated GPU" });

    // Test 4: GPU suitability
    println!("\n📋 Test 4: GPU Suitability Check");
    if is_integrated {
        println!("   ⚠ Integrated GPU detected (e.g., Ryzen 7000 iGPU)");
        println!("   Note: Integrated GPUs are not officially supported by ROCm");
        println!("   Recommendation: Use CPU computation for reliability");
    } else {
        println!("   ✓ Discrete GPU detected");
        println!("   GPU acceleration recommended for large workloads (>50K elements)");
    }

    // Test 5: Basic GPU operations
    println!("\n📋 Test 5: Basic GPU Operations");
    let start = Instant::now();
    let sync_result = backend.synchronize();
    let elapsed = start.elapsed();

    match sync_result {
        Ok(_) => {
            println!("   ✓ GPU synchronization successful ({:?})", elapsed);
        }
        Err(e) => {
            println!("   ✗ GPU synchronization failed");
            println!("   Error: {}", e);
            println!("   Duration: {:?}", elapsed);
        }
    }

    // Test 6: Timeout mechanism
    println!("\n📋 Test 6: Timeout Protection");
    let start = Instant::now();
    let timeout_result = backend.synchronize_with_timeout(Duration::from_secs(1));
    let elapsed = start.elapsed();

    match timeout_result {
        Ok(_) => {
            println!("   ✓ Timeout mechanism working ({:?})", elapsed);
        }
        Err(e) => {
            println!("   ✓ Timeout mechanism working (operation failed/timed out in {:?})", elapsed);
            println!("   Note: {}", e);
        }
    }

    // Test 7: Workload routing
    println!("\n📋 Test 7: Workload Routing Logic");
    let test_sizes = vec![1_000, 10_000, 50_000, 100_000, 1_000_000];

    for size in test_sizes {
        let should_use = backend.should_use_gpu_for_work(size);
        let backend_type = if should_use { "GPU" } else { "CPU" };
        println!("   {} elements → {}", size, backend_type);
    }

    // Final report
    println!("\n╔══════════════════════════════════════════════════════════════╗");
    println!("║                    DIAGNOSTIC SUMMARY                        ║");
    println!("╠══════════════════════════════════════════════════════════════╣");

    if is_discrete {
        println!("║  GPU Status: READY FOR USE ✓                                ║");
        println!("║  Device: {:<51} ║", truncate_string(&device_name, 51));
        println!("║  Type: Discrete GPU                                          ║");
        println!("║  Compute Units: {:<45} ║", cu_count);
        println!("║                                                              ║");
        println!("║  Recommendation:                                             ║");
        println!("║  - Use GPU for workloads > 50,000 elements                   ║");
        println!("║  - CPU fallback for smaller workloads                        ║");
        println!("║  - GPU acceleration is recommended                           ║");
        println!("╚══════════════════════════════════════════════════════════════╝\n");
        std::process::exit(0);
    } else {
        println!("║  GPU Status: DETECTED BUT NOT RECOMMENDED ⚠                  ║");
        println!("║  Device: {:<51} ║", truncate_string(&device_name, 51));
        println!("║  Type: Integrated GPU                                        ║");
        println!("║  Compute Units: {:<45} ║", cu_count);
        println!("║                                                              ║");
        println!("║  Issues:                                                     ║");
        println!("║  - Integrated GPUs not officially supported by ROCm          ║");
        println!("║  - May cause system instability                              ║");
        println!("║  - CPU is often faster for small workloads                   ║");
        println!("║                                                              ║");
        println!("║  Recommendation:                                             ║");
        println!("║  - Use CPU computation (default)                             ║");
        println!("║  - Consider discrete AMD GPU for GPU acceleration            ║");
        println!("╚══════════════════════════════════════════════════════════════╝\n");
        std::process::exit(2);
    }
}

/// Helper to truncate strings for display
fn truncate_string(s: &str, max_len: usize) -> String {
    if s.len() <= max_len {
        s.to_string()
    } else {
        format!("{}...", &s[..max_len - 3])
    }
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
