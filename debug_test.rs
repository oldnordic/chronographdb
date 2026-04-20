// Debug test to understand how node IDs are assigned
use geographdb_prototype::*;

fn main() -> anyhow::Result<()> {
    // Set up test database
    std::env::set_var("GEODB_BASE_PATH", "/tmp/geodb_debug");
    std::env::set_var("GEODB_RESET", "1");

    let mut store = build_store(None)?;
    
    println!("Adding test node with ID 999...");
    let mut node = storage::data_structures::NodeRec {
        id: 999,  // Custom ID
        x: 1.0,
        y: 2.0,
        z: 3.0,
        morton_code: 0,
        edge_off: 0,
        edge_len: 0,
        flags: 0,
        begin_ts: 0,
        end_ts: 0,
        tx_id: 0,
        visibility: 1,
        _padding: [0; 7],
    };
    
    let returned_id = store.add_test_node(node)?;
    println!("add_test_node returned ID: {}", returned_id);
    
    // Try to find the node back
    println!("Looking for node with original ID 999:");
    for i in 0..10 {
        match store.node_at(i) {
            found_node if found_node.id == 999 => {
                println!("Found node with ID 999 at index {} with x={}, y={}, z={}", i, found_node.x, found_node.y, found_node.z);
                break;
            }
            found_node if found_node.id == returned_id => {
                println!("Found node with assigned ID {} at index {} with x={}, y={}, z={}", 
                         returned_id, i, found_node.x, found_node.y, found_node.z);
            }
            _ => continue,
        }
    }
    
    Ok(())
}