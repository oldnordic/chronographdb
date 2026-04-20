//! Minecraft-style chunk partitioning for 3D spatial data.
//!
//! A chunk is a fixed-size cubic partition of 3D space. Nodes are assigned to
//! chunks based on their spatial coordinates. This enables:
//! - Locality-aware data organization
//! - Efficient region queries
//! - Spatial clustering for Memoria-related workloads
//!
//! # Chunk Model
//! - Chunks are 3D cubic cells with configurable size (default: 64 units)
//! - Chunk identity is derived from integer coordinates: (cx, cy, cz)
//! - A node at (x, y, z) belongs to chunk (⌊x/size⌋, ⌊y/size⌋, ⌊z/size⌋)
//! - Negative coordinates are handled correctly (e.g., -1 → chunk -1, not 0)
//!
//! # Design Decisions
//! - On-the-fly derivation: chunk is computed from node coordinates
//! - No persistent chunk index: leverage existing octree for spatial queries
//! - Deterministic: same coordinates always map to same chunk

use crate::NodePoint;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::hash::Hash;

/// Default chunk size in world units.
/// A chunk is a cube of CHUNK_SIZE × CHUNK_SIZE × CHUNK_SIZE units.
pub const DEFAULT_CHUNK_SIZE: f32 = 64.0;

/// Maximum number of neighboring chunks (3×3×3 cube minus center = 26).
pub const MAX_NEIGHBOR_CHUNKS: usize = 26;

/// Unique identifier for a 3D chunk.
///
/// Chunk coordinates are integer grid positions. For a node at world
/// position (x, y, z), the chunk is:
/// ```text
/// cx = floor(x / CHUNK_SIZE)
/// cy = floor(y / CHUNK_SIZE)  
/// cz = floor(z / CHUNK_SIZE)
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ChunkId {
    /// X coordinate of the chunk in grid space
    pub x: i32,
    /// Y coordinate of the chunk in grid space
    pub y: i32,
    /// Z coordinate of the chunk in grid space
    pub z: i32,
}

impl ChunkId {
    /// Create a new chunk identifier.
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    /// Returns the bounding box of this chunk in world coordinates.
    ///
    /// # Arguments
    /// * `chunk_size` - Size of the chunk in world units (default: 64.0)
    pub fn bounds(&self, chunk_size: f32) -> ChunkBounds {
        let min_x = self.x as f32 * chunk_size;
        let min_y = self.y as f32 * chunk_size;
        let min_z = self.z as f32 * chunk_size;

        ChunkBounds {
            min: Vec3::new(min_x, min_y, min_z),
            max: Vec3::new(min_x + chunk_size, min_y + chunk_size, min_z + chunk_size),
        }
    }

    /// Returns the center point of this chunk in world coordinates.
    pub fn center(&self, chunk_size: f32) -> Vec3 {
        let bounds = self.bounds(chunk_size);
        (bounds.min + bounds.max) * 0.5
    }

    /// Returns the 26 neighboring chunks (3×3×3 cube excluding self).
    ///
    /// Neighbors are ordered: varying z first, then y, then x, with
    /// negative offsets before positive.
    pub fn neighbors(&self) -> [ChunkId; MAX_NEIGHBOR_CHUNKS] {
        let mut neighbors = [ChunkId::new(0, 0, 0); MAX_NEIGHBOR_CHUNKS];
        let mut idx = 0;

        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if dx == 0 && dy == 0 && dz == 0 {
                        continue;
                    }
                    neighbors[idx] = ChunkId::new(self.x + dx, self.y + dy, self.z + dz);
                    idx += 1;
                }
            }
        }

        neighbors
    }

    /// Returns true if the given world position is within this chunk.
    pub fn contains(&self, x: f32, y: f32, z: f32, chunk_size: f32) -> bool {
        let bounds = self.bounds(chunk_size);
        x >= bounds.min.x
            && x < bounds.max.x
            && y >= bounds.min.y
            && y < bounds.max.y
            && z >= bounds.min.z
            && z < bounds.max.z
    }

    /// Manhattan distance to another chunk.
    pub fn manhattan_distance(&self, other: &ChunkId) -> i32 {
        (self.x - other.x).abs() + (self.y - other.y).abs() + (self.z - other.z).abs()
    }

    /// Chebyshev distance (max of coordinate differences) to another chunk.
    /// This is the number of chunk "steps" in the worst direction.
    pub fn chebyshev_distance(&self, other: &ChunkId) -> i32 {
        (self.x - other.x)
            .abs()
            .max((self.y - other.y).abs())
            .max((self.z - other.z).abs())
    }
}

impl Default for ChunkId {
    fn default() -> Self {
        Self::new(0, 0, 0)
    }
}

/// Axis-aligned bounding box for a chunk.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChunkBounds {
    /// Minimum corner of the bounding box (inclusive)
    pub min: Vec3,
    /// Maximum corner of the bounding box (exclusive)
    pub max: Vec3,
}

impl ChunkBounds {
    /// Check if a point is contained within these bounds.
    /// Note: min is inclusive, max is exclusive (half-open interval).
    pub fn contains(&self, point: Vec3) -> bool {
        point.x >= self.min.x
            && point.x < self.max.x
            && point.y >= self.min.y
            && point.y < self.max.y
            && point.z >= self.min.z
            && point.z < self.max.z
    }

    /// Get the center point of these bounds.
    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    /// Get the size (dimensions) of these bounds.
    pub fn size(&self) -> Vec3 {
        self.max - self.min
    }
}

/// Chunk partitioning configuration.
#[derive(Debug, Clone, Copy)]
pub struct ChunkConfig {
    /// Size of each chunk in world units.
    pub chunk_size: f32,
}

impl ChunkConfig {
    /// Create a new chunk configuration with the given size.
    pub const fn with_size(chunk_size: f32) -> Self {
        Self { chunk_size }
    }
}

impl Default for ChunkConfig {
    fn default() -> Self {
        Self {
            chunk_size: DEFAULT_CHUNK_SIZE,
        }
    }
}

/// Maps a world position to its containing chunk.
///
/// # Arguments
/// * `x, y, z` - World coordinates
/// * `chunk_size` - Size of chunks in world units
///
/// # Returns
/// The `ChunkId` containing this position.
///
/// # Examples
/// ```
/// use memoria_spatial_core::{chunk_for_point, ChunkId, DEFAULT_CHUNK_SIZE};
///
/// // Origin is in chunk (0, 0, 0)
/// assert_eq!(chunk_for_point(0.0, 0.0, 0.0, DEFAULT_CHUNK_SIZE), ChunkId::new(0, 0, 0));
///
/// // Positive coordinates
/// assert_eq!(chunk_for_point(64.0, 0.0, 0.0, DEFAULT_CHUNK_SIZE), ChunkId::new(1, 0, 0));
///
/// // Negative coordinates (floor semantics)
/// assert_eq!(chunk_for_point(-1.0, 0.0, 0.0, DEFAULT_CHUNK_SIZE), ChunkId::new(-1, 0, 0));
/// ```
pub fn chunk_for_point(x: f32, y: f32, z: f32, chunk_size: f32) -> ChunkId {
    // Use floor for proper handling of negative coordinates
    // -1.0 should be in chunk -1, not 0
    ChunkId::new(
        (x / chunk_size).floor() as i32,
        (y / chunk_size).floor() as i32,
        (z / chunk_size).floor() as i32,
    )
}

/// Maps a NodePoint to its containing chunk.
pub fn chunk_for_node(node: &NodePoint, chunk_size: f32) -> ChunkId {
    chunk_for_point(node.x, node.y, node.z, chunk_size)
}

/// Get all chunks within a given radius (in chunk coordinates) of a center chunk.
///
/// This returns all chunks where Chebyshev distance <= radius.
pub fn chunks_in_radius(center: ChunkId, radius: i32) -> Vec<ChunkId> {
    let mut result = Vec::with_capacity((2 * radius as usize + 1).pow(3));

    for dx in -radius..=radius {
        for dy in -radius..=radius {
            for dz in -radius..=radius {
                result.push(ChunkId::new(center.x + dx, center.y + dy, center.z + dz));
            }
        }
    }

    result
}

/// Iterator over chunks in a region defined by chunk coordinates.
pub struct ChunkRegionIterator {
    #[allow(dead_code)]
    min_x: i32,
    max_x: i32,
    min_y: i32,
    max_y: i32,
    min_z: i32,
    max_z: i32,
    current_x: i32,
    current_y: i32,
    current_z: i32,
}

impl ChunkRegionIterator {
    /// Create an iterator over all chunks in the inclusive bounds.
    pub fn new(min: ChunkId, max: ChunkId) -> Self {
        Self {
            min_x: min.x,
            max_x: max.x,
            min_y: min.y,
            max_y: max.y,
            min_z: min.z,
            max_z: max.z,
            current_x: min.x,
            current_y: min.y,
            current_z: min.z,
        }
    }
}

impl Iterator for ChunkRegionIterator {
    type Item = ChunkId;

    fn next(&mut self) -> Option<Self::Item> {
        if self.current_x > self.max_x {
            return None;
        }

        let result = ChunkId::new(self.current_x, self.current_y, self.current_z);

        self.current_z += 1;
        if self.current_z > self.max_z {
            self.current_z = self.min_z;
            self.current_y += 1;
            if self.current_y > self.max_y {
                self.current_y = self.min_y;
                self.current_x += 1;
            }
        }

        Some(result)
    }
}

/// Statistics about chunk distribution in a dataset.
#[derive(Debug, Clone, Default)]
pub struct ChunkStatistics {
    /// Total number of chunks with data.
    pub chunk_count: usize,
    /// Total number of nodes across all chunks.
    pub total_nodes: usize,
    /// Average nodes per chunk.
    pub avg_nodes_per_chunk: f64,
    /// Maximum nodes in any single chunk.
    pub max_nodes_in_chunk: usize,
    /// Minimum nodes in any single chunk (0 if sparse).
    pub min_nodes_in_chunk: usize,
}

/// A spatial index that organizes nodes by chunk.
///
/// This provides O(1) chunk assignment and efficient chunk-based queries.
/// It maintains a HashMap from ChunkId to the list of nodes in that chunk.
#[derive(Debug, Clone)]
pub struct ChunkIndex {
    config: ChunkConfig,
    // Maps chunk ID to list of node IDs in that chunk
    chunks: HashMap<ChunkId, Vec<u64>>,
    // Maps node ID to its chunk (for fast lookup/removal)
    node_to_chunk: HashMap<u64, ChunkId>,
}

impl ChunkIndex {
    /// Create a new empty chunk index with default configuration.
    pub fn new() -> Self {
        Self::with_config(ChunkConfig::default())
    }

    /// Create a new chunk index with the given configuration.
    pub fn with_config(config: ChunkConfig) -> Self {
        Self {
            config,
            chunks: HashMap::new(),
            node_to_chunk: HashMap::new(),
        }
    }

    /// Get the chunk configuration.
    pub fn config(&self) -> &ChunkConfig {
        &self.config
    }

    /// Insert a node into the chunk index.
    ///
    /// Returns the ChunkId that the node was assigned to.
    pub fn insert(&mut self, node: &NodePoint) -> ChunkId {
        let chunk_id = chunk_for_node(node, self.config.chunk_size);

        // Remove from old chunk if present
        if let Some(old_chunk) = self.node_to_chunk.get(&node.id) {
            if let Some(nodes) = self.chunks.get_mut(old_chunk) {
                nodes.retain(|&id| id != node.id);
            }
        }

        // Insert into new chunk
        self.chunks
            .entry(chunk_id)
            .or_default()
            .push(node.id);
        self.node_to_chunk.insert(node.id, chunk_id);

        chunk_id
    }

    /// Remove a node from the chunk index.
    pub fn remove(&mut self, node_id: u64) {
        if let Some(chunk_id) = self.node_to_chunk.remove(&node_id) {
            if let Some(nodes) = self.chunks.get_mut(&chunk_id) {
                nodes.retain(|&id| id != node_id);
                if nodes.is_empty() {
                    self.chunks.remove(&chunk_id);
                }
            }
        }
    }

    /// Get the chunk ID for a node.
    pub fn get_chunk_for_node(&self, node_id: u64) -> Option<ChunkId> {
        self.node_to_chunk.get(&node_id).copied()
    }

    /// Get all node IDs in a specific chunk.
    pub fn get_nodes_in_chunk(&self, chunk_id: ChunkId) -> &[u64] {
        self.chunks.get(&chunk_id).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// Get all node IDs in a chunk and its neighbors (3×3×3 region).
    pub fn get_nodes_in_chunk_with_neighbors(&self, chunk_id: ChunkId) -> Vec<u64> {
        let mut result = Vec::new();

        // Add nodes from center chunk
        result.extend_from_slice(self.get_nodes_in_chunk(chunk_id));

        // Add nodes from neighbors
        for neighbor in chunk_id.neighbors() {
            result.extend_from_slice(self.get_nodes_in_chunk(neighbor));
        }

        result
    }

    /// Get the chunk ID for a world position.
    pub fn chunk_for_point(&self, x: f32, y: f32, z: f32) -> ChunkId {
        chunk_for_point(x, y, z, self.config.chunk_size)
    }

    /// Check if a chunk has any nodes.
    pub fn chunk_is_empty(&self, chunk_id: ChunkId) -> bool {
        self.chunks
            .get(&chunk_id)
            .map(|v| v.is_empty())
            .unwrap_or(true)
    }

    /// Get statistics about the chunk distribution.
    pub fn statistics(&self) -> ChunkStatistics {
        let chunk_count = self.chunks.len();
        let total_nodes: usize = self.chunks.values().map(|v| v.len()).sum();

        let max_nodes = self
            .chunks
            .values()
            .map(|v| v.len())
            .max()
            .unwrap_or(0);
        let min_nodes = self
            .chunks
            .values()
            .map(|v| v.len())
            .min()
            .unwrap_or(0);

        ChunkStatistics {
            chunk_count,
            total_nodes,
            avg_nodes_per_chunk: if chunk_count > 0 {
                total_nodes as f64 / chunk_count as f64
            } else {
                0.0
            },
            max_nodes_in_chunk: max_nodes,
            min_nodes_in_chunk: min_nodes,
        }
    }

    /// Clear all entries from the index.
    pub fn clear(&mut self) {
        self.chunks.clear();
        self.node_to_chunk.clear();
    }

    /// Returns true if the index contains no nodes.
    pub fn is_empty(&self) -> bool {
        self.node_to_chunk.is_empty()
    }

    /// Returns the total number of nodes in the index.
    pub fn len(&self) -> usize {
        self.node_to_chunk.len()
    }

    /// Returns an iterator over all chunk IDs with data.
    pub fn occupied_chunks(&self) -> impl Iterator<Item = ChunkId> + '_ {
        self.chunks.keys().copied()
    }

    /// Build a ChunkIndex from a slice of NodePoints.
    pub fn from_nodes(nodes: &[NodePoint], config: ChunkConfig) -> Self {
        let mut index = Self::with_config(config);
        for node in nodes {
            index.insert(node);
        }
        index
    }

    /// Calculate the approximate memory usage of this index in bytes.
    ///
    /// This accounts for:
    /// - HashMap overhead for chunks
    /// - HashMap overhead for node_to_chunk
    /// - Per-chunk Vec storage
    /// - Per-entry storage (ChunkId + Vec metadata)
    ///
    /// Note: This is an approximation. Actual memory may differ due to:
    /// - HashMap load factor and resizing
    /// - Allocator overhead
    /// - Padding and alignment
    pub fn memory_usage_bytes(&self) -> usize {
        // Size of the HashMap structures themselves (approximate)
        // HashMap has some fixed overhead + buckets
        let chunks_map_overhead = self.chunks.capacity() * (std::mem::size_of::<ChunkId>() + std::mem::size_of::<Vec<u64>>());
        let node_map_overhead = self.node_to_chunk.capacity() * (std::mem::size_of::<u64>() + std::mem::size_of::<ChunkId>());

        // Size of the Vec<u64> data in each chunk
        let vec_data: usize = self.chunks.values().map(|v| v.capacity() * std::mem::size_of::<u64>()).sum();

        // Fixed overhead estimates
        let fixed_overhead = std::mem::size_of::<Self>();

        fixed_overhead + chunks_map_overhead + node_map_overhead + vec_data
    }

    /// Get detailed memory breakdown.
    pub fn memory_breakdown(&self) -> ChunkIndexMemoryStats {
        let chunks_map_capacity = self.chunks.capacity();
        let node_map_capacity = self.node_to_chunk.capacity();
        let total_vec_capacity: usize = self.chunks.values().map(|v| v.capacity()).sum();

        ChunkIndexMemoryStats {
            chunk_count: self.chunks.len(),
            node_count: self.node_to_chunk.len(),
            chunks_map_capacity,
            node_map_capacity,
            total_vec_capacity,
            estimated_bytes: self.memory_usage_bytes(),
        }
    }
}

/// Memory usage statistics for ChunkIndex.
#[derive(Debug, Clone)]
pub struct ChunkIndexMemoryStats {
    /// Number of occupied chunks.
    pub chunk_count: usize,
    /// Number of indexed nodes.
    pub node_count: usize,
    /// Capacity of the chunks HashMap.
    pub chunks_map_capacity: usize,
    /// Capacity of the node_to_chunk HashMap.
    pub node_map_capacity: usize,
    /// Total capacity across all chunk Vecs.
    pub total_vec_capacity: usize,
    /// Estimated total memory in bytes.
    pub estimated_bytes: usize,
}

impl Default for ChunkIndex {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_chunk_for_point_origin() {
        let chunk = chunk_for_point(0.0, 0.0, 0.0, DEFAULT_CHUNK_SIZE);
        assert_eq!(chunk, ChunkId::new(0, 0, 0));
    }

    #[test]
    fn test_chunk_for_point_positive() {
        let chunk = chunk_for_point(63.9, 31.5, 0.0, DEFAULT_CHUNK_SIZE);
        assert_eq!(chunk, ChunkId::new(0, 0, 0));

        let chunk = chunk_for_point(64.0, 0.0, 0.0, DEFAULT_CHUNK_SIZE);
        assert_eq!(chunk, ChunkId::new(1, 0, 0));

        let chunk = chunk_for_point(128.0, 64.0, 192.0, DEFAULT_CHUNK_SIZE);
        assert_eq!(chunk, ChunkId::new(2, 1, 3));
    }

    #[test]
    fn test_chunk_for_point_negative() {
        // Negative coordinates should use floor semantics
        let chunk = chunk_for_point(-1.0, 0.0, 0.0, DEFAULT_CHUNK_SIZE);
        assert_eq!(chunk, ChunkId::new(-1, 0, 0));

        let chunk = chunk_for_point(-64.0, 0.0, 0.0, DEFAULT_CHUNK_SIZE);
        assert_eq!(chunk, ChunkId::new(-1, 0, 0));

        let chunk = chunk_for_point(-64.1, -32.5, -128.0, DEFAULT_CHUNK_SIZE);
        assert_eq!(chunk, ChunkId::new(-2, -1, -2));
    }

    #[test]
    fn test_chunk_contains() {
        let chunk = ChunkId::new(0, 0, 0);
        assert!(chunk.contains(0.0, 0.0, 0.0, DEFAULT_CHUNK_SIZE));
        assert!(chunk.contains(63.9, 63.9, 63.9, DEFAULT_CHUNK_SIZE));
        assert!(!chunk.contains(64.0, 0.0, 0.0, DEFAULT_CHUNK_SIZE));
        assert!(!chunk.contains(-0.1, 0.0, 0.0, DEFAULT_CHUNK_SIZE));
    }

    #[test]
    fn test_chunk_contains_negative() {
        let chunk = ChunkId::new(-1, -1, -1);
        assert!(chunk.contains(-64.0, -64.0, -64.0, DEFAULT_CHUNK_SIZE));
        assert!(chunk.contains(-1.0, -1.0, -1.0, DEFAULT_CHUNK_SIZE));
        assert!(!chunk.contains(0.0, 0.0, 0.0, DEFAULT_CHUNK_SIZE));
    }

    #[test]
    fn test_chunk_neighbors() {
        let chunk = ChunkId::new(0, 0, 0);
        let neighbors = chunk.neighbors();

        assert_eq!(neighbors.len(), 26);

        // Should contain all combinations of -1, 0, 1 except (0,0,0)
        assert!(neighbors.contains(&ChunkId::new(-1, 0, 0)));
        assert!(neighbors.contains(&ChunkId::new(1, 0, 0)));
        assert!(neighbors.contains(&ChunkId::new(0, -1, 0)));
        assert!(neighbors.contains(&ChunkId::new(0, 1, 0)));
        assert!(neighbors.contains(&ChunkId::new(0, 0, -1)));
        assert!(neighbors.contains(&ChunkId::new(0, 0, 1)));
        assert!(neighbors.contains(&ChunkId::new(-1, -1, -1)));
        assert!(neighbors.contains(&ChunkId::new(1, 1, 1)));

        // Should not contain self
        assert!(!neighbors.contains(&chunk));
    }

    #[test]
    fn test_chunk_bounds() {
        let chunk = ChunkId::new(1, 2, 3);
        let bounds = chunk.bounds(DEFAULT_CHUNK_SIZE);

        assert_eq!(bounds.min, Vec3::new(64.0, 128.0, 192.0));
        assert_eq!(bounds.max, Vec3::new(128.0, 192.0, 256.0));
        assert_eq!(bounds.center(), Vec3::new(96.0, 160.0, 224.0));
    }

    #[test]
    fn test_chunk_distance() {
        let a = ChunkId::new(0, 0, 0);
        let b = ChunkId::new(3, 4, 0);

        assert_eq!(a.manhattan_distance(&b), 7);
        assert_eq!(a.chebyshev_distance(&b), 4);
    }

    #[test]
    fn test_chunks_in_radius() {
        let center = ChunkId::new(0, 0, 0);
        let chunks = chunks_in_radius(center, 1);

        // Should be 27 chunks (3×3×3)
        assert_eq!(chunks.len(), 27);
        assert!(chunks.contains(&center));
        assert!(chunks.contains(&ChunkId::new(1, 1, 1)));
        assert!(chunks.contains(&ChunkId::new(-1, -1, -1)));
    }

    #[test]
    fn test_chunk_region_iterator() {
        let min = ChunkId::new(0, 0, 0);
        let max = ChunkId::new(1, 1, 1);

        let chunks: Vec<_> = ChunkRegionIterator::new(min, max).collect();

        // Should be 8 chunks (2×2×2)
        assert_eq!(chunks.len(), 8);
        assert!(chunks.contains(&ChunkId::new(0, 0, 0)));
        assert!(chunks.contains(&ChunkId::new(1, 1, 1)));
    }

    #[test]
    fn test_chunk_index_insert_and_query() {
        let mut index = ChunkIndex::new();

        let node1 = NodePoint {
            id: 1,
            x: 32.0,
            y: 32.0,
            z: 32.0,
        };
        let node2 = NodePoint {
            id: 2,
            x: 96.0,
            y: 32.0,
            z: 32.0,
        };

        let chunk1 = index.insert(&node1);
        let chunk2 = index.insert(&node2);

        assert_eq!(chunk1, ChunkId::new(0, 0, 0));
        assert_eq!(chunk2, ChunkId::new(1, 0, 0));

        // Query by chunk
        let nodes_in_chunk0 = index.get_nodes_in_chunk(ChunkId::new(0, 0, 0));
        assert_eq!(nodes_in_chunk0, &[1]);

        let nodes_in_chunk1 = index.get_nodes_in_chunk(ChunkId::new(1, 0, 0));
        assert_eq!(nodes_in_chunk1, &[2]);

        // Query by node ID
        assert_eq!(index.get_chunk_for_node(1), Some(ChunkId::new(0, 0, 0)));
        assert_eq!(index.get_chunk_for_node(2), Some(ChunkId::new(1, 0, 0)));
    }

    #[test]
    fn test_chunk_index_neighbors() {
        let mut index = ChunkIndex::new();

        // Insert nodes in center chunk and neighbors
        index.insert(&NodePoint {
            id: 1,
            x: 32.0,
            y: 32.0,
            z: 32.0,
        });
        index.insert(&NodePoint {
            id: 2,
            x: 96.0,
            y: 32.0,
            z: 32.0,
        }); // +x neighbor
        index.insert(&NodePoint {
            id: 3,
            x: -32.0,
            y: 32.0,
            z: 32.0,
        }); // -x neighbor

        let nodes = index.get_nodes_in_chunk_with_neighbors(ChunkId::new(0, 0, 0));

        assert!(nodes.contains(&1));
        assert!(nodes.contains(&2));
        assert!(nodes.contains(&3));
    }

    #[test]
    fn test_chunk_index_remove() {
        let mut index = ChunkIndex::new();

        index.insert(&NodePoint {
            id: 1,
            x: 32.0,
            y: 32.0,
            z: 32.0,
        });

        assert_eq!(index.len(), 1);

        index.remove(1);

        assert_eq!(index.len(), 0);
        assert!(index.get_chunk_for_node(1).is_none());
        assert!(index.get_nodes_in_chunk(ChunkId::new(0, 0, 0)).is_empty());
    }

    #[test]
    fn test_chunk_index_statistics() {
        let mut index = ChunkIndex::new();

        // Create uneven distribution
        index.insert(&NodePoint {
            id: 1,
            x: 32.0,
            y: 32.0,
            z: 32.0,
        });
        index.insert(&NodePoint {
            id: 2,
            x: 33.0,
            y: 32.0,
            z: 32.0,
        });
        index.insert(&NodePoint {
            id: 3,
            x: 96.0,
            y: 32.0,
            z: 32.0,
        });

        let stats = index.statistics();

        assert_eq!(stats.chunk_count, 2);
        assert_eq!(stats.total_nodes, 3);
        assert_eq!(stats.max_nodes_in_chunk, 2);
        assert_eq!(stats.min_nodes_in_chunk, 1);
        assert!(stats.avg_nodes_per_chunk > 1.4 && stats.avg_nodes_per_chunk < 1.6);
    }

    #[test]
    fn test_chunk_index_from_nodes() {
        let nodes = vec![
            NodePoint {
                id: 1,
                x: 32.0,
                y: 32.0,
                z: 32.0,
            },
            NodePoint {
                id: 2,
                x: 96.0,
                y: 32.0,
                z: 32.0,
            },
            NodePoint {
                id: 3,
                x: 160.0,
                y: 32.0,
                z: 32.0,
            },
        ];

        let index = ChunkIndex::from_nodes(&nodes, ChunkConfig::default());

        assert_eq!(index.len(), 3);
        assert_eq!(index.statistics().chunk_count, 3);
    }
}
