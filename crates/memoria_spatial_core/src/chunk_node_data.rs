//! Chunk-local node data colocation for Memoria-sensitive access.
//!
//! This module provides physically contiguous node data storage for chunk-local
//! traversal, addressing the gap between ID locality (chunk_physical) and actual
//! node record access locality.
//!
//! # The Problem
//!
//! The underlying storage stores `NodeRec` records indexed by node ID:
//! - Records are 72 bytes each
//! - Storage order is insertion order (node ID order)
//! - Nodes in the same chunk may have scattered IDs
//! - Accessing node records by ID requires scattered memory reads
//!
//! Even with contiguous node IDs per chunk (chunk_physical), fetching the actual
//! node data requires random access into the node storage:
//!
//! ```text
//! Before (scattered data access):
//!   Chunk (0,0,0) node IDs: [5, 100, 250, 1000, ...]
//!   NodeRec access: storage[5], storage[100], storage[250], ...  (scattered!)
//!
//! After (colocated data access):
//!   Chunk (0,0,0) node data: [NodeData@0, NodeData@1, NodeData@2, ...]
//!   Access: chunk_data[0], chunk_data[1], chunk_data[2], ...  (contiguous!)
//! ```
//!
//! # The Solution: ChunkNodeData
//!
//! `ChunkNodeData` maintains chunk-local contiguous vectors of compact node data:
//! - Stores only hot-path fields (id, position, flags) - 24 bytes vs 72 bytes
//! - Data is contiguous within each chunk
//! - Rebuilt from storage on load (derived, not persisted)
//!
//! # Hot-Path Data Structure
//!
//! `NodeHotData` contains only fields needed for Memoria-sensitive operations:
//! - `id`: Node identifier (u64)
//! - `x, y, z`: Position (f32 × 3)
//! - `flags`: Flags for visibility, etc. (u32)
//!
//! Total: 24 bytes vs NodeRec's 72 bytes (67% reduction)
//!
//! # Tradeoffs
//!
//! - **Memory**: ~24 bytes/node for hot data vs ~8 bytes/node for IDs only
//! - **Rebuild**: Must rebuild from storage on changes
//! - **Consistency**: Derived view may be stale if storage is modified
//! - **Scope**: Only hot fields; full NodeRec requires separate lookup
//!
//! # Use Cases
//!
//! - Memoria sparse inference (position-based routing)
//! - Spatial queries (position comparison)
//! - Chunk-local analytics
//! - SIMD-friendly position operations

use crate::chunk::{chunk_for_node, ChunkConfig, ChunkId};
use crate::chunk_physical::ChunkPhysicalLayout;
use crate::NodePoint;
use std::collections::HashMap;

/// Hot-path node data for Memoria-sensitive access.
///
/// Contains only the fields needed for chunk-local spatial operations:
/// - Position (x, y, z)
/// - Node ID
/// - Flags
///
/// Size: 24 bytes (vs 72 bytes for full NodeRec)
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodeHotData {
    /// Node identifier
    pub id: u64,
    /// X coordinate
    pub x: f32,
    /// Y coordinate
    pub y: f32,
    /// Z coordinate
    pub z: f32,
    /// Node flags (visibility, tombstone, etc.)
    pub flags: u32,
}

impl NodeHotData {
    /// Create NodeHotData from components
    pub fn new(id: u64, x: f32, y: f32, z: f32, flags: u32) -> Self {
        Self { id, x, y, z, flags }
    }

    /// Create from NodePoint
    pub fn from_node_point(point: &NodePoint, flags: u32) -> Self {
        Self {
            id: point.id,
            x: point.x,
            y: point.y,
            z: point.z,
            flags,
        }
    }

    /// Check if this node is visible (not tombstoned)
    pub fn is_visible(&self) -> bool {
        // NODE_FLAG_TOMBSTONE = 0x1
        self.flags & 0x1 == 0
    }

    /// Calculate squared distance to a point
    pub fn distance_squared_to(&self, x: f32, y: f32, z: f32) -> f32 {
        let dx = self.x - x;
        let dy = self.y - y;
        let dz = self.z - z;
        dx * dx + dy * dy + dz * dz
    }
}

/// Chunk-local colocated node data storage.
///
/// Provides physically contiguous storage of node hot data per chunk,
/// enabling cache-efficient and SIMD-friendly chunk-local access.
#[derive(Debug, Clone)]
pub struct ChunkNodeData {
    /// Map from chunk ID to contiguous vector of node hot data
    chunk_data: HashMap<ChunkId, Vec<NodeHotData>>,
    /// Chunk configuration (reserved for future use)
    #[allow(dead_code)]
    config: ChunkConfig,
    /// Total number of nodes indexed
    total_nodes: usize,
}

/// Statistics about chunk node data layout
#[derive(Debug, Clone, Copy)]
pub struct ChunkNodeDataStats {
    /// Number of chunks with data
    pub chunk_count: usize,
    /// Total number of nodes
    pub total_nodes: usize,
    /// Average nodes per chunk
    pub avg_chunk_size: f64,
    /// Maximum nodes in any chunk
    pub max_chunk_size: usize,
    /// Minimum nodes in any chunk
    pub min_chunk_size: usize,
    /// Total memory usage in bytes
    pub memory_bytes: usize,
    /// Bytes per node
    pub bytes_per_node: f64,
    /// Memory saved vs full NodeRec
    pub memory_saved_vs_noderec: usize,
}

/// Iterator over chunks in the layout
pub struct ChunkNodeDataIter<'a> {
    inner: std::collections::hash_map::Iter<'a, ChunkId, Vec<NodeHotData>>,
}

impl<'a> Iterator for ChunkNodeDataIter<'a> {
    type Item = (&'a ChunkId, &'a [NodeHotData]);

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(|(k, v)| (k, v.as_slice()))
    }
}

impl ChunkNodeData {
    /// Create an empty ChunkNodeData
    pub fn new() -> Self {
        Self::with_config(ChunkConfig::default())
    }

    /// Create with specific configuration
    pub fn with_config(config: ChunkConfig) -> Self {
        Self {
            chunk_data: HashMap::new(),
            config,
            total_nodes: 0,
        }
    }

    /// Build from a slice of NodePoint + flags
    ///
    /// This is the primary construction method when loading from storage
    pub fn from_nodes<F>(nodes: &[NodePoint], flags_fn: F, config: ChunkConfig) -> Self
    where
        F: Fn(u64) -> u32,
    {
        let mut layout = Self::with_config(config);

        // Group nodes by chunk
        for node in nodes {
            let chunk_id = chunk_for_node(node, config.chunk_size);
            let hot_data = NodeHotData::from_node_point(node, flags_fn(node.id));
            layout.chunk_data.entry(chunk_id).or_default().push(hot_data);
        }

        // Sort within each chunk by node ID for deterministic access
        // and shrink to fit to minimize memory overhead
        for data in layout.chunk_data.values_mut() {
            data.sort_by_key(|n| n.id);
            data.shrink_to_fit();
        }

        layout.total_nodes = nodes.len();
        layout
    }

    /// Build from a ChunkPhysicalLayout + node data source
    ///
    /// This is more efficient when a ChunkPhysicalLayout already exists
    pub fn from_physical_layout<F>(layout: &ChunkPhysicalLayout, data_fn: F, config: ChunkConfig) -> Self
    where
        F: Fn(u64) -> Option<NodeHotData>,
    {
        let mut result = Self::with_config(config);

        for (chunk_id, node_ids) in layout.iter() {
            let mut chunk_nodes: Vec<NodeHotData> = node_ids
                .iter()
                .filter_map(|&id| data_fn(id))
                .collect();

            // Sort by ID for deterministic access
            chunk_nodes.sort_by_key(|n| n.id);
            chunk_nodes.shrink_to_fit();

            if !chunk_nodes.is_empty() {
                result.chunk_data.insert(*chunk_id, chunk_nodes);
            }
        }

        result.total_nodes = layout.node_count();
        result
    }

    /// Get the contiguous slice of node data for a chunk
    ///
    /// Returns an empty slice if the chunk has no nodes.
    /// The returned slice is sorted by node ID and contiguous in memory.
    pub fn get_chunk_data(&self, chunk_id: ChunkId) -> &[NodeHotData] {
        self.chunk_data.get(&chunk_id).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// Get mutable access to chunk data (for advanced use)
    pub fn get_chunk_data_mut(&mut self, chunk_id: ChunkId) -> &mut Vec<NodeHotData> {
        self.chunk_data.entry(chunk_id).or_default()
    }

    /// Iterate over all chunks and their data
    pub fn iter(&self) -> ChunkNodeDataIter<'_> {
        ChunkNodeDataIter {
            inner: self.chunk_data.iter(),
        }
    }

    /// Iterate over node data in a specific chunk
    pub fn iter_chunk(&self, chunk_id: ChunkId) -> impl Iterator<Item = &NodeHotData> {
        self.get_chunk_data(chunk_id).iter()
    }

    /// Get all node data in a chunk and its neighbors (3×3×3)
    ///
    /// Returns a single Vec containing all node data.
    /// Data is grouped by chunk (center first, then neighbors).
    pub fn get_chunk_with_neighbors(&self, chunk_id: ChunkId) -> Vec<NodeHotData> {
        let mut result = Vec::new();

        // Add center chunk
        result.extend_from_slice(self.get_chunk_data(chunk_id));

        // Add neighbors
        for neighbor in chunk_id.neighbors() {
            result.extend_from_slice(self.get_chunk_data(neighbor));
        }

        result
    }

    /// Get the total number of chunks
    pub fn chunk_count(&self) -> usize {
        self.chunk_data.len()
    }

    /// Get the total number of nodes
    pub fn node_count(&self) -> usize {
        self.total_nodes
    }

    /// Check if a chunk has any nodes
    pub fn chunk_is_empty(&self, chunk_id: ChunkId) -> bool {
        self.chunk_data
            .get(&chunk_id)
            .map(|v| v.is_empty())
            .unwrap_or(true)
    }

    /// Calculate memory usage in bytes
    pub fn memory_usage_bytes(&self) -> usize {
        // HashMap overhead
        let map_overhead = self.chunk_data.capacity()
            * (std::mem::size_of::<ChunkId>() + std::mem::size_of::<Vec<NodeHotData>>());

        // Vec data (the actual NodeHotData records)
        let vec_data: usize = self
            .chunk_data
            .values()
            .map(|v| v.capacity() * std::mem::size_of::<NodeHotData>())
            .sum();

        std::mem::size_of::<Self>() + map_overhead + vec_data
    }

    /// Get statistics about the layout
    pub fn stats(&self) -> ChunkNodeDataStats {
        let chunk_count = self.chunk_data.len();
        let total_nodes: usize = self.chunk_data.values().map(|v| v.len()).sum();

        let max_chunk_size = self
            .chunk_data
            .values()
            .map(|v| v.len())
            .max()
            .unwrap_or(0);

        let min_chunk_size = self
            .chunk_data
            .values()
            .map(|v| v.len())
            .min()
            .unwrap_or(0);

        let memory_bytes = self.memory_usage_bytes();
        let bytes_per_node = if total_nodes > 0 {
            memory_bytes as f64 / total_nodes as f64
        } else {
            0.0
        };

        // Memory saved vs storing full NodeRec (72 bytes)
        let memory_saved_vs_noderec = total_nodes * (72 - 24);

        ChunkNodeDataStats {
            chunk_count,
            total_nodes,
            avg_chunk_size: if chunk_count > 0 {
                total_nodes as f64 / chunk_count as f64
            } else {
                0.0
            },
            max_chunk_size,
            min_chunk_size,
            memory_bytes,
            bytes_per_node,
            memory_saved_vs_noderec,
        }
    }

    /// Find a node by ID within a specific chunk
    ///
    /// Uses binary search since chunk data is sorted by ID
    pub fn find_in_chunk(&self, chunk_id: ChunkId, node_id: u64) -> Option<&NodeHotData> {
        let chunk = self.get_chunk_data(chunk_id);
        chunk.binary_search_by_key(&node_id, |n| n.id)
            .ok()
            .map(|idx| &chunk[idx])
    }

    /// Find the chunk containing a node (linear scan - use ChunkIndex for faster lookup)
    pub fn find_node_chunk(&self, node_id: u64) -> Option<(ChunkId, &NodeHotData)> {
        for (chunk_id, data) in self.iter() {
            if let Ok(idx) = data.binary_search_by_key(&node_id, |n| n.id) {
                return Some((*chunk_id, &data[idx]));
            }
        }
        None
    }

    /// Clear all data
    pub fn clear(&mut self) {
        self.chunk_data.clear();
        self.total_nodes = 0;
    }

    /// Returns true if empty
    pub fn is_empty(&self) -> bool {
        self.total_nodes == 0
    }

    /// Update node data in place (if node exists)
    pub fn update_node(&mut self, chunk_id: ChunkId, node_id: u64, updater: impl FnOnce(&mut NodeHotData)) -> bool {
        if let Some(chunk) = self.chunk_data.get_mut(&chunk_id) {
            if let Ok(idx) = chunk.binary_search_by_key(&node_id, |n| n.id) {
                updater(&mut chunk[idx]);
                return true;
            }
        }
        false
    }
}

impl Default for ChunkNodeData {
    fn default() -> Self {
        Self::new()
    }
}

/// Builder for constructing ChunkNodeData efficiently
pub struct ChunkNodeDataBuilder {
    config: ChunkConfig,
    chunks: HashMap<ChunkId, Vec<NodeHotData>>,
}

impl ChunkNodeDataBuilder {
    /// Create a new builder
    pub fn new(config: ChunkConfig) -> Self {
        Self {
            config,
            chunks: HashMap::new(),
        }
    }

    /// Add a node to the builder
    pub fn add_node(&mut self, point: &NodePoint, flags: u32) {
        let chunk_id = chunk_for_node(point, self.config.chunk_size);
        let hot_data = NodeHotData::from_node_point(point, flags);
        self.chunks.entry(chunk_id).or_default().push(hot_data);
    }

    /// Build the final ChunkNodeData
    pub fn build(mut self) -> ChunkNodeData {
        // Sort and shrink each chunk
        for data in self.chunks.values_mut() {
            data.sort_by_key(|n| n.id);
            data.shrink_to_fit();
        }

        let total_nodes: usize = self.chunks.values().map(|v| v.len()).sum();

        ChunkNodeData {
            chunk_data: self.chunks,
            config: self.config,
            total_nodes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_nodes(count: usize) -> Vec<NodePoint> {
        let mut nodes = Vec::with_capacity(count);
        for i in 0..count {
            let x = (i as f32 * 10.0) % 256.0;
            let y = (i as f32 * 10.0) % 256.0;
            let z = (i as f32 * 10.0) % 256.0;
            nodes.push(NodePoint {
                id: i as u64,
                x,
                y,
                z,
            });
        }
        nodes
    }

    #[test]
    fn test_node_hot_data_size() {
        // Verify NodeHotData is 24 bytes
        assert_eq!(std::mem::size_of::<NodeHotData>(), 24);
    }

    #[test]
    fn test_from_nodes() {
        let nodes = create_test_nodes(100);
        let layout = ChunkNodeData::from_nodes(&nodes, |_| 0, ChunkConfig::default());

        assert_eq!(layout.node_count(), 100);
        assert!(layout.chunk_count() > 0);
    }

    #[test]
    fn test_chunk_data_sorted() {
        // Create nodes with non-sequential IDs in same chunk
        let nodes = vec![
            NodePoint { id: 100, x: 32.0, y: 32.0, z: 32.0 },
            NodePoint { id: 5, x: 33.0, y: 32.0, z: 32.0 },
            NodePoint { id: 50, x: 34.0, y: 32.0, z: 32.0 },
        ];

        let layout = ChunkNodeData::from_nodes(&nodes, |_| 0, ChunkConfig::default());
        let chunk_data = layout.get_chunk_data(ChunkId::new(0, 0, 0));

        // Should be sorted by ID
        assert_eq!(chunk_data.len(), 3);
        assert_eq!(chunk_data[0].id, 5);
        assert_eq!(chunk_data[1].id, 50);
        assert_eq!(chunk_data[2].id, 100);
    }

    #[test]
    fn test_data_contiguity() {
        let nodes = create_test_nodes(256);
        let layout = ChunkNodeData::from_nodes(&nodes, |_| 0, ChunkConfig::default());

        // Find a chunk with multiple nodes
        for (_chunk_id, data) in layout.iter() {
            if data.len() >= 2 {
                // Verify memory is contiguous
                let ptr1 = &data[0] as *const NodeHotData as usize;
                let ptr2 = &data[1] as *const NodeHotData as usize;
                assert_eq!(ptr2 - ptr1, 24, "NodeHotData should be contiguous");
                break;
            }
        }
    }

    #[test]
    fn test_find_in_chunk() {
        let nodes = vec![
            NodePoint { id: 10, x: 32.0, y: 32.0, z: 32.0 },
            NodePoint { id: 20, x: 33.0, y: 32.0, z: 32.0 },
            NodePoint { id: 30, x: 34.0, y: 32.0, z: 32.0 },
        ];

        let layout = ChunkNodeData::from_nodes(&nodes, |_| 0, ChunkConfig::default());
        let chunk_id = ChunkId::new(0, 0, 0);

        assert!(layout.find_in_chunk(chunk_id, 20).is_some());
        assert_eq!(layout.find_in_chunk(chunk_id, 20).unwrap().id, 20);
        assert!(layout.find_in_chunk(chunk_id, 99).is_none());
    }

    #[test]
    fn test_chunk_with_neighbors() {
        let nodes = vec![
            NodePoint { id: 1, x: 32.0, y: 32.0, z: 32.0 },   // chunk (0,0,0)
            NodePoint { id: 2, x: 96.0, y: 32.0, z: 32.0 },   // chunk (1,0,0)
            NodePoint { id: 3, x: -32.0, y: 32.0, z: 32.0 },  // chunk (-1,0,0)
        ];

        let layout = ChunkNodeData::from_nodes(&nodes, |_| 0, ChunkConfig::default());
        let neighbors = layout.get_chunk_with_neighbors(ChunkId::new(0, 0, 0));

        // Should include all 3 nodes (center + 2 neighbors)
        assert_eq!(neighbors.len(), 3);
    }

    #[test]
    fn test_memory_stats() {
        let nodes = create_test_nodes(1000);
        let layout = ChunkNodeData::from_nodes(&nodes, |_| 0, ChunkConfig::default());

        let stats = layout.stats();

        assert_eq!(stats.total_nodes, 1000);
        assert!(stats.memory_saved_vs_noderec > 0); // Should save memory vs NodeRec
        assert!(stats.bytes_per_node < 30.0); // Should be < 30 bytes/node
    }

    #[test]
    fn test_builder() {
        let mut builder = ChunkNodeDataBuilder::new(ChunkConfig::default());

        for i in 0..100 {
            let point = NodePoint {
                id: i as u64,
                x: (i as f32 * 10.0) % 256.0,
                y: (i as f32 * 10.0) % 256.0,
                z: (i as f32 * 10.0) % 256.0,
            };
            builder.add_node(&point, 0);
        }

        let layout = builder.build();
        assert_eq!(layout.node_count(), 100);
    }

    #[test]
    fn test_node_hot_data_distance() {
        let node = NodeHotData::new(1, 0.0, 0.0, 0.0, 0);

        let dist = node.distance_squared_to(3.0, 4.0, 0.0);
        assert!((dist - 25.0).abs() < 0.001);
    }

    #[test]
    fn test_visibility() {
        let visible = NodeHotData::new(1, 0.0, 0.0, 0.0, 0);
        let tombstoned = NodeHotData::new(2, 0.0, 0.0, 0.0, 1); // NODE_FLAG_TOMBSTONE

        assert!(visible.is_visible());
        assert!(!tombstoned.is_visible());
    }
}
