//! Public API for GeoGraphDB - 3D-native graph database.
//!
//! This module provides an ergonomic, type-safe interface to GeoGraphDB's
//! spatiotemporal query engine.

mod ingestion;
mod query_builder;
mod types;

pub use ingestion::{import_edges_csv, import_nodes_csv};
pub use query_builder::QueryBuilder;
pub use types::{Edge, Node, QueryResults};

use crate::engine::temporal::TemporalQueryEngine;
use crate::spatial::octree::BoundingBox;
use crate::{build_store, Store};
use anyhow::Result;
use std::collections::HashMap;
use std::sync::Arc;

/// Main entry point for GeoGraphDB.
///
/// # Example
/// ```no_run
/// use geographdb_prototype::GeoGraph;
///
/// let db = GeoGraph::open("./data/mydb")?;
/// let node_id = db.insert_node(48.8566, 2.3522, 0.0, Default::default())?;
/// # Ok::<(), anyhow::Error>(())
/// ```
pub struct GeoGraph {
    store: Arc<Store>,
}

impl GeoGraph {
    /// Open or create a GeoGraphDB database.
    ///
    /// # Arguments
    /// * `path` - Base path for database files (will be created if not exists)
    ///
    /// # Returns
    /// A `GeoGraph` instance ready for queries and insertions.
    pub fn open(path: &str) -> Result<Self> {
        // Set base path via environment variable
        std::env::set_var("GEODB_BASE_PATH", path);

        let store = build_store()?;
        Ok(Self {
            store: Arc::new(store),
        })
    }

    /// Insert a new node with 3D coordinates.
    ///
    /// # Arguments
    /// * `x` - X coordinate in meters
    /// * `y` - Y coordinate in meters
    /// * `z` - Z coordinate in meters
    /// * `properties` - Optional key-value properties
    ///
    /// # Returns
    /// The unique node ID assigned to this node.
    pub fn insert_node(
        &mut self,
        x: f32,
        y: f32,
        z: f32,
        _properties: HashMap<String, String>,
    ) -> Result<u64> {
        use crate::storage::data_structures::{NodeRec, VERSION_COMMITTED};

        // Create node record with simple sequential ID
        let store_mut = Arc::get_mut(&mut self.store)
            .ok_or_else(|| anyhow::anyhow!("Cannot get mutable store"))?;

        // Use a simple counter (in real implementation, would query storage)
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let node_id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::SeqCst);

        let node = NodeRec {
            id: node_id,
            x,
            y,
            z,
            morton_code: 0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: VERSION_COMMITTED,
            _padding: [0; 7],
        };

        Arc::get_mut(&mut self.store)
            .ok_or_else(|| anyhow::anyhow!("Cannot get mutable store"))?
            .add_test_node(node)?;

        Ok(node_id)
    }

    /// Insert a directed edge between two nodes.
    ///
    /// # Arguments
    /// * `src` - Source node ID
    /// * `dst` - Destination node ID
    /// * `weight` - Semantic edge weight
    pub fn insert_edge(&mut self, src: u64, dst: u64, weight: f32) -> Result<()> {
        Arc::get_mut(&mut self.store)
            .ok_or_else(|| anyhow::anyhow!("Cannot get mutable store"))?
            .add_edge(src, dst, weight)?;
        Ok(())
    }

    /// Start building a spatiotemporal query.
    ///
    /// # Example
    /// ```no_run
    /// # use geographdb_prototype::GeoGraph;
    /// # let db = GeoGraph::open("./data/test")?;
    /// let results = db.query()
    ///     .temporal_range(0, 1000)
    ///     .spatial_radius([0.0, 0.0, 0.0], 100.0)
    ///     .execute()?;
    /// # Ok::<(), anyhow::Error>(())
    /// ```
    pub fn query(&self) -> QueryBuilder {
        QueryBuilder::new(self.store.clone())
    }

    /// Fetch all nodes active within the temporal window [start_epoch, end_epoch).
    pub fn temporal_window(&self, start_epoch: u64, end_epoch: u64) -> Result<QueryResults> {
        let versions = self.store.query_window((start_epoch, end_epoch))?;
        let mut results = QueryResults::new();
        for version in versions {
            results.nodes.push(Node {
                id: version.id,
                x: version.position.x,
                y: version.position.y,
                z: version.position.z,
                properties: Default::default(),
            });
        }
        Ok(results)
    }

    /// Rebuild the octree from LSTS-backed temporal slices, keeping spatial indexes in sync.
    pub fn rebuild_octree_from_lsts(&mut self) -> Result<()> {
        Arc::get_mut(&mut self.store)
            .ok_or_else(|| anyhow::anyhow!("Cannot get mutable store"))?
            .rebuild_octree_from_lsts()
    }

    #[cfg(test)]
    pub(crate) fn reset_octree_for_test(&mut self, bounds: BoundingBox) {
        if let Some(store) = Arc::get_mut(&mut self.store) {
            store.reset_octree_for_test(bounds);
        }
    }

    /// Get total number of nodes in the database.
    pub fn node_count(&self) -> usize {
        // Use the storage manager's count
        self.store.storage_manager.node_count() as usize
    }

    /// Get total number of edges in the database.
    pub fn edge_count(&self) -> usize {
        // Use the storage manager's count
        self.store.storage_manager.edge_count() as usize
    }

    #[cfg(test)]
    pub(crate) fn store_mut(&mut self) -> &mut Store {
        Arc::get_mut(&mut self.store).expect("GeoGraph store must be uniquely owned in tests")
    }
}

/// Rebuild the octree for a database located at `path` using LSTS slices.
pub fn rebuild_octree_from_path(path: &str) -> Result<()> {
    let mut graph = GeoGraph::open(path)?;
    graph.rebuild_octree_from_lsts()
}
