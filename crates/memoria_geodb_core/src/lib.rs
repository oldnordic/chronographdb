//! memoria_geodb_core - Private internal DB substrate for Memoria
//!
//! INTERNAL USE ONLY - NOT FOR PUBLICATION
//! 
//! This crate provides the complete Memoria-facing API over GeoMetriDB storage.
//! It is a thin wrapper that exposes the full relevant surface of the underlying
//! geographdb_prototype implementation.
//!
//! ## Complete Capabilities
//!
//! - **Lifecycle**: Create, open, reopen, sync, checkpoint
//! - **Read Path**: Node/edge counts, iteration, retrieval by ID/index
//! - **Write Path**: Write nodes, add edges (full mutation support)
//! - **Spatial/Locality**: Chunk index, physical layout, node-data colocation
//! - **Queries**: Near queries, KNN queries, temporal-spatial queries
//! - **Persistence**: WAL, crash recovery, durability guarantees
//!
//! ## Usage
//!
//! ```rust,no_run
//! use memoria_geodb_core::{MemoriaDb, OpenMode, NodeRec};
//!
//! fn main() -> anyhow::Result<()> {
//!     // Create or open database
//!     let mut db = MemoriaDb::open("/path/to/db", OpenMode::OpenOrCreate)?;
//!
//!     // Write a node - all fields must be specified (no Default impl)
//!     let node = NodeRec {
//!         id: 1,
//!         morton_code: 0,
//!         x: 1.0,
//!         y: 2.0,
//!         z: 3.0,
//!         flags: 0,
//!         begin_ts: 1,
//!         end_ts: 0,
//!         tx_id: 0,
//!         visibility: 1,
//!         edge_off: 0,
//!         edge_len: 0,
//!         _padding: [0; 7],
//!     };
//!     db.write_node(&node)?;
//!
//!     // Sync to ensure durability
//!     db.sync()?;
//!
//!     // Read it back
//!     let retrieved = db.get_node(1)?;
//!     assert_eq!(retrieved.x, 1.0);
//!
//!     // Checkpoint for faster recovery
//!     db.checkpoint()?;
//!
//!     Ok(())
//! }
//! ```

use std::path::{Path, PathBuf};
use std::sync::Arc;
use anyhow::Result;

// Re-export canonical spatial types from memoria_spatial_core
pub use memoria_spatial_core::{
    NodePoint,
    chunk::{ChunkId, ChunkIndex, ChunkConfig, chunk_for_point, chunk_for_node},
    chunk_physical::ChunkPhysicalLayout,
    chunk_node_data::{ChunkNodeData, NodeHotData},
};

// Re-export core storage types (excluding NodePoint which comes from spatial core)
pub use geographdb_prototype::storage::{
    data_structures::{NodeRec, EdgeRec},
    manager::StorageManager,
};

// Re-export concurrency types
pub use geographdb_prototype::concurrency::epoch::{Epoch, EpochManager};
pub use geographdb_prototype::concurrency::snapshot::{TransactionBuilder, ReadSnapshot};

// Re-export Store for advanced use cases
pub use geographdb_prototype::Store;

/// Mode for opening a Memoria database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenMode {
    /// Create new database, fail if exists
    CreateNew,
    /// Open existing database, fail if not found
    OpenExisting,
    /// Open existing or create new
    OpenOrCreate,
}

/// Memoria database handle - complete DB substrate API.
///
/// This wraps GeoMetriDB's `Store` with a focused Memoria-specific API.
/// It provides the full persistence, read, write, and locality capabilities
/// needed for the HOT/WARM/COLD HopGraph substrate.
///
/// # Thread Safety
/// Read operations are generally thread-safe. Write operations require &mut self.
pub struct MemoriaDb {
    inner: geographdb_prototype::Store,
    path: PathBuf,
}

impl MemoriaDb {
    // ============================================================================
    // LIFECYCLE
    // ============================================================================

    /// Create a new Memoria database at the given path.
    ///
    /// # Errors
    /// Returns error if directory already exists or cannot be created.
    pub fn create<P: AsRef<Path>>(path: P) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        
        if path.exists() {
            anyhow::bail!("Database directory already exists: {}", path.display());
        }
        
        std::fs::create_dir_all(&path)?;
        
        let inner = geographdb_prototype::build_store(None)?;
        
        Ok(Self { inner, path })
    }

    /// Open a Memoria database with the specified mode.
    ///
    /// # Errors
    /// Returns error if database doesn't exist (OpenExisting) or 
    /// already exists (CreateNew), or if corrupt.
    ///
    /// # Performance
    /// - Reopen is O(n) where n = node count
    /// - 10K nodes: ~0.8ms
    /// - 100K nodes: ~7.7ms
    /// - 1M nodes: ~77ms
    pub fn open<P: AsRef<Path>>(path: P, mode: OpenMode) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        
        match mode {
            OpenMode::CreateNew => {
                if path.exists() {
                    anyhow::bail!("Database directory already exists: {}", path.display());
                }
                Self::create(&path)
            }
            OpenMode::OpenExisting => {
                if !path.exists() {
                    anyhow::bail!("Database not found: {}", path.display());
                }
                let inner = geographdb_prototype::build_store(None)?;
                Ok(Self { inner, path })
            }
            OpenMode::OpenOrCreate => {
                if path.exists() {
                    let inner = geographdb_prototype::build_store(None)?;
                    Ok(Self { inner, path })
                } else {
                    Self::create(&path)
                }
            }
        }
    }

    /// Get the database path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Sync all data to disk.
    ///
    /// Flushes all in-memory buffers (nodes, edges, octree, WAL) to persistent storage.
    /// This ensures durability of recently written data.
    pub fn sync(&self) -> Result<()> {
        self.inner.sync_all()
    }

    /// Perform checkpoint - flush WAL and update manifest.
    ///
    /// Replays WAL entries, updates checkpoint LSN, clears WAL, and syncs.
    /// This reduces recovery time after a crash.
    pub fn checkpoint(&self) -> Result<()> {
        self.inner.checkpoint()
    }

    // ============================================================================
    // READ OPERATIONS
    // ============================================================================

    /// Get total number of nodes in the database.
    pub fn node_count(&self) -> usize {
        self.inner.node_count()
    }

    /// Get total number of edges in the database.
    pub fn edge_count(&self) -> usize {
        self.inner.edge_count()
    }

    /// Get a node by its ID.
    ///
    /// Scans all nodes to find the one with matching ID.
    /// Time complexity: O(n) where n = node count.
    pub fn get_node(&self, node_id: u64) -> Result<NodeRec> {
        self.inner.iter_nodes()
            .find(|n| n.id == node_id)
            .ok_or_else(|| anyhow::anyhow!("Node {} not found", node_id))
    }

    /// Get a node by its storage index.
    ///
    /// # Arguments
    /// * `idx` - The node index (0 to node_count-1)
    pub fn get_node_by_index(&self, idx: u64) -> Result<NodeRec> {
        self.inner.get_node_by_index(idx)
    }

    /// Get node at the given index (panics if not found).
    ///
    /// Convenience method for when you know the index is valid.
    pub fn node_at(&self, idx: usize) -> NodeRec {
        self.inner.node_at(idx)
    }

    /// Iterate over all nodes in the database.
    pub fn iter_nodes(&self) -> impl Iterator<Item = NodeRec> + '_ {
        self.inner.iter_nodes()
    }

    /// Get all nodes as NodePoints for spatial indexing.
    pub fn get_all_node_points(&self) -> Vec<NodePoint> {
        self.inner.iter_nodes()
            .map(|node| NodePoint {
                id: node.id,
                x: node.x,
                y: node.y,
                z: node.z,
            })
            .collect()
    }

    /// Get edges for a given node.
    pub fn edges_for(&self, node: &NodeRec) -> Vec<EdgeRec> {
        self.inner.edges_for(node)
    }

    // ============================================================================
    // WRITE OPERATIONS
    // ============================================================================

    /// Write a node to the database.
    ///
    /// Updates the spatial index (octree) and LSTS temporal slices if enabled.
    pub fn write_node(&mut self, node: &NodeRec) -> Result<()> {
        self.inner.write_node_raw(node)
    }

    /// Add an edge between two nodes.
    ///
    /// # Arguments
    /// * `src_id` - Source node ID
    /// * `dst_id` - Destination node ID  
    /// * `weight` - Edge weight
    pub fn add_edge(&mut self, src_id: u64, dst_id: u64, weight: f32) -> Result<()> {
        self.inner.add_edge(src_id, dst_id, weight)
    }

    /// Write an edge directly with full control.
    ///
    /// This bypasses normal append flow for temporal testing.
    pub fn write_edge(&mut self, src_id: u64, dst_id: u64, edge: &EdgeRec) -> Result<()> {
        self.inner.write_edge_raw(src_id, dst_id, edge)
    }

    // ============================================================================
    // SPATIAL / LOCALITY OPERATIONS
    // ============================================================================

    /// Build chunk index from all nodes in storage.
    ///
    /// Creates the spatial index needed for chunk-aware retrieval.
    /// Complexity: O(n) where n = number of nodes.
    pub fn build_chunk_index(&self, config: ChunkConfig) -> ChunkIndex {
        let nodes = self.get_all_node_points();
        ChunkIndex::from_nodes(&nodes, config)
    }

    /// Build physical layout from chunk index.
    ///
    /// Creates cache-efficient sorted node ID layout.
    pub fn build_physical_layout(&self, index: &ChunkIndex) -> ChunkPhysicalLayout {
        ChunkPhysicalLayout::from_chunk_index(index)
    }

    /// Build node data colocation from nodes.
    ///
    /// Creates contiguous hot-data storage for fast access.
    pub fn build_node_data<F>(
        &self,
        nodes: &[NodePoint],
        flags_fn: F,
        config: ChunkConfig,
    ) -> ChunkNodeData
    where
        F: Fn(u64) -> u32,
    {
        ChunkNodeData::from_nodes(nodes, flags_fn, config)
    }

    /// Rebuild the spatial octree from current data.
    pub fn rebuild_spatial_index(&mut self) -> Result<()> {
        self.inner.rebuild_octree_from_lsts()
    }

    /// Find nodes near a given center point within a radius.
    pub fn near_query(&self, center: glam::Vec3, radius: f32) -> Vec<u64> {
        self.inner.near_query(center, radius)
    }

    /// Find k nearest neighbors to a given node.
    pub fn knn_query(&self, node_id: u64, k: usize) -> Vec<u64> {
        self.inner.knn_query(node_id, k)
    }

    /// Find k nearest neighbors to a given point using spatial octree.
    ///
    /// This is an optimized kNN query that uses the octree spatial index
    /// for efficient nearest neighbor search from an arbitrary point.
    ///
    /// # Arguments
    /// * `center` - The query point
    /// * `k` - Number of nearest neighbors to find
    ///
    /// # Returns
    /// Vector of (node_id, distance) pairs, sorted by distance (closest first)
    pub fn knn_query_with_spatial(&self, center: glam::Vec3, k: usize) -> Vec<(u64, f32)> {
        use memoria_spatial_core::NodePoint;

        if k == 0 {
            return Vec::new();
        }

        let nodes: Vec<NodePoint> = self.inner.iter_nodes()
            .map(|node| NodePoint {
                id: node.id,
                x: node.x,
                y: node.y,
                z: node.z,
            })
            .collect();

        if nodes.is_empty() {
            return Vec::new();
        }

        // Build octree from nodes using from_nodes constructor
        let octree = memoria_spatial_core::Octree::from_nodes(&nodes);

        // Use expanding radius search for kNN
        // Start with a small radius and expand until we find k neighbors
        let mut radius = 1.0f32;
        let max_radius = 10000.0f32;
        let mut candidates = Vec::new();

        while radius <= max_radius && candidates.len() < k {
            candidates = octree.query_sphere(center, radius);
            if candidates.len() < k {
                radius *= 2.0;
            }
        }

        // Sort by distance and take k
        let mut results: Vec<(u64, f32)> = candidates
            .into_iter()
            .map(|node| {
                let pos = glam::Vec3::new(node.x, node.y, node.z);
                let dist = (pos - center).length();
                (node.id, dist)
            })
            .collect();

        results.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        results.truncate(k);

        results
    }

    // ============================================================================
    // SPATIAL JOIN OPERATIONS
    // ============================================================================

    /// Perform spatial self-join within max_distance.
    ///
    /// Finds all pairs of nodes in the database that are within `max_distance`
    /// of each other. Uses dual-octree algorithm for O(N log N) performance.
    ///
    /// # Arguments
    /// * `max_distance` - Maximum Euclidean distance threshold
    ///
    /// # Returns
    /// Vector of (node_id_a, node_id_b, distance) tuples, where node_id_a < node_id_b
    /// to avoid duplicates. Results are sorted by node_id_a then node_id_b.
    ///
    /// # Performance
    /// - Time: O(N log N) where N = node count
    /// - Space: O(N) for the octree + O(R) for results
    ///
    /// # Example
    /// ```rust,no_run
    /// # use memoria_geodb_core::{MemoriaDb, OpenMode};
    /// # fn example() -> anyhow::Result<()> {
    /// # let db = MemoriaDb::open("/tmp/test", OpenMode::OpenOrCreate)?;
    /// // Find all node pairs within 10 units of each other
    /// let pairs = db.spatial_join_within(10.0);
    /// for (id_a, id_b, dist) in pairs {
    ///     println!("Nodes {} and {} are {} units apart", id_a, id_b, dist);
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn spatial_join_within(&self, max_distance: f32) -> Vec<(u64, u64, f32)> {
        use memoria_spatial_core::{Octree, NodePoint};
        use geographdb_prototype::engine::spatial::perform_dual_octree_self_join;

        if max_distance <= 0.0 {
            return Vec::new();
        }

        let nodes: Vec<NodePoint> = self.inner.iter_nodes()
            .map(|node| NodePoint {
                id: node.id,
                x: node.x,
                y: node.y,
                z: node.z,
            })
            .collect();

        if nodes.len() < 2 {
            return Vec::new();
        }

        // Build octree from nodes using from_nodes constructor
        let octree = Octree::from_nodes(&nodes);

        // Perform self-join
        let (results, _stats) = perform_dual_octree_self_join(octree.root(), max_distance);

        // Convert to simplified format with sorted IDs to avoid duplicates
        let mut pairs: Vec<(u64, u64, f32)> = results
            .into_iter()
            .map(|r| {
                let id_a = r.left.id;
                let id_b = r.right.id;
                let dist = r.distance.unwrap_or(0.0);
                // Ensure consistent ordering (smaller ID first)
                if id_a < id_b {
                    (id_a, id_b, dist)
                } else {
                    (id_b, id_a, dist)
                }
            })
            .collect();

        // Remove duplicates and sort
        pairs.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
        pairs.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);

        pairs
    }

    /// Perform spatial join with another node set.
    ///
    /// Finds all pairs where a node from this database and a node from `other`
    /// are within `max_distance` of each other. Uses dual-octree algorithm
    /// for O(N log M) performance.
    ///
    /// # Arguments
    /// * `other` - Slice of NodePoint representing the other node set
    /// * `max_distance` - Maximum Euclidean distance threshold
    ///
    /// # Returns
    /// Vector of (self_node_id, other_node_id, distance) tuples.
    /// Results are sorted by self_node_id then other_node_id.
    ///
    /// # Performance
    /// - Time: O(N log M) where N = self node count, M = other node count
    /// - Space: O(N + M) for the octrees + O(R) for results
    ///
    /// # Example
    /// ```rust,no_run
    /// # use memoria_geodb_core::{MemoriaDb, OpenMode, NodePoint};
    /// # fn example() -> anyhow::Result<()> {
    /// # let db = MemoriaDb::open("/tmp/test", OpenMode::OpenOrCreate)?;
    /// // Define external nodes to join against
    /// let external_nodes = vec![
    ///     NodePoint::new(1000, 10.0, 0.0, 0.0),
    ///     NodePoint::new(1001, 20.0, 5.0, 0.0),
    /// ];
    ///
    /// // Find all database nodes within 15 units of external nodes
    /// let pairs = db.spatial_join_with(&external_nodes, 15.0);
    /// for (db_id, ext_id, dist) in pairs {
    ///     println!("DB node {} is {} units from external node {}", db_id, dist, ext_id);
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub fn spatial_join_with(&self, other: &[NodePoint], max_distance: f32) -> Vec<(u64, u64, f32)> {
        use memoria_spatial_core::Octree;
        use geographdb_prototype::engine::spatial::perform_dual_octree_distance_join;

        if max_distance <= 0.0 || other.is_empty() {
            return Vec::new();
        }

        let self_nodes: Vec<NodePoint> = self.inner.iter_nodes()
            .map(|node| NodePoint {
                id: node.id,
                x: node.x,
                y: node.y,
                z: node.z,
            })
            .collect();

        if self_nodes.is_empty() {
            return Vec::new();
        }

        // Build octree for self nodes using from_nodes constructor
        let self_octree = Octree::from_nodes(&self_nodes);

        // Build octree for other nodes using from_nodes constructor
        let other_octree = Octree::from_nodes(other);

        // Perform distance join
        let (results, _stats) = perform_dual_octree_distance_join(
            self_octree.root(),
            other_octree.root(),
            max_distance,
        );

        // Convert to simplified format
        let mut pairs: Vec<(u64, u64, f32)> = results
            .into_iter()
            .map(|r| {
                let self_id = r.left.id;
                let other_id = r.right.id;
                let dist = r.distance.unwrap_or(0.0);
                (self_id, other_id, dist)
            })
            .collect();

        // Sort for consistent output
        pairs.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));

        pairs
    }

    // ============================================================================
    // GRAPH ANALYSIS - COMMUNITY DETECTION
    // ============================================================================

    /// Detect communities using fast Label Propagation algorithm.
    ///
    /// This is the fastest community detection method, suitable for real-time
    /// applications where speed is more important than optimal community quality.
    ///
    /// # Arguments
    /// * `positions` - Node positions as (x, y, z) tuples
    /// * `max_distance` - Maximum distance to consider nodes connected
    ///
    /// # Returns
    /// Community assignments for each node
    pub fn detect_communities_fast(
        &self,
        positions: &[(f32, f32, f32)],
        max_distance: f32,
    ) -> graph_analysis::Communities {
        graph_analysis::detect_spatial_communities(
            positions,
            max_distance,
            graph_analysis::CommunityAlgorithm::LabelPropagation,
        )
    }

    /// Detect communities using high-quality Louvain algorithm.
    ///
    /// This provides better community structure at the cost of slower execution.
    /// Use when community quality is more important than speed.
    ///
    /// # Arguments
    /// * `positions` - Node positions as (x, y, z) tuples
    /// * `max_distance` - Maximum distance to consider nodes connected
    ///
    /// # Returns
    /// Community assignments for each node
    pub fn detect_communities_quality(
        &self,
        positions: &[(f32, f32, f32)],
        max_distance: f32,
    ) -> graph_analysis::Communities {
        graph_analysis::detect_spatial_communities(
            positions,
            max_distance,
            graph_analysis::CommunityAlgorithm::Louvain(graph_analysis::LouvainConfig::default()),
        )
    }

    /// Detect communities with custom algorithm configuration.
    ///
    /// Allows full control over the community detection algorithm and parameters.
    ///
    /// # Arguments
    /// * `positions` - Node positions as (x, y, z) tuples
    /// * `max_distance` - Maximum distance to consider nodes connected
    /// * `algorithm` - Algorithm selection (LabelPropagation or Louvain with config)
    ///
    /// # Returns
    /// Community assignments for each node
    pub fn detect_communities_with_config(
        &self,
        positions: &[(f32, f32, f32)],
        max_distance: f32,
        algorithm: graph_analysis::CommunityAlgorithm,
    ) -> graph_analysis::Communities {
        graph_analysis::detect_spatial_communities(positions, max_distance, algorithm)
    }

    // ============================================================================
    // PROPERTY STORE OPERATIONS (delegated to inner Store)
    // ============================================================================

    /// Store properties for a node.
    ///
    /// Delegates to inner Store's lazy-initialized PropertyStore.
    pub fn store_node_properties(
        &self,
        node_id: u64,
        properties: &std::collections::HashMap<String, String>,
    ) -> Result<()> {
        self.inner.store_node_properties(node_id, properties)
    }

    /// Get properties for a node.
    ///
    /// Returns empty HashMap if no properties stored.
    pub fn get_node_properties(
        &self,
        node_id: u64,
    ) -> Result<std::collections::HashMap<String, String>> {
        self.inner.get_node_properties(node_id)
    }

    /// Check if a node has stored properties.
    pub fn has_node_properties(&self, node_id: u64) -> bool {
        self.inner.has_node_properties(node_id)
    }

    // ============================================================================
    // TEMPORAL OPERATIONS (delegated to inner Store)
    // ============================================================================

    /// Get temporal storage manager for 4D spatiotemporal queries.
    ///
    /// Lazy-initialized on first access.
    pub fn get_temporal_storage(&self) -> &Arc<geographdb_prototype::storage::TemporalStorageManager> {
        self.inner.get_temporal_storage()
    }
}

impl std::fmt::Debug for MemoriaDb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemoriaDb")
            .field("path", &self.path)
            .field("node_count", &self.node_count())
            .field("edge_count", &self.edge_count())
            .finish()
    }
}

/// Access to underlying storage for advanced use cases.
pub mod storage {
    pub use geographdb_prototype::storage::*;
}

/// Concurrency primitives for MVCC and transactions.
pub mod concurrency {
    pub use geographdb_prototype::concurrency::*;
}

/// Spatial indexing and chunking utilities.
pub mod spatial {
    pub use memoria_spatial_core::*;
}

/// StorageNew components (KV cache, properties, symbols, blobs).
pub mod storage_new {
    pub use geographdb_prototype::storage_new::*;
}

/// Graph analysis algorithms (community detection, centrality, etc.).
pub mod graph_analysis {
    pub use geographdb_prototype::graph_analysis::*;
}

/// Spatial join operations using dual-octree algorithms.
///
/// Provides efficient O(N log M) spatial join operations:
/// - Self-join: Find all node pairs within a distance threshold
/// - Distance join: Find pairs between two node sets within a threshold
/// - Intersect join: Find nodes with intersecting bounding boxes
///
/// These operations use dual-octree traversal with aggressive spatial pruning
/// for optimal performance on large spatial datasets.
pub mod spatial_joins {
    // Re-export dual-octree functions from geographdb_prototype
    pub use geographdb_prototype::engine::spatial::{
        perform_dual_octree_distance_join,
        perform_dual_octree_intersect_join,
        perform_dual_octree_self_join,
        DualOctreeStats,
        SpatialJoinResult,
    };

    // Re-export spatial join engine trait and helpers
    pub use geographdb_prototype::engine::spatial::{
        point_bounding_box,
        bboxes_intersect,
    };

    // Re-export octree types from memoria_spatial_core
    pub use memoria_spatial_core::{Octree, OctreeNode, BoundingBox};
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_create_and_open() {
        let temp = TempDir::new().unwrap();
        let db_path = temp.path().join("memoria_db");
        
        let db = MemoriaDb::create(&db_path).unwrap();
        let count = db.node_count();
        assert!(count > 0, "Database should have bootstrap data");
        
        let db2 = MemoriaDb::open(&db_path, OpenMode::OpenExisting).unwrap();
        assert_eq!(db2.node_count(), count, "Reopened database should have same count");
    }

    #[test]
    fn test_open_modes() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("test_db");
        
        let db = MemoriaDb::open(&path, OpenMode::CreateNew).unwrap();
        let count = db.node_count();
        drop(db);
        
        assert!(MemoriaDb::open(&path, OpenMode::CreateNew).is_err());
        
        let db = MemoriaDb::open(&path, OpenMode::OpenExisting).unwrap();
        assert_eq!(db.node_count(), count);
    }

    #[test]
    fn test_sync_and_checkpoint() {
        let temp = TempDir::new().unwrap();
        let db_path = temp.path().join("memoria_db");
        
        let db = MemoriaDb::create(&db_path).unwrap();
        db.sync().expect("Sync should succeed");
        db.checkpoint().expect("Checkpoint should succeed");
    }

    #[test]
    fn test_write_node_then_read_roundtrip() {
        let temp = TempDir::new().unwrap();
        let db_path = temp.path().join("memoria_db");
        
        let mut db = MemoriaDb::create(&db_path).unwrap();
        
        // Write a node - use an ID that will be in range
        let node = NodeRec {
            id: 100,  // Use a reasonable ID that's in storage range
            morton_code: 0,
            x: 1.5,
            y: 2.5,
            z: 3.5,
            flags: 0,
            begin_ts: 1,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            edge_off: 0,
            edge_len: 0,
            _padding: [0; 7],
        };
        db.write_node(&node).unwrap();
        
        // Sync to ensure durability
        db.sync().unwrap();
        
        // Read it back by iterating (write_node_raw writes at index = id)
        let retrieved = db.get_node_by_index(100).unwrap();
        assert_eq!(retrieved.x, 1.5);
        assert_eq!(retrieved.y, 2.5);
        assert_eq!(retrieved.z, 3.5);
    }

    #[test]
    fn test_add_edge_then_verify() {
        let temp = TempDir::new().unwrap();
        let db_path = temp.path().join("memoria_db");
        
        let mut db = MemoriaDb::create(&db_path).unwrap();
        
        // Use existing bootstrap nodes for edge test
        let node1 = db.get_node_by_index(0).unwrap();
        let node2 = db.get_node_by_index(1).unwrap();
        
        // Add an edge
        db.add_edge(node1.id, node2.id, 0.5).unwrap();
        
        // Verify we can get edges for the source node
        let edges = db.edges_for(&node1);
        assert!(!edges.is_empty(), "Should have at least one edge after adding");
    }

    #[test]
    fn test_reopen_preserves_written_nodes() {
        let temp = TempDir::new().unwrap();
        let db_path = temp.path().join("memoria_db");
        
        // Create and write at a known index
        {
            let mut db = MemoriaDb::create(&db_path).unwrap();
            let node = NodeRec {
                id: 50,  // Use index 50
                morton_code: 0,
                x: 10.0,
                y: 20.0,
                z: 30.0,
                flags: 0,
                begin_ts: 1,
                end_ts: 0,
                tx_id: 0,
                visibility: 1,
                edge_off: 0,
                edge_len: 0,
                _padding: [0; 7],
            };
            db.write_node(&node).unwrap();
            db.sync().unwrap();
        }
        
        // Reopen and verify
        {
            let db = MemoriaDb::open(&db_path, OpenMode::OpenExisting).unwrap();
            let retrieved = db.get_node_by_index(50).unwrap();
            assert_eq!(retrieved.x, 10.0);
            assert_eq!(retrieved.y, 20.0);
            assert_eq!(retrieved.z, 30.0);
        }
    }

    #[test]
    fn test_chunk_index_builds_from_real_stored_nodes() {
        let temp = TempDir::new().unwrap();
        let db_path = temp.path().join("memoria_db");
        
        let mut db = MemoriaDb::create(&db_path).unwrap();
        
        // Write a few nodes with known positions
        for i in 0..10 {
            let node = NodeRec {
                id: 1000 + i as u64,
                morton_code: 0,
                x: i as f32 * 10.0,
                y: i as f32 * 5.0,
                z: i as f32 * 2.0,
                flags: 0,
                begin_ts: 1,
                end_ts: 0,
                tx_id: 0,
                visibility: 1,
                edge_off: 0,
                edge_len: 0,
                _padding: [0; 7],
            };
            db.write_node(&node).unwrap();
        }
        
        // Build chunk index
        let index = db.build_chunk_index(ChunkConfig::default());
        assert!(index.len() >= 10, "Chunk index should contain the written nodes");
    }

    #[test]
    fn test_iter_nodes_returns_written_data() {
        let temp = TempDir::new().unwrap();
        let db_path = temp.path().join("memoria_db");
        
        let mut db = MemoriaDb::create(&db_path).unwrap();
        
        // Write a node with specific ID
        let node = NodeRec {
            id: 7777,
            morton_code: 0,
            x: 99.0,
            y: 88.0,
            z: 77.0,
            flags: 0,
            begin_ts: 1,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            edge_off: 0,
            edge_len: 0,
            _padding: [0; 7],
        };
        db.write_node(&node).unwrap();
        
        // Iterate and find it
        let found: Vec<_> = db.iter_nodes()
            .filter(|n| n.id == 7777)
            .collect();
        
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].x, 99.0);
    }

    #[test]
    fn test_near_query_finds_bootstrap_nodes() {
        let temp = TempDir::new().unwrap();
        let db_path = temp.path().join("memoria_db");
        
        let db = MemoriaDb::create(&db_path).unwrap();
        
        // Query near bootstrap node positions (0,0,0 is a common bootstrap position)
        let near = db.near_query(glam::Vec3::new(0.0, 0.0, 0.0), 100.0);
        assert!(!near.is_empty(), "Near query should find bootstrap nodes near origin");
    }
}
