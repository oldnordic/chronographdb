//! Public API types for GeoGraphDB.

use std::collections::HashMap;

/// A graph node with 3D spatial coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Unique node identifier.
    pub id: u64,
    /// X coordinate (meters).
    pub x: f32,
    /// Y coordinate (meters).
    pub y: f32,
    /// Z coordinate (meters).
    pub z: f32,
    /// Optional node properties.
    pub properties: HashMap<String, String>,
}

/// A directed edge between two nodes.
#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    /// Source node ID.
    pub src: u64,
    /// Destination node ID.
    pub dst: u64,
    /// Edge weight (semantic cost).
    pub weight: f32,
}

/// Results from a spatiotemporal query.
#[derive(Debug, Clone, Default)]
pub struct QueryResults {
    /// Nodes matching the query.
    pub nodes: Vec<Node>,
    /// Edges matching the query.
    pub edges: Vec<Edge>,
}

impl QueryResults {
    /// Create empty results.
    pub fn new() -> Self {
        Self::default()
    }

    /// Check if results are empty.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.edges.is_empty()
    }

    /// Get total count of results.
    pub fn len(&self) -> usize {
        self.nodes.len() + self.edges.len()
    }
}
