//! GeoGraphDB FFI - C-compatible bindings for Python integration
//! 
//! This crate provides a minimal FFI layer for using GeoGraphDB from Python.
//! It exposes core functionality: spatial indexing, graph traversal, and temporal queries.

// Force use of system allocator for compatibility with Python
use std::alloc::System;
#[global_allocator]
static GLOBAL: System = System;

use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr::null_mut;
use std::slice;

use geographdb_prototype::{
    api::{GeoGraph, Node, QueryResults},
    spatial::octree::BoundingBox,
};
use glam::Vec3;

// ============================================================================
// Error Handling
// ============================================================================

thread_local! {
    static LAST_ERROR: std::cell::RefCell<Option<String>> = std::cell::RefCell::new(None);
}

fn set_error(msg: String) {
    LAST_ERROR.with(|e| *e.borrow_mut() = Some(msg));
}

/// Get the last error message (caller must free with geodb_free_string)
#[no_mangle]
pub extern "C" fn geodb_last_error() -> *mut c_char {
    LAST_ERROR.with(|e| {
        match e.borrow().as_ref() {
            Some(msg) => CString::new(msg.clone()).unwrap_or_default().into_raw(),
            None => null_mut(),
        }
    })
}

/// Free a string returned by the FFI
#[no_mangle]
pub extern "C" fn geodb_free_string(s: *mut c_char) {
    if !s.is_null() {
        unsafe { CString::from_raw(s) };
    }
}

// ============================================================================
// Database Handle
// ============================================================================

/// Opaque handle to a GeoGraphDB instance
pub struct GeoDbHandle {
    graph: GeoGraph,
}

/// Open or create a GeoGraphDB database at the given path
/// 
/// Returns a handle that must be freed with geodb_free_db
#[no_mangle]
pub extern "C" fn geodb_open(path: *const c_char) -> *mut GeoDbHandle {
    if path.is_null() {
        set_error("Null path".to_string());
        return null_mut();
    }
    
    let path_str = unsafe {
        match CStr::from_ptr(path).to_str() {
            Ok(s) => s,
            Err(_) => {
                set_error("Invalid UTF-8 path".to_string());
                return null_mut();
            }
        }
    };
    
    match GeoGraph::open(path_str) {
        Ok(graph) => {
            let handle = Box::new(GeoDbHandle { graph });
            Box::into_raw(handle)
        }
        Err(e) => {
            set_error(format!("Failed to open database: {}", e));
            null_mut()
        }
    }
}

/// Free a database handle
#[no_mangle]
pub extern "C" fn geodb_free_db(db: *mut GeoDbHandle) {
    if !db.is_null() {
        unsafe {
            let _ = Box::from_raw(db);
        }
    }
}

/// Save all manifests and sync to disk
#[no_mangle]
pub extern "C" fn geodb_sync(db: *mut GeoDbHandle) -> i32 {
    if db.is_null() {
        set_error("Null database handle".to_string());
        return -1;
    }
    
    let db = unsafe { &*db };
    match db.graph.save_manifests() {
        Ok(_) => 0,
        Err(e) => {
            set_error(format!("Sync failed: {}", e));
            -1
        }
    }
}

// ============================================================================
// Node Operations
// ============================================================================

/// Represents a node in the graph with 3D position
#[repr(C)]
pub struct GeoNode {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// Insert a node into the database
/// 
/// Returns the node ID (0 on error)
#[no_mangle]
pub extern "C" fn geodb_insert_node(
    db: *mut GeoDbHandle,
    x: f32,
    y: f32,
    z: f32,
) -> u64 {
    if db.is_null() {
        set_error("Null database handle".to_string());
        return 0;
    }
    
    let db = unsafe { &mut *db };
    
    match db.graph.insert_node(x, y, z, std::collections::HashMap::new()) {
        Ok(id) => id,
        Err(e) => {
            set_error(format!("Failed to insert node: {}", e));
            0
        }
    }
}

/// Get node count
#[no_mangle]
pub extern "C" fn geodb_node_count(db: *mut GeoDbHandle) -> u64 {
    if db.is_null() {
        return 0;
    }
    let db = unsafe { &*db };
    db.graph.node_count() as u64
}

/// Get edge count  
#[no_mangle]
pub extern "C" fn geodb_edge_count(db: *mut GeoDbHandle) -> u64 {
    if db.is_null() {
        return 0;
    }
    let db = unsafe { &*db };
    db.graph.edge_count() as u64
}

// ============================================================================
// Edge Operations
// ============================================================================

/// Insert an edge between two nodes
#[no_mangle]
pub extern "C" fn geodb_insert_edge(
    db: *mut GeoDbHandle,
    src: u64,
    dst: u64,
    weight: f32,
) -> i32 {
    if db.is_null() {
        set_error("Null database handle".to_string());
        return -1;
    }
    
    let db = unsafe { &mut *db };
    
    match db.graph.insert_edge(src, dst, weight) {
        Ok(_) => 0,
        Err(e) => {
            set_error(format!("Failed to insert edge: {}", e));
            -1
        }
    }
}

// ============================================================================
// Spatial Queries
// ============================================================================

/// Result array for spatial queries
#[repr(C)]
pub struct GeoNodeArray {
    pub nodes: *mut GeoNode,
    pub len: usize,
}

/// Free a node array returned by query functions
#[no_mangle]
pub extern "C" fn geodb_free_node_array(arr: GeoNodeArray) {
    if !arr.nodes.is_null() && arr.len > 0 {
        unsafe {
            // Reconstruct the vector and let it drop
            let _ = Vec::from_raw_parts(arr.nodes, arr.len, arr.len);
        }
    }
}

// ============================================================================
// Edge Query Structures
// ============================================================================

/// Represents an edge in the graph
#[repr(C)]
pub struct GeoEdge {
    pub src_id: u64,
    pub dst_id: u64,
    pub weight: f32,
}

/// Result array for edge queries
#[repr(C)]
pub struct GeoEdgeArray {
    pub edges: *mut GeoEdge,
    pub len: usize,
}

/// Free an edge array returned by query functions
#[no_mangle]
pub extern "C" fn geodb_free_edge_array(arr: GeoEdgeArray) {
    if !arr.edges.is_null() && arr.len > 0 {
        unsafe {
            // Reconstruct the vector and let it drop
            let _ = Vec::from_raw_parts(arr.edges, arr.len, arr.len);
        }
    }
}

// ============================================================================
// K-Hop Traversal Structures
// ============================================================================

/// Node with traversal distance (hop count)
#[repr(C)]
pub struct GeoNodeWithDistance {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub hop_distance: u32,
}

/// Result array for k-hop traversal
#[repr(C)]
pub struct GeoNodeWithDistanceArray {
    pub nodes: *mut GeoNodeWithDistance,
    pub len: usize,
}

/// Free a node-with-distance array
#[no_mangle]
pub extern "C" fn geodb_free_node_distance_array(arr: GeoNodeWithDistanceArray) {
    if !arr.nodes.is_null() && arr.len > 0 {
        unsafe {
            let _ = Vec::from_raw_parts(arr.nodes, arr.len, arr.len);
        }
    }
}

/// K-hop neighborhood traversal
///
/// Starting from seed_node_id, traverse up to max_hops edges.
/// Returns all nodes within k hops with their hop distance from seed.
///
/// # Arguments
/// * db - Database handle
/// * seed_node_id - Starting node
/// * max_hops - Maximum number of hops to traverse
/// * max_nodes - Maximum nodes to return (safety limit)
///
/// # Returns
/// Array of nodes with hop distances (caller must free with geodb_free_node_distance_array)
#[no_mangle]
pub extern "C" fn geodb_k_hop_traversal(
    db: *mut GeoDbHandle,
    seed_node_id: u64,
    max_hops: usize,
    max_nodes: usize,
) -> GeoNodeWithDistanceArray {
    if db.is_null() {
        set_error("Null database handle".to_string());
        return GeoNodeWithDistanceArray { nodes: null_mut(), len: 0 };
    }
    
    let db = unsafe { &*db };
    
    // BFS traversal
    use std::collections::{VecDeque, HashSet};
    
    let mut visited: HashSet<u64> = HashSet::new();
    let mut queue: VecDeque<(u64, u32)> = VecDeque::new();  // (node_id, hop_distance)
    let mut result: Vec<GeoNodeWithDistance> = Vec::new();
    
    // Get seed node position
    let seed_pos = match db.graph.get_node_position(seed_node_id) {
        Ok((x, y, z)) => (x, y, z),
        Err(_) => (0.0, 0.0, 0.0),
    };
    
    // Start BFS
    queue.push_back((seed_node_id, 0));
    visited.insert(seed_node_id);
    result.push(GeoNodeWithDistance {
        id: seed_node_id,
        x: seed_pos.0,
        y: seed_pos.1,
        z: seed_pos.2,
        hop_distance: 0,
    });
    
    while let Some((current_id, current_hop)) = queue.pop_front() {
        // Stop if we've reached max_hops
        if current_hop >= max_hops as u32 {
            continue;
        }
        
        // Stop if we've collected enough nodes
        if result.len() >= max_nodes {
            break;
        }
        
        // Get outgoing edges
        match db.graph.get_outgoing_edges(current_id) {
            Ok(edges) => {
                for (dst_id, _weight) in edges {
                    if visited.insert(dst_id) {
                        // Get destination node position
                        let pos = match db.graph.get_node_position(dst_id) {
                            Ok((x, y, z)) => (x, y, z),
                            Err(_) => (0.0, 0.0, 0.0),
                        };
                        
                        result.push(GeoNodeWithDistance {
                            id: dst_id,
                            x: pos.0,
                            y: pos.1,
                            z: pos.2,
                            hop_distance: current_hop + 1,
                        });
                        
                        queue.push_back((dst_id, current_hop + 1));
                        
                        if result.len() >= max_nodes {
                            break;
                        }
                    }
                }
            }
            Err(e) => {
                eprintln!("Warning: Failed to get outgoing edges for node {}: {}", current_id, e);
            }
        }
    }
    
    if result.is_empty() {
        return GeoNodeWithDistanceArray { nodes: null_mut(), len: 0 };
    }
    
    let len = result.len();
    let ptr = result.as_mut_ptr();
    std::mem::forget(result);
    
    GeoNodeWithDistanceArray { nodes: ptr, len }
}

/// Get outgoing edges from a node
/// 
/// Returns an array of edges (caller must free with geodb_free_edge_array)
#[no_mangle]
pub extern "C" fn geodb_get_outgoing_edges(
    db: *mut GeoDbHandle,
    node_id: u64,
) -> GeoEdgeArray {
    if db.is_null() {
        set_error("Null database handle".to_string());
        return GeoEdgeArray { edges: null_mut(), len: 0 };
    }
    
    let db = unsafe { &*db };
    
    // Use the public API to get outgoing edges
    match db.graph.get_outgoing_edges(node_id) {
        Ok(edges) => {
            if edges.is_empty() {
                return GeoEdgeArray { edges: null_mut(), len: 0 };
            }
            
            // Convert to GeoEdge array
            let mut geo_edges: Vec<GeoEdge> = edges.into_iter()
                .map(|(dst_id, weight)| GeoEdge {
                    src_id: node_id,
                    dst_id,
                    weight,
                })
                .collect();
            
            let len = geo_edges.len();
            let ptr = geo_edges.as_mut_ptr();
            std::mem::forget(geo_edges);
            
            GeoEdgeArray { edges: ptr, len }
        }
        Err(e) => {
            set_error(format!("Failed to get outgoing edges: {}", e));
            GeoEdgeArray { edges: null_mut(), len: 0 }
        }
    }
}

/// Query nodes within a spherical radius
/// 
/// Returns an array of nodes (caller must free with geodb_free_node_array)
#[no_mangle]
pub extern "C" fn geodb_query_sphere(
    db: *mut GeoDbHandle,
    center_x: f32,
    center_y: f32,
    center_z: f32,
    radius: f32,
) -> GeoNodeArray {
    if db.is_null() {
        set_error("Null database handle".to_string());
        return GeoNodeArray { nodes: null_mut(), len: 0 };
    }
    
    let db = unsafe { &*db };
    
    // Build and execute query
    let results = db.graph.query()
        .spatial_radius([center_x, center_y, center_z], radius)
        .execute();
    
    match results {
        Ok(query_results) => {
            let mut geo_nodes: Vec<GeoNode> = query_results.nodes.into_iter().map(|n| GeoNode {
                id: n.id,
                x: n.x,
                y: n.y,
                z: n.z,
            }).collect();
            
            let len = geo_nodes.len();
            let ptr = geo_nodes.as_mut_ptr();
            std::mem::forget(geo_nodes);
            
            GeoNodeArray { nodes: ptr, len }
        }
        Err(e) => {
            set_error(format!("Query failed: {}", e));
            GeoNodeArray { nodes: null_mut(), len: 0 }
        }
    }
}

/// Query nodes within a bounding box
#[no_mangle]
pub extern "C" fn geodb_query_box(
    db: *mut GeoDbHandle,
    min_x: f32,
    min_y: f32,
    min_z: f32,
    max_x: f32,
    max_y: f32,
    max_z: f32,
) -> GeoNodeArray {
    if db.is_null() {
        set_error("Null database handle".to_string());
        return GeoNodeArray { nodes: null_mut(), len: 0 };
    }
    
    let db = unsafe { &*db };
    
    let results = db.graph.query()
        .spatial_box([min_x, min_y, min_z], [max_x, max_y, max_z])
        .execute();
    
    match results {
        Ok(query_results) => {
            let mut geo_nodes: Vec<GeoNode> = query_results.nodes.into_iter().map(|n| GeoNode {
                id: n.id,
                x: n.x,
                y: n.y,
                z: n.z,
            }).collect();
            
            let len = geo_nodes.len();
            let ptr = geo_nodes.as_mut_ptr();
            std::mem::forget(geo_nodes);
            
            GeoNodeArray { nodes: ptr, len }
        }
        Err(e) => {
            set_error(format!("Query failed: {}", e));
            GeoNodeArray { nodes: null_mut(), len: 0 }
        }
    }
}

// ============================================================================
// Temporal Queries
// ============================================================================

/// Query nodes within a temporal window
#[no_mangle]
pub extern "C" fn geodb_query_temporal(
    db: *mut GeoDbHandle,
    start_epoch: u64,
    end_epoch: u64,
) -> GeoNodeArray {
    if db.is_null() {
        set_error("Null database handle".to_string());
        return GeoNodeArray { nodes: null_mut(), len: 0 };
    }
    
    let db = unsafe { &*db };
    
    match db.graph.temporal_window(start_epoch, end_epoch) {
        Ok(query_results) => {
            let mut geo_nodes: Vec<GeoNode> = query_results.nodes.into_iter().map(|n| GeoNode {
                id: n.id,
                x: n.x,
                y: n.y,
                z: n.z,
            }).collect();
            
            let len = geo_nodes.len();
            let ptr = geo_nodes.as_mut_ptr();
            std::mem::forget(geo_nodes);
            
            GeoNodeArray { nodes: ptr, len }
        }
        Err(e) => {
            set_error(format!("Temporal query failed: {}", e));
            GeoNodeArray { nodes: null_mut(), len: 0 }
        }
    }
}

/// Insert a node with temporal validity
#[no_mangle]
pub extern "C" fn geodb_insert_node_temporal(
    db: *mut GeoDbHandle,
    x: f32,
    y: f32,
    z: f32,
    valid_start: u64,
    valid_end: u64,
) -> u64 {
    if db.is_null() {
        set_error("Null database handle".to_string());
        return 0;
    }
    
    let db = unsafe { &mut *db };
    
    match db.graph.insert_node_at_time(x, y, z, valid_start, valid_end, std::collections::HashMap::new()) {
        Ok(id) => id,
        Err(e) => {
            set_error(format!("Failed to insert temporal node: {}", e));
            0
        }
    }
}

/// Query: Where was entity X at time T?
/// Returns 1 if found, 0 if not, -1 on error
#[no_mangle]
pub extern "C" fn geodb_where_was_at(
    db: *mut GeoDbHandle,
    node_id: u64,
    timestamp: u64,
    out_x: *mut f32,
    out_y: *mut f32,
    out_z: *mut f32,
) -> i32 {
    if db.is_null() || out_x.is_null() || out_y.is_null() || out_z.is_null() {
        set_error("Null argument".to_string());
        return -1;
    }
    
    let db = unsafe { &*db };
    
    match db.graph.where_was_at(node_id, timestamp) {
        Ok(Some((x, y, z))) => {
            unsafe {
                *out_x = x;
                *out_y = y;
                *out_z = z;
            }
            1
        }
        Ok(None) => 0,
        Err(e) => {
            set_error(format!("Query failed: {}", e));
            -1
        }
    }
}

// ============================================================================
// Utility
// ============================================================================

/// Get a string with database statistics
/// Caller must free with geodb_free_string
#[no_mangle]
pub extern "C" fn geodb_stats(db: *mut GeoDbHandle) -> *mut c_char {
    if db.is_null() {
        return CString::new("Null database").unwrap().into_raw();
    }
    
    let db = unsafe { &*db };
    let stats = format!(
        "GeoGraphDB Stats:\n  Nodes: {}\n  Edges: {}",
        db.graph.node_count(),
        db.graph.edge_count()
    );
    
    CString::new(stats).unwrap_or_default().into_raw()
}

/// Rebuild octree from temporal storage
#[no_mangle]
pub extern "C" fn geodb_rebuild_octree(db: *mut GeoDbHandle) -> i32 {
    if db.is_null() {
        set_error("Null database handle".to_string());
        return -1;
    }
    
    let db = unsafe { &mut *db };
    
    match db.graph.rebuild_octree_from_lsts() {
        Ok(_) => 0,
        Err(e) => {
            set_error(format!("Rebuild failed: {}", e));
            -1
        }
    }
}
