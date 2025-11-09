//! Example demonstrating the GeoGraphDB public API.

use geographdb_prototype::GeoGraph;
use std::collections::HashMap;

fn main() -> anyhow::Result<()> {
    // Open database (will create if doesn't exist)
    let mut db = GeoGraph::open("./data/cities_example")?;

    println!("🌍 GeoGraphDB API Example\n");

    // Insert cities as nodes (lat, lon converted to x, y for simplicity)
    println!("Inserting cities...");
    let paris = db.insert_node(48.8566, 2.3522, 0.0, HashMap::new())?;
    let berlin = db.insert_node(52.5200, 13.4050, 0.0, HashMap::new())?;
    let london = db.insert_node(51.5074, -0.1278, 0.0, HashMap::new())?;

    println!("  ✓ Paris:  ID {}", paris);
    println!("  ✓ Berlin: ID {}", berlin);
    println!("  ✓ London: ID {}", london);

    // Create edges (flight routes)
    println!("\nCreating flight routes...");
    db.insert_edge(paris, berlin, 878.0)?; // 878 km
    db.insert_edge(berlin, london, 932.0)?; // 932 km
    db.insert_edge(paris, london, 344.0)?; // 344 km
    println!("  ✓ Paris → Berlin (878 km)");
    println!("  ✓ Berlin → London (932 km)");
    println!("  ✓ Paris → London (344 km)");

    // Query nodes in spatial radius around Paris
    println!("\n🔍 Spatial Query: Cities within 1000 km of Paris");
    let results = db
        .query()
        .spatial_radius([48.8566, 2.3522, 0.0], 1000.0)
        .execute()?;

    println!("  Found {} cities:", results.nodes.len());
    for node in &results.nodes {
        println!(
            "    • Node {} at ({:.2}, {:.2}, {:.2})",
            node.id, node.x, node.y, node.z
        );
    }

    // Database stats
    println!("\n📊 Database Statistics:");
    println!("  Total nodes: {}", db.node_count());
    println!("  Total edges: {}", db.edge_count());

    println!("\n✅ Example complete!");
    Ok(())
}
