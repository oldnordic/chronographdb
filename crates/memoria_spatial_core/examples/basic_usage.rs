//! Basic usage example for memoria_spatial_core

use memoria_spatial_core::{
    chunk_for_node, ChunkConfig, ChunkId, ChunkIndex,
    ChunkNodeData, ChunkPhysicalLayout, NodePoint,
};

fn main() {
    println!("memoria_spatial_core version: {}", memoria_spatial_core::VERSION);
    println!();

    // Create sample nodes
    let nodes = vec![
        NodePoint::new(1, 10.0, 20.0, 30.0),
        NodePoint::new(2, 15.0, 25.0, 35.0),
        NodePoint::new(3, 100.0, 200.0, 300.0),
        NodePoint::new(4, 105.0, 205.0, 305.0),
    ];

    println!("Created {} nodes", nodes.len());

    // Build chunk index
    let config = ChunkConfig::default();
    let chunk_index = ChunkIndex::from_nodes(&nodes, config);
    println!("Built chunk index: {:?}", chunk_index.statistics());

    // Show chunk assignments
    for node in &nodes {
        let chunk_id = chunk_for_node(node, config.chunk_size);
        println!(
            "  Node {} at ({}, {}, {}) -> Chunk({}, {}, {})",
            node.id, node.x, node.y, node.z, chunk_id.x, chunk_id.y, chunk_id.z
        );
    }

    // Build physical layout
    let physical = ChunkPhysicalLayout::from_chunk_index(&chunk_index);
    println!("\nBuilt physical layout: {:?}", physical.stats());

    // Build node data colocation
    let node_data = ChunkNodeData::from_nodes(&nodes, |_| 0, config);
    println!("Built node data: {:?}", node_data.stats());

    // Demonstrate chunk query
    let chunk_0_0_0 = ChunkId::new(0, 0, 0);
    let nodes_in_chunk = chunk_index.get_nodes_in_chunk(chunk_0_0_0);
    println!("\nNodes in chunk (0, 0, 0): {:?}", nodes_in_chunk);

    println!("\nExample complete.");
}
