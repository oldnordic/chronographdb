//! Chunk-aware physical layout for locality-sensitive access.
//!
//! This module provides physical data locality for chunk-based node access.
//! While the underlying storage stores nodes in ID order (insertion order),
//! this layer maintains chunk-grouped physical views for efficient iteration.
//!
//! # Physical Layout Strategy
//!
//! The current storage layout stores NodeRec records in a memory-mapped file
//! indexed by node ID. This provides O(1) random access but poor locality for
//! spatial queries - nodes in the same chunk may be scattered across the file.
//!
//! This module adds a **derived chunk-physical layout**:
//! - A mapping from ChunkId to contiguous slices of node data
//! - Chunk-local iteration that accesses memory in a cache-friendly order
//! - No change to underlying storage format (derived on load/rebuild)
//!
//! # Benefits
//!
//! - **Cache locality**: Iterating nodes within a chunk touches contiguous memory
//! - **SIMD/AVX2 friendly**: Future vectorized operations have predictable access
//! - **Prefetch friendly**: Sequential access allows hardware prefetching
//! - **Memoria ready**: Sparse inference can load chunk-local data efficiently
//!
//! # Tradeoffs
//!
//! - **Memory overhead**: ~8 bytes per node for the physical layout index
//! - **Rebuild cost**: Must rebuild when nodes are added/removed
//! - **Derived, not persisted**: Rebuilt on DB open (but rebuild is fast)
//!
//! # Current Limitations
//!
//! - Node data itself is still scattered in storage; we only group references
//! - True physical colocation would require storage format change
//! - This is the minimal viable physical locality layer

#[allow(unused_imports)]
use crate::chunk::{chunk_for_node, ChunkConfig, ChunkId, ChunkIndex, DEFAULT_CHUNK_SIZE};
use crate::NodePoint;
use std::collections::HashMap;

/// Physical layout index for chunk-local node access.
///
/// This structure provides cache-efficient iteration over nodes within a chunk.
/// It maintains contiguous vectors of node IDs per chunk, allowing sequential
/// memory access during chunk-local operations.
///
/// # Design
///
/// - `chunk_nodes`: HashMap from ChunkId to sorted Vec of node IDs
/// - Node IDs in each Vec are stored in ascending order for cache prefetching
/// - The Vec is compact (capacity == len) to minimize memory overhead
///
/// # Memory Layout
///
/// ```text
/// ChunkPhysicalLayout {
///     chunk_nodes: HashMap<ChunkId, Vec<u64>> {
///         ChunkId(0,0,0) -> [1, 5, 12, 23, 45, ...],  // contiguous storage
///         ChunkId(1,0,0) -> [2, 8, 19, 34, ...],      // separate allocation
///         ...
///     }
/// }
/// ```
#[derive(Debug, Clone)]
pub struct ChunkPhysicalLayout {
    /// Map from chunk ID to sorted vector of node IDs in that chunk
    chunk_nodes: HashMap<ChunkId, Vec<u64>>,
    /// Chunk configuration (size, etc.) - reserved for future use
    #[allow(dead_code)]
    config: ChunkConfig,
    /// Total number of nodes indexed
    total_nodes: usize,
}

/// A contiguous slice of node IDs within a single chunk.
///
/// This provides O(1) access to the chunk's node IDs and enables
/// efficient iteration without HashMap lookups.
pub struct ChunkNodeSlice {
    /// The chunk this slice belongs to
    pub chunk_id: ChunkId,
    /// Sorted slice of node IDs
    pub node_ids: Vec<u64>,
}

/// Iterator over chunks in physical layout order.
pub struct ChunkPhysicalIter<'a> {
    inner: std::collections::hash_map::Iter<'a, ChunkId, Vec<u64>>,
}

impl<'a> Iterator for ChunkPhysicalIter<'a> {
    type Item = (&'a ChunkId, &'a [u64]);

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(|(k, v)| (k, v.as_slice()))
    }
}

impl ChunkPhysicalLayout {
    /// Create an empty physical layout.
    pub fn new() -> Self {
        Self::with_config(ChunkConfig::default())
    }

    /// Create a physical layout with the given configuration.
    pub fn with_config(config: ChunkConfig) -> Self {
        Self {
            chunk_nodes: HashMap::new(),
            config,
            total_nodes: 0,
        }
    }

    /// Build a physical layout from a slice of NodePoints.
    ///
    /// This groups nodes by chunk and stores node IDs in sorted order
    /// within each chunk's vector for cache-efficient access.
    pub fn from_nodes(nodes: &[NodePoint], config: ChunkConfig) -> Self {
        let mut layout = Self::with_config(config);

        // First pass: collect node IDs per chunk
        for node in nodes {
            let chunk_id = chunk_for_node(node, config.chunk_size);
            layout
                .chunk_nodes
                .entry(chunk_id)
                .or_default()
                .push(node.id);
        }

        // Second pass: sort each chunk's node IDs for cache-friendly iteration
        // and shrink capacity to fit (minimize memory overhead)
        for node_ids in layout.chunk_nodes.values_mut() {
            node_ids.sort_unstable();
            node_ids.shrink_to_fit();
        }

        layout.total_nodes = nodes.len();
        layout
    }

    /// Build a physical layout from a ChunkIndex.
    ///
    /// This is more efficient than from_nodes when a ChunkIndex already exists,
    /// as it can reuse the chunk grouping.
    pub fn from_chunk_index(index: &ChunkIndex) -> Self {
        let mut layout = Self::with_config(*index.config());

        // Copy node IDs from ChunkIndex, sorting for locality
        for chunk_id in index.occupied_chunks() {
            let nodes = index.get_nodes_in_chunk(chunk_id);
            let mut node_ids: Vec<u64> = nodes.to_vec();
            node_ids.sort_unstable();
            node_ids.shrink_to_fit();
            layout.chunk_nodes.insert(chunk_id, node_ids);
        }

        layout.total_nodes = index.len();
        layout
    }

    /// Get the sorted slice of node IDs for a specific chunk.
    ///
    /// Returns an empty slice if the chunk has no nodes.
    /// The returned slice is sorted and contiguous in memory.
    pub fn get_chunk_slice(&self, chunk_id: ChunkId) -> &[u64] {
        self.chunk_nodes.get(&chunk_id).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// Get the total number of chunks with nodes.
    pub fn chunk_count(&self) -> usize {
        self.chunk_nodes.len()
    }

    /// Get the total number of nodes indexed.
    pub fn node_count(&self) -> usize {
        self.total_nodes
    }

    /// Check if a chunk has any nodes.
    pub fn chunk_is_empty(&self, chunk_id: ChunkId) -> bool {
        self.chunk_nodes
            .get(&chunk_id)
            .map(|v| v.is_empty())
            .unwrap_or(true)
    }

    /// Get all node IDs in a chunk and its neighbors (3×3×3 region).
    ///
    /// Returns a single contiguous Vec containing all node IDs.
    /// Node IDs are sorted within each chunk but not globally.
    pub fn get_chunk_with_neighbors(&self, chunk_id: ChunkId) -> Vec<u64> {
        let mut result = Vec::new();

        // Add center chunk nodes
        result.extend_from_slice(self.get_chunk_slice(chunk_id));

        // Add neighbor chunk nodes
        for neighbor in chunk_id.neighbors() {
            result.extend_from_slice(self.get_chunk_slice(neighbor));
        }

        result
    }

    /// Iterate over all chunks and their node ID slices.
    pub fn iter(&self) -> ChunkPhysicalIter<'_> {
        ChunkPhysicalIter {
            inner: self.chunk_nodes.iter(),
        }
    }

    /// Iterate over node IDs in a specific chunk.
    ///
    /// The iteration order is sorted by node ID for cache prefetching.
    pub fn iter_chunk(&self, chunk_id: ChunkId) -> impl Iterator<Item = u64> + '_ {
        self.get_chunk_slice(chunk_id).iter().copied()
    }

    /// Calculate memory usage in bytes.
    pub fn memory_usage_bytes(&self) -> usize {
        // HashMap overhead
        let map_overhead = self.chunk_nodes.capacity()
            * (std::mem::size_of::<ChunkId>() + std::mem::size_of::<Vec<u64>>());

        // Vec data (the actual node IDs)
        let vec_data: usize = self
            .chunk_nodes
            .values()
            .map(|v| v.capacity() * std::mem::size_of::<u64>())
            .sum();

        std::mem::size_of::<Self>() + map_overhead + vec_data
    }

    /// Get a compact report of the physical layout statistics.
    pub fn stats(&self) -> ChunkPhysicalStats {
        let chunk_count = self.chunk_nodes.len();
        let total_nodes: usize = self.chunk_nodes.values().map(|v| v.len()).sum();

        let max_chunk_size = self
            .chunk_nodes
            .values()
            .map(|v| v.len())
            .max()
            .unwrap_or(0);

        let min_chunk_size = self
            .chunk_nodes
            .values()
            .map(|v| v.len())
            .min()
            .unwrap_or(0);

        let avg_chunk_size = if chunk_count > 0 {
            total_nodes as f64 / chunk_count as f64
        } else {
            0.0
        };

        ChunkPhysicalStats {
            chunk_count,
            total_nodes,
            avg_chunk_size,
            max_chunk_size,
            min_chunk_size,
            memory_bytes: self.memory_usage_bytes(),
            bytes_per_node: if total_nodes > 0 {
                self.memory_usage_bytes() as f64 / total_nodes as f64
            } else {
                0.0
            },
        }
    }

    /// Check if this layout provides better locality than the given ChunkIndex.
    ///
    /// Returns true if all chunk node lists are sorted and contiguous.
    pub fn has_locality(&self) -> bool {
        // All vectors should be sorted for locality benefits
        self.chunk_nodes
            .values()
            .all(|v| v.windows(2).all(|w| w[0] <= w[1]))
    }

    /// Clear all data from the layout.
    pub fn clear(&mut self) {
        self.chunk_nodes.clear();
        self.total_nodes = 0;
    }

    /// Returns true if the layout contains no nodes.
    pub fn is_empty(&self) -> bool {
        self.total_nodes == 0
    }
}

impl Default for ChunkPhysicalLayout {
    fn default() -> Self {
        Self::new()
    }
}

/// Statistics about the physical layout.
#[derive(Debug, Clone, Copy)]
pub struct ChunkPhysicalStats {
    /// Number of chunks with nodes.
    pub chunk_count: usize,
    /// Total number of nodes.
    pub total_nodes: usize,
    /// Average nodes per chunk.
    pub avg_chunk_size: f64,
    /// Maximum nodes in any chunk.
    pub max_chunk_size: usize,
    /// Minimum nodes in any chunk.
    pub min_chunk_size: usize,
    /// Total memory usage in bytes.
    pub memory_bytes: usize,
    /// Average bytes per node.
    pub bytes_per_node: f64,
}

/// Compare locality between ChunkIndex (logical) and ChunkPhysicalLayout (physical).
///
/// This function measures how scattered node access would be using each approach.
pub fn compare_locality(index: &ChunkIndex, layout: &ChunkPhysicalLayout, chunk_id: ChunkId) -> LocalityComparison {
    // Get nodes from logical index
    let logical_nodes: Vec<u64> = index.get_nodes_in_chunk(chunk_id).to_vec();

    // Get nodes from physical layout
    let physical_nodes: Vec<u64> = layout.get_chunk_slice(chunk_id).to_vec();

    // Calculate scatter metric for logical access
    // (how many "jumps" in node ID space)
    let logical_scatter = if logical_nodes.len() > 1 {
        logical_nodes
            .windows(2)
            .map(|w| (w[1] as i64 - w[0] as i64).abs() as u64)
            .sum::<u64>() as f64
            / (logical_nodes.len() - 1) as f64
    } else {
        0.0
    };

    // Physical layout should have minimal scatter (sorted IDs)
    let physical_scatter = if physical_nodes.len() > 1 {
        physical_nodes
            .windows(2)
            .map(|w| (w[1] as i64 - w[0] as i64).abs() as u64)
            .sum::<u64>() as f64
            / (physical_nodes.len() - 1) as f64
    } else {
        0.0
    };

    LocalityComparison {
        chunk_id,
        node_count: logical_nodes.len(),
        logical_scatter,
        physical_scatter,
        improvement_factor: if logical_scatter > 0.0 {
            logical_scatter / physical_scatter.max(1.0)
        } else {
            1.0
        },
    }
}

/// Result of comparing locality between logical and physical access.
#[derive(Debug, Clone, Copy)]
pub struct LocalityComparison {
    /// The chunk that was compared.
    pub chunk_id: ChunkId,
    /// Number of nodes in the chunk.
    pub node_count: usize,
    /// Average "jump" distance in logical access.
    pub logical_scatter: f64,
    /// Average "jump" distance in physical access (should be ~1.0).
    pub physical_scatter: f64,
    /// How much better physical is than logical.
    pub improvement_factor: f64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunk::ChunkId;
    use crate::NodePoint;

    fn create_test_nodes(count: usize, chunk_size: f32) -> Vec<NodePoint> {
        let mut nodes = Vec::with_capacity(count);
        for i in 0..count {
            let x = (i as f32 * 10.0) % (chunk_size * 4.0);
            let y = (i as f32 * 10.0) % (chunk_size * 4.0);
            let z = (i as f32 * 10.0) % (chunk_size * 4.0);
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
    fn test_physical_layout_from_nodes() {
        let nodes = create_test_nodes(100, DEFAULT_CHUNK_SIZE);
        let layout = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());

        // Should have indexed all nodes
        assert_eq!(layout.node_count(), 100);

        // Should have some chunks
        assert!(layout.chunk_count() > 0);

        // All nodes should be accessible
        let total_in_chunks: usize = layout.iter().map(|(_, nodes)| nodes.len()).sum();
        assert_eq!(total_in_chunks, 100);
    }

    #[test]
    fn test_physical_layout_sorted_within_chunks() {
        let nodes = create_test_nodes(1000, DEFAULT_CHUNK_SIZE);
        let layout = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());

        // All chunks should have sorted node IDs
        for (_, node_ids) in layout.iter() {
            let is_sorted = node_ids.windows(2).all(|w| w[0] <= w[1]);
            assert!(is_sorted, "Node IDs within chunk should be sorted");
        }
    }

    #[test]
    fn test_physical_layout_has_locality() {
        let nodes = create_test_nodes(1000, DEFAULT_CHUNK_SIZE);
        let layout = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());

        assert!(layout.has_locality(), "Layout should have locality (sorted chunks)");
    }

    #[test]
    fn test_get_chunk_slice() {
        let nodes = vec![
            NodePoint { id: 5, x: 32.0, y: 32.0, z: 32.0 },
            NodePoint { id: 1, x: 33.0, y: 32.0, z: 32.0 },
            NodePoint { id: 9, x: 34.0, y: 32.0, z: 32.0 },
        ];
        // These should all be in chunk (0,0,0)

        let layout = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());
        let slice = layout.get_chunk_slice(ChunkId::new(0, 0, 0));

        // Should be sorted: [1, 5, 9]
        assert_eq!(slice, &[1, 5, 9]);
    }

    #[test]
    fn test_chunk_with_neighbors() {
        let nodes = vec![
            NodePoint { id: 1, x: 32.0, y: 32.0, z: 32.0 }, // chunk (0,0,0)
            NodePoint { id: 2, x: 96.0, y: 32.0, z: 32.0 }, // chunk (1,0,0)
            NodePoint { id: 3, x: -32.0, y: 32.0, z: 32.0 }, // chunk (-1,0,0)
        ];

        let layout = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());
        let neighbors = layout.get_chunk_with_neighbors(ChunkId::new(0, 0, 0));

        // Should contain all 3 nodes
        assert_eq!(neighbors.len(), 3);
        assert!(neighbors.contains(&1));
        assert!(neighbors.contains(&2));
        assert!(neighbors.contains(&3));
    }

    #[test]
    fn test_physical_layout_from_chunk_index() {
        use crate::chunk::ChunkIndex;

        let nodes = create_test_nodes(500, DEFAULT_CHUNK_SIZE);
        let index = ChunkIndex::from_nodes(&nodes, ChunkConfig::default());
        let layout = ChunkPhysicalLayout::from_chunk_index(&index);

        // Should have same node count
        assert_eq!(layout.node_count(), index.len());

        // Should have same chunk count
        assert_eq!(layout.chunk_count(), index.statistics().chunk_count);
    }

    #[test]
    fn test_memory_usage() {
        let nodes = create_test_nodes(10000, DEFAULT_CHUNK_SIZE);
        let layout = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());

        let mem = layout.memory_usage_bytes();
        let bytes_per_node = mem as f64 / 10000.0;

        // Should be roughly 8 bytes per node plus overhead
        assert!(bytes_per_node < 20.0, "Memory per node should be < 20 bytes, got {:.1}", bytes_per_node);
    }

    #[test]
    fn test_stats() {
        let nodes = create_test_nodes(1000, DEFAULT_CHUNK_SIZE);
        let layout = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());

        let stats = layout.stats();

        assert_eq!(stats.total_nodes, 1000);
        assert!(stats.chunk_count > 0);
        assert!(stats.avg_chunk_size > 0.0);
        assert!(stats.max_chunk_size >= stats.min_chunk_size);
        assert!(stats.memory_bytes > 0);
    }

    #[test]
    fn test_iter_chunk() {
        let nodes = vec![
            NodePoint { id: 5, x: 32.0, y: 32.0, z: 32.0 },
            NodePoint { id: 1, x: 33.0, y: 32.0, z: 32.0 },
            NodePoint { id: 9, x: 34.0, y: 32.0, z: 32.0 },
        ];

        let layout = ChunkPhysicalLayout::from_nodes(&nodes, ChunkConfig::default());
        let collected: Vec<u64> = layout.iter_chunk(ChunkId::new(0, 0, 0)).collect();

        // Should be sorted
        assert_eq!(collected, vec![1, 5, 9]);
    }
}
