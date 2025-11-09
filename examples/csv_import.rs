//! Example demonstrating CSV bulk import.

use geographdb_prototype::GeoGraph;
use std::fs;
use std::io::Write;

fn main() -> anyhow::Result<()> {
    println!("📊 GeoGraphDB CSV Import Example\n");

    // Create sample CSV files
    create_sample_data()?;

    // Open database
    let mut db = GeoGraph::open("./data/csv_import_example")?;

    // Import nodes
    println!("📥 Importing nodes from CSV...");
    let node_count = db.import_nodes_csv("./data/sample_nodes.csv")?;
    println!("  ✓ Imported {} nodes", node_count);

    // Import edges
    println!("\n📥 Importing edges from CSV...");
    let edge_count = db.import_edges_csv("./data/sample_edges.csv")?;
    println!("  ✓ Imported {} edges", edge_count);

    // Query imported data
    println!("\n🔍 Querying imported data...");
    let results = db
        .query()
        .spatial_radius([48.8566, 2.3522, 0.0], 2000.0)
        .execute()?;

    println!(
        "  Found {} nodes within 2000km of Paris:",
        results.nodes.len()
    );
    for node in results.nodes.iter().take(5) {
        println!(
            "    • Node {} at ({:.2}, {:.2}, {:.2})",
            node.id, node.x, node.y, node.z
        );
    }

    println!("\n✅ Import complete!");
    println!("   Total nodes: {}", node_count);
    println!("   Total edges: {}", edge_count);

    Ok(())
}

fn create_sample_data() -> anyhow::Result<()> {
    fs::create_dir_all("./data")?;

    // Create nodes CSV
    let mut nodes_file = fs::File::create("./data/sample_nodes.csv")?;
    writeln!(nodes_file, "id,x,y,z")?;
    writeln!(nodes_file, "1,48.8566,2.3522,0.0")?; // Paris
    writeln!(nodes_file, "2,52.5200,13.4050,0.0")?; // Berlin
    writeln!(nodes_file, "3,51.5074,-0.1278,0.0")?; // London
    writeln!(nodes_file, "4,41.9028,12.4964,0.0")?; // Rome
    writeln!(nodes_file, "5,40.4168,-3.7038,0.0")?; // Madrid
    writeln!(nodes_file, "6,59.3293,18.0686,0.0")?; // Stockholm
    writeln!(nodes_file, "7,55.7558,37.6173,0.0")?; // Moscow

    // Create edges CSV
    let mut edges_file = fs::File::create("./data/sample_edges.csv")?;
    writeln!(edges_file, "src,dst,weight")?;
    writeln!(edges_file, "1,2,878.0")?; // Paris-Berlin
    writeln!(edges_file, "1,3,344.0")?; // Paris-London
    writeln!(edges_file, "2,3,932.0")?; // Berlin-London
    writeln!(edges_file, "1,4,1105.0")?; // Paris-Rome
    writeln!(edges_file, "1,5,1054.0")?; // Paris-Madrid
    writeln!(edges_file, "2,6,812.0")?; // Berlin-Stockholm
    writeln!(edges_file, "6,7,1264.0")?; // Stockholm-Moscow

    Ok(())
}
