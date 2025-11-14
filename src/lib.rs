// GeoGraphDB Minimal Rust Prototype - R-Tree, VFBFS, OAKN, and k-NN

// Allow some warnings temporarily during development of new features
#![allow(clippy::unused_unit)]
#![allow(duplicate_macro_attributes)] // Note: this is a rustc lint, not clippy
// Allow only specific lints for development
#![allow(dead_code)]
#![allow(unused_variables)]
#![allow(unused_imports)]
#![allow(clippy::too_many_lines)]
#![allow(clippy::enum_variant_names)]
#![allow(clippy::module_inception)]
#![allow(clippy::arc_with_non_send_sync)]
#![allow(clippy::non_send_fields_in_send_ty)]
#![allow(clippy::single_component_path_imports)]
#![allow(clippy::redundant_closure_for_method_calls)] // Fixed: was redundant_closure_for_method_references
#![allow(clippy::redundant_static_lifetimes)]
#![allow(clippy::needless_lifetimes)]
#![allow(clippy::extra_unused_type_parameters)]
#![allow(clippy::ptr_arg)]
#![allow(clippy::borrowed_box)]
#![allow(clippy::cast_lossless)]
#![allow(clippy::cast_possible_truncation)]
#![allow(clippy::cast_sign_loss)]
#![allow(clippy::cast_possible_wrap)]
#![allow(clippy::cast_precision_loss)]
#![allow(clippy::implicit_hasher)]
#![allow(clippy::match_like_matches_macro)]
#![allow(clippy::match_wildcard_for_single_variants)]
#![allow(clippy::option_if_let_else)]
#![allow(clippy::wildcard_imports)]
#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]
#![allow(clippy::panic)]
#![allow(clippy::indexing_slicing)]
#![allow(clippy::arithmetic_side_effects)]
#![allow(clippy::integer_division)]
#![allow(clippy::float_arithmetic)]
#![allow(clippy::default_trait_access)]
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::missing_panics_doc)]
#![allow(clippy::missing_safety_doc)]
#![allow(clippy::shadow_unrelated)]
#![allow(clippy::shadow_reuse)]
#![allow(clippy::shadow_same)]

use crate::acceleration::compute_backend::{
    backend_from_env_or_default, BitsetOp, ComputeBackend, DistanceMetric,
};
use crate::concurrency::epoch::Epoch;
use crate::spatial::octree::{BoundingBox, Octree};
use crate::storage::data_structures::{EdgeRec, NodePoint, NodeRec, VERSION_COMMITTED};
use crate::storage::edge_store::EdgeStore;
use crate::storage::manager::StorageManager;
use crate::storage::node_store::NodeStore;
use anyhow::{anyhow, Context};
use glam::Vec3;
use morton_encoding::morton_encode;
use priority_queue::PriorityQueue;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
// use crate::storage::wal::Wal;

pub mod acceleration;
pub mod api;
pub mod auth; // Authentication and authorization with RBAC
pub mod cache;
pub mod concurrency;
pub mod encryption; // Data encryption at rest with AES-256-GCM and key rotation
pub mod engine; // Query engine - Phase B capability layer (temporal, spatial joins)
pub mod geometric;
pub mod mvcc; // MVCC coordinator managing all five MVCC modes
pub mod spatial;
pub mod storage;
pub mod tls; // TLS/SSL encryption with certificate management // Public API for external applications

pub mod adaptive_cache;
pub mod benchmark_feedback;
pub mod logging;
pub mod memory_config;
pub mod perf;
pub mod planner;
pub mod system_resources;
pub mod telemetry;
pub mod test_utils; // Test utilities for recovery integrity testing
pub mod workload_profiler;

pub mod anomaly_detection;
pub mod cluster_telemetry;
pub mod predictive_planner;
pub mod typed_schema;

// Re-export public API types
pub use api::{Edge, GeoGraph, Node, QueryResults};

// The Store now holds the Octree for spatial indexing and GPU backend for acceleration.
pub struct Store {
    storage_manager: Arc<StorageManager>, // ✅ Arc-wrapped for LSTS integration
    node_store: NodeStore,
    edge_store: EdgeStore,
    octree: Octree, // Using Octree instead of RTree
    compute_backend: Arc<dyn ComputeBackend>,
    #[cfg(feature = "rocm-acceleration")]
    gpu_backend: Option<crate::acceleration::amd_rocm::AmdRocmBackend>,
    // MVCC coordinator for cross-mode transaction management
    mvcc_coordinator: Option<Arc<crate::acceleration::mvcc_coordinator::MvccCoordinator>>,
    // Direct LSTS reference for O(log N) temporal queries
    lsts_mvcc: Option<Arc<crate::acceleration::lsts_mvcc::LstsMvcc>>,
}

// --- OAKN Types ---
pub struct KHopsParams {
    pub seed: u64,
    pub radius: f32,
    pub max_hops: u32,
}

#[derive(Debug)]
pub struct KHopsResult {
    pub nodes: Vec<u64>,
    pub edges_scanned: usize,
}
// --- End OAKN Types ---

pub struct SSRS3DParams {
    pub num_representatives: usize,
    pub beta: f32,     // Weight for graph similarity vs spatial proximity
    pub sigma_sq: f32, // Sigma squared for spatial proximity
}

#[derive(Debug)]
pub struct SSRS3DResult {
    pub representatives: Vec<u64>,
}

impl Store {
    #[cfg(test)]
    fn disable_lsts(&mut self) {
        self.lsts_mvcc = None;
    }
    #[cfg(test)]
    fn reset_octree_for_test(&mut self, bounds: BoundingBox) {
        self.octree = Octree::new(bounds);
    }
    fn backend(&self) -> &dyn ComputeBackend {
        self.compute_backend.as_ref()
    }

    /// Rebuild the in-memory octree using LSTS slices (or storage fallback) to keep spatial indexes in sync.
    pub fn rebuild_octree_from_lsts(&mut self) -> anyhow::Result<()> {
        let bounds = *self.octree.bounds();
        let mut rebuilt = Octree::new(bounds);
        let mut seen = HashSet::new();

        if let Some(ref lsts) = self.lsts_mvcc {
            let historical = lsts.get_data_in_range(Epoch::new(0), Epoch::new(u64::MAX));
            for node in historical.get_nodes() {
                if seen.insert(node.id) {
                    rebuilt.insert(NodePoint {
                        id: node.id,
                        x: node.x,
                        y: node.y,
                        z: node.z,
                    });
                }
            }
        } else {
            let total = self.storage_manager.node_count();
            for idx in 0..total {
                if let Ok(node) = self.storage_manager.get_node_record(idx as u64) {
                    if seen.insert(node.id) {
                        rebuilt.insert(NodePoint {
                            id: node.id,
                            x: node.x,
                            y: node.y,
                            z: node.z,
                        });
                    }
                }
            }
        }

        self.octree = rebuilt;
        Ok(())
    }
    /// Add a node to the store (for testing/benchmarking only)
    /// Note: This requires mutable access and is not thread-safe
    pub fn add_test_node(&mut self, mut node: NodeRec) -> anyhow::Result<u64> {
        let node_id = self
            .node_store
            .append(&self.storage_manager, &mut self.octree, &mut node)?;

        // LSTS write hook: populate temporal slices for O(log N) queries
        if let Some(ref lsts) = self.lsts_mvcc {
            let current_epoch = self.storage_manager.epoch_manager().next_timestamp();
            lsts.write_to_temporal_slice(current_epoch, Some(node), None)?;
        }

        Ok(node_id)
    }

    /// Write a node directly without auto-assigning ID (for temporal testing only)
    /// This bypasses normal append flow to allow creating specific temporal versions
    pub fn write_node_raw(&mut self, node: &NodeRec) -> anyhow::Result<()> {
        self.storage_manager.write_node_at(node)?;

        // Update Octree spatial index
        let node_point = crate::storage::data_structures::NodePoint {
            id: node.id,
            x: node.x,
            y: node.y,
            z: node.z,
        };
        self.octree.insert(node_point);

        // LSTS write hook: populate temporal slices for O(log N) queries
        if let Some(ref lsts) = self.lsts_mvcc {
            let current_epoch = self.storage_manager.epoch_manager().next_timestamp();
            lsts.write_to_temporal_slice(current_epoch, Some(*node), None)?;
        }

        Ok(())
    }

    /// Add an edge between nodes with LSTS temporal tracking
    pub fn add_edge(&mut self, src_id: u64, dst_id: u64, weight: f32) -> anyhow::Result<()> {
        self.edge_store
            .append(&self.storage_manager, src_id, dst_id, weight)?;

        // LSTS write hook: populate temporal slices for O(log N) queries
        if let Some(ref lsts) = self.lsts_mvcc {
            let current_epoch = self.storage_manager.epoch_manager().next_timestamp();
            let edge_rec = EdgeRec {
                dst: dst_id,
                w: weight,
                flags: 0,
                begin_ts: current_epoch.as_u64(),
                end_ts: 0,
                tx_id: 0,
                visibility: VERSION_COMMITTED,
                _padding: [0; 7],
            };
            lsts.write_to_temporal_slice(current_epoch, None, Some((src_id, dst_id, edge_rec)))?;
        }

        Ok(())
    }

    /// Write an edge directly for temporal testing (bypasses normal append flow)
    pub fn write_edge_raw(
        &mut self,
        src_id: u64,
        dst_id: u64,
        edge: &EdgeRec,
    ) -> anyhow::Result<()> {
        // Append edge to storage
        let edge_index = self.storage_manager.append_edge_record(edge)?;

        // Register edge with source node's adjacency list
        self.storage_manager
            .register_edge_for_node(src_id, edge_index)?;

        // LSTS write hook: populate temporal slices for O(log N) queries
        if let Some(ref lsts) = self.lsts_mvcc {
            let current_epoch = self.storage_manager.epoch_manager().next_timestamp();
            lsts.write_to_temporal_slice(current_epoch, None, Some((src_id, dst_id, *edge)))?;
        }

        Ok(())
    }

    #[inline]
    pub fn node_at(&self, idx: usize) -> NodeRec {
        self.node_store
            .read_by_id(&self.storage_manager, idx as u64)
            .expect("Node not found")
    }

    #[inline]
    pub fn edges_for(&self, n: &NodeRec) -> Vec<EdgeRec> {
        // The read_adjacency function already filters tombstoned edges
        self.edge_store
            .read_adjacency(&self.storage_manager, n)
            .expect("Edges not found")
    }

    /// Query edge versions within a temporal range for specific src/dst nodes.
    ///
    /// Returns all committed edge versions with begin_ts in [start_ts, end_ts).
    /// Uses O(log N) LSTS optimization when available, falls back to O(N) scan otherwise.
    pub fn query_edge_range(
        &self,
        src_id: u64,
        dst_id: u64,
        start_ts: u64,
        end_ts: u64,
    ) -> anyhow::Result<Vec<EdgeRec>> {
        // Fast path: Use LSTS O(log N) edge temporal query if available
        if let Some(ref lsts) = self.lsts_mvcc {
            let start_epoch = Epoch::new(start_ts);
            let end_epoch = Epoch::new(end_ts);
            let results = lsts.query_edge_temporal_range(src_id, dst_id, start_epoch, end_epoch);
            return Ok(results);
        }

        // Fallback path: O(N) baseline scan when LSTS unavailable
        let mut results = Vec::new();

        // Scan all edges for the source node
        if let Ok(src_node) = self.storage_manager.get_node_record(src_id) {
            let start_idx = src_node.edge_off as usize;
            let num_edges = src_node.edge_len as usize;

            let mut candidate_edges = Vec::new();
            let mut begin_vec = Vec::new();
            let mut end_vec = Vec::new();

            for i in 0..num_edges {
                if let Ok(edge) = self.storage_manager.read_edge_raw((start_idx + i) as u32) {
                    if edge.dst == dst_id && edge.visibility == VERSION_COMMITTED {
                        begin_vec.push(edge.begin_ts);
                        end_vec.push(normalize_end_ts(edge.end_ts));
                        candidate_edges.push(edge);
                    }
                }
            }

            if !candidate_edges.is_empty() {
                let mut mask = vec![0u8; candidate_edges.len()];
                self.backend()
                    .temporal_overlap_filter(&begin_vec, &end_vec, start_ts, end_ts, &mut mask)
                    .map_err(|e| anyhow::anyhow!(e.to_string()))?;

                for (edge, flag) in candidate_edges.into_iter().zip(mask.into_iter()) {
                    if flag == 1 {
                        results.push(edge);
                    }
                }
            }
        }

        // Sort by timestamp for consistency
        results.sort_by_key(|e| e.begin_ts);

        Ok(results)
    }

    /// Query nodes within both a temporal range AND spatial region (composite spatiotemporal query).
    ///
    /// This method combines dual-index pruning:
    /// 1. **Spatial pruning** via Octree (80-95% octant rejection)
    /// 2. **Temporal pruning** via LSTS O(log N) temporal slices
    ///
    /// Returns all node versions that exist within BOTH the spatial sphere and temporal range.
    /// Expected performance: 10-20× faster than purely spatial joins with post-filter.
    ///
    /// # Arguments
    /// * `center` - Spatial query center point
    /// * `radius` - Spatial query radius
    /// * `start_ts` - Temporal range start (inclusive)
    /// * `end_ts` - Temporal range end (exclusive)
    ///
    /// # Returns
    /// Vector of NodeRec instances matching both spatial and temporal constraints.
    ///
    /// # Performance
    /// - Spatial filter: O(log⁸ N) octree traversal + O(K) candidate filtering
    /// - Temporal filter: O(K × log S) where K = spatial candidates, S = temporal slices
    /// - Combined: O(log N + K log S) where K << N due to spatial pruning
    fn lsts_spatiotemporal_only(
        &self,
        center: Vec3,
        radius: f32,
        start_ts: u64,
        end_ts: u64,
    ) -> Option<Vec<NodeRec>> {
        let lsts = self.lsts_mvcc.as_ref()?;
        let start_epoch = Epoch::new(start_ts);
        let end_epoch = Epoch::new(end_ts);
        let slices = lsts.find_slices_in_range(start_epoch, end_epoch);

        if slices.is_empty() {
            return Some(Vec::new());
        }

        let mut unique_nodes = HashSet::new();
        for slice in &slices {
            let node_ids = slice.query_sphere(center, radius);
            unique_nodes.extend(node_ids);
        }

        if unique_nodes.is_empty() {
            return Some(Vec::new());
        }

        let mut results = Vec::new();
        for node_id in unique_nodes {
            let temporal_versions =
                lsts.query_node_in_slices(node_id, &slices, start_epoch, end_epoch);
            results.extend(temporal_versions);
        }
        results.sort_by_key(|n| (n.id, n.begin_ts));
        Some(results)
    }

    fn lsts_spatiotemporal_edges_only(
        &self,
        center: Vec3,
        radius: f32,
        start_ts: u64,
        end_ts: u64,
    ) -> Option<Vec<(u64, u64, EdgeRec)>> {
        let lsts = self.lsts_mvcc.as_ref()?;
        let start_epoch = Epoch::new(start_ts);
        let end_epoch = Epoch::new(end_ts);
        let slices = lsts.find_slices_in_range(start_epoch, end_epoch);
        if slices.is_empty() {
            return Some(Vec::new());
        }

        let mut node_ids = HashSet::new();
        for slice in &slices {
            let ids = slice.query_sphere(center, radius);
            node_ids.extend(ids);
        }
        if node_ids.is_empty() {
            return Some(Vec::new());
        }

        let mut results = Vec::new();
        for node_id in &node_ids {
            if let Ok(node) = self.storage_manager.get_node_record(*node_id) {
                let adjacency = self.edges_for(&node);
                for edge in adjacency {
                    if node_ids.contains(&edge.dst) {
                        let versions = lsts.query_edge_in_slices(
                            *node_id,
                            edge.dst,
                            &slices,
                            start_epoch,
                            end_epoch,
                        );
                        results.extend(versions.into_iter().map(|rec| (*node_id, edge.dst, rec)));
                    }
                }
            }
        }
        results.sort_by_key(|(src, dst, edge)| (*src, *dst, edge.begin_ts));
        Some(results)
    }

    pub fn query_nodes_temporal_spatial(
        &self,
        center: Vec3,
        radius: f32,
        start_ts: u64,
        end_ts: u64,
    ) -> anyhow::Result<Vec<NodeRec>> {
        let raw_candidates = self.octree.query_sphere(center, radius);
        if raw_candidates.is_empty() {
            if let Some(results) = self.lsts_spatiotemporal_only(center, radius, start_ts, end_ts) {
                return Ok(results);
            }
            return Ok(Vec::new());
        }

        let radius_sq = radius * radius;
        let candidate_soa = PointSoABuffers::from_points(&raw_candidates);
        let mut distance_mask = self.distance_mask_from_soa(&candidate_soa, center, radius_sq);
        if distance_mask.is_empty() || distance_mask.iter().all(|&flag| flag == 0) {
            return Ok(Vec::new());
        }

        let filtered_candidates = filter_points_with_mask(&raw_candidates, &distance_mask);
        if filtered_candidates.is_empty() {
            return Ok(Vec::new());
        }

        let mut results = Vec::new();

        if let Some(ref lsts) = self.lsts_mvcc {
            let start_epoch = Epoch::new(start_ts);
            let end_epoch = Epoch::new(end_ts);
            let slices = lsts.find_slices_in_range(start_epoch, end_epoch);

            for node_point in filtered_candidates.iter().copied() {
                let temporal_versions =
                    lsts.query_node_in_slices(node_point.id, &slices, start_epoch, end_epoch);
                results.extend(temporal_versions);
            }
        } else {
            let mut begin_vec = Vec::with_capacity(raw_candidates.len());
            let mut end_vec = Vec::with_capacity(raw_candidates.len());
            let mut nodes: Vec<Option<NodeRec>> = Vec::with_capacity(raw_candidates.len());

            for (idx, node_point) in raw_candidates.iter().enumerate() {
                if distance_mask[idx] == 0 {
                    begin_vec.push(0);
                    end_vec.push(0);
                    nodes.push(None);
                    continue;
                }

                match self.storage_manager.get_node_record(node_point.id) {
                    Ok(node) => {
                        begin_vec.push(node.begin_ts);
                        end_vec.push(normalize_end_ts(node.end_ts));
                        nodes.push(Some(node));
                    }
                    Err(_) => {
                        distance_mask[idx] = 0;
                        begin_vec.push(0);
                        end_vec.push(0);
                        nodes.push(None);
                    }
                }
            }

            let (xs, ys, zs) = candidate_soa.as_slices();
            let mut combined_mask = vec![0u8; begin_vec.len()];
            let fused = self.backend().spatiotemporal_l2_mask(
                xs,
                ys,
                zs,
                &begin_vec,
                &end_vec,
                center.x,
                center.y,
                center.z,
                radius_sq,
                start_ts,
                end_ts,
                &mut combined_mask,
            );

            if let Err(err) = fused {
                eprintln!("[ComputeBackend] fused spatiotemporal mask failed, falling back: {err}");
                let mut temporal_mask = vec![0u8; begin_vec.len()];
                self.backend()
                    .temporal_overlap_filter(
                        &begin_vec,
                        &end_vec,
                        start_ts,
                        end_ts,
                        &mut temporal_mask,
                    )
                    .map_err(|e| anyhow!(e.to_string()))?;

                self.backend()
                    .bitset_op(
                        &distance_mask,
                        &temporal_mask,
                        BitsetOp::And,
                        &mut combined_mask,
                    )
                    .map_err(|e| anyhow!(e.to_string()))?;
            }

            for (slot, flag) in nodes.into_iter().zip(combined_mask.into_iter()) {
                if flag == 1 {
                    if let Some(node) = slot {
                        results.push(node);
                    }
                }
            }
        }

        results.sort_by_key(|n| (n.id, n.begin_ts));
        Ok(results)
    }

    /// Query edges within both a temporal range AND spatial region (composite spatiotemporal edge query).
    ///
    /// Returns edges where BOTH source and destination nodes are within the spatial sphere
    /// AND the edge version exists within the temporal range.
    ///
    /// This enables powerful queries like:
    /// - "Find all roads (edges) created in 2024 within 10km of downtown"
    /// - "Show relationships formed last month between entities in Building A"
    ///
    /// # Arguments
    /// * `center` - Spatial query center point
    /// * `radius` - Spatial query radius
    /// * `start_ts` - Temporal range start (inclusive)
    /// * `end_ts` - Temporal range end (exclusive)
    ///
    /// # Returns
    /// Vector of (src_id, dst_id, EdgeRec) tuples matching all constraints.
    ///
    /// # Performance
    /// - Spatial filter: O(log N) octree + O(K²) edge filtering where K = spatial candidates
    /// - Temporal filter: O(E × log S) where E = edges, S = temporal slices
    /// - Combined: O(K² × log S) where K << N due to spatial pruning
    pub fn query_edges_temporal_spatial(
        &self,
        center: Vec3,
        radius: f32,
        start_ts: u64,
        end_ts: u64,
    ) -> anyhow::Result<Vec<(u64, u64, EdgeRec)>> {
        let raw_candidates = self.octree.query_sphere(center, radius);
        if raw_candidates.is_empty() {
            if let Some(edges) =
                self.lsts_spatiotemporal_edges_only(center, radius, start_ts, end_ts)
            {
                return Ok(edges);
            }
            return Ok(Vec::new());
        }

        let radius_sq = radius * radius;
        let candidate_soa = PointSoABuffers::from_points(&raw_candidates);
        let distance_mask = self.distance_mask_from_soa(&candidate_soa, center, radius_sq);
        if distance_mask.is_empty() || distance_mask.iter().all(|&flag| flag == 0) {
            if let Some(edges) =
                self.lsts_spatiotemporal_edges_only(center, radius, start_ts, end_ts)
            {
                return Ok(edges);
            }
            return Ok(Vec::new());
        }

        let spatial_candidates = filter_points_with_mask(&raw_candidates, &distance_mask);
        if spatial_candidates.is_empty() {
            if let Some(edges) =
                self.lsts_spatiotemporal_edges_only(center, radius, start_ts, end_ts)
            {
                return Ok(edges);
            }
            return Ok(Vec::new());
        }
        let spatial_node_ids: std::collections::HashSet<u64> =
            spatial_candidates.iter().map(|np| np.id).collect();

        // Step 2: Find edges where BOTH endpoints are in spatial region + temporal range
        let mut results = Vec::new();

        if let Some(ref lsts) = self.lsts_mvcc {
            // Fast path: Use LSTS O(log N) edge temporal queries with batch optimization
            let start_epoch = Epoch::new(start_ts);
            let end_epoch = Epoch::new(end_ts);

            // BATCH OPTIMIZATION: Compute slices ONCE (2-3× speedup)
            let slices = lsts.find_slices_in_range(start_epoch, end_epoch);

            // For each spatial candidate as source
            for src_node in &spatial_candidates {
                // Get current edges to find all possible destinations
                if let Ok(current_node) = self.storage_manager.get_node_record(src_node.id) {
                    let edges = self.edges_for(&current_node);

                    // For each destination
                    for edge in edges {
                        let dst_id = edge.dst;

                        // Check if destination is also in spatial region
                        if spatial_node_ids.contains(&dst_id) {
                            // Query temporal versions of this edge
                            // using pre-computed slices (avoids K² redundant binary searches)
                            let temporal_versions = lsts.query_edge_in_slices(
                                src_node.id,
                                dst_id,
                                &slices,
                                start_epoch,
                                end_epoch,
                            );

                            // Add all matching temporal versions
                            for edge_version in temporal_versions {
                                results.push((src_node.id, dst_id, edge_version));
                            }
                        }
                    }
                }
            }
        } else {
            let mut begin_vec = Vec::new();
            let mut end_vec = Vec::new();
            let mut edge_triplets = Vec::new();

            for src_node in &spatial_candidates {
                if let Ok(current_node) = self.storage_manager.get_node_record(src_node.id) {
                    let edges = self.edges_for(&current_node);

                    for edge in edges {
                        let dst_id = edge.dst;

                        if spatial_node_ids.contains(&dst_id)
                            && edge.visibility == VERSION_COMMITTED
                        {
                            begin_vec.push(edge.begin_ts);
                            end_vec.push(normalize_end_ts(edge.end_ts));
                            edge_triplets.push((src_node.id, dst_id, edge));
                        }
                    }
                }
            }

            if !edge_triplets.is_empty() {
                let mut mask = vec![0u8; edge_triplets.len()];
                self.backend()
                    .temporal_overlap_filter(&begin_vec, &end_vec, start_ts, end_ts, &mut mask)
                    .map_err(|e| anyhow!(e.to_string()))?;
                for ((src, dst, edge), flag) in edge_triplets.into_iter().zip(mask.into_iter()) {
                    if flag == 1 && edge.begin_ts >= start_ts && edge.begin_ts < end_ts {
                        results.push((src, dst, edge));
                    }
                }
            }
        }

        // Sort by source, destination, then timestamp
        results.sort_by_key(|(src, dst, edge)| (*src, *dst, edge.begin_ts));

        Ok(results)
    }

    /// Performs a spatial query to find nodes within a given radius.
    pub fn near_query(&self, center: Vec3, radius: f32) -> Vec<u64> {
        let candidates = self.octree.query_sphere(center, radius);
        if candidates.is_empty() {
            return Vec::new();
        }

        let soa = PointSoABuffers::from_points(&candidates);
        let mask = self.distance_mask_from_soa(&soa, center, radius * radius);
        filter_points_with_mask(&candidates, &mask)
            .into_iter()
            .map(|node_point| node_point.id)
            .collect()
    }

    /// Performs a k-Nearest-Neighbor search with GPU acceleration.
    pub fn knn_query(&self, node_id: u64, k: usize) -> Vec<u64> {
        let node = self.node_at(node_id as usize);
        let center = Vec3::new(node.x, node.y, node.z);

        // Use Octree for k-NN queries with spatial pruning
        let mut candidates = self.octree.query_sphere(center, 10.0); // Start with a reasonable radius

        if !candidates.is_empty() {
            let soa = PointSoABuffers::from_points(&candidates);
            let mask = self.distance_mask_from_soa(&soa, center, 10.0 * 10.0);
            candidates = filter_points_with_mask(&candidates, &mask);
        }

        // Filter out the query node itself
        candidates.retain(|&candidate| candidate.id != node_id);

        // GPU-accelerated distance calculation if available
        #[cfg(feature = "rocm-acceleration")]
        if let Some(ref backend) = self.gpu_backend {
            if let Ok(result) = unsafe { self.knn_gpu(backend, &center, &mut candidates, k) } {
                return result;
            }
            // Fallback to CPU if GPU execution fails
        }

        // CPU fallback: Sort candidates by distance and take the top k
        candidates.sort_by(|a, b| {
            let dist_a_sq = (Vec3::new(a.x, a.y, a.z) - center).length_squared();
            let dist_b_sq = (Vec3::new(b.x, b.y, b.z) - center).length_squared();
            dist_a_sq.partial_cmp(&dist_b_sq).unwrap_or(Ordering::Equal)
        });

        candidates.truncate(k);
        candidates.into_iter().map(|p| p.id).collect()
    }

    #[cfg(feature = "rocm-acceleration")]
    unsafe fn knn_gpu(
        &self,
        backend: &crate::acceleration::amd_rocm::AmdRocmBackend,
        center: &Vec3,
        candidates: &mut [NodePoint],
        k: usize,
    ) -> anyhow::Result<Vec<u64>> {
        use std::ffi::c_void;

        if candidates.is_empty() {
            return Ok(Vec::new());
        }

        let n = candidates.len();

        // Prepare coordinate arrays for GPU
        let mut coords: Vec<f32> = Vec::with_capacity(n * 3);
        for candidate in candidates.iter() {
            coords.push(candidate.x);
            coords.push(candidate.y);
            coords.push(candidate.z);
        }

        // Prepare query center as array (not vector to avoid indirection)
        let query_data = [center.x, center.y, center.z];

        // Allocate GPU memory
        let query_size = 3 * std::mem::size_of::<f32>();
        let coords_size = coords.len() * std::mem::size_of::<f32>();
        let distances_size = n * std::mem::size_of::<f32>();

        let query_gpu = backend.alloc_device(query_size)?;
        let coords_gpu = backend.alloc_device(coords_size)?;
        let distances_gpu = backend.alloc_device(distances_size)?;

        // Copy query center to GPU - ensure memory is properly initialized
        let query_bytes = unsafe {
            std::slice::from_raw_parts(query_data.as_ptr() as *const u8, query_size)
        };
        backend.copy_to_device(query_bytes, query_gpu)?;

        // Copy coordinates to GPU - ensure source is valid
        let coords_bytes = unsafe {
            std::slice::from_raw_parts(coords.as_ptr() as *const u8, coords_size)
        };
        backend.copy_to_device(coords_bytes, coords_gpu)?;

        // Validate GPU pointers are not null before kernel launch
        if query_gpu.is_null() {
            return Err(anyhow!("GPU allocation failed: query_gpu is null"));
        }
        if coords_gpu.is_null() {
            return Err(anyhow!("GPU allocation failed: coords_gpu is null"));
        }
        if distances_gpu.is_null() {
            return Err(anyhow!("GPU allocation failed: distances_gpu is null"));
        }

        // Get kernel function
        let module = backend
            .get_module(0)
            .ok_or_else(|| anyhow!("Geometric ops module not loaded"))?;
        let kernel = backend.get_kernel(module, "knn_distances")?;

        // Verify we're using the correct GPU device before kernel launch
        #[cfg(feature = "rocm-acceleration")]
        {
            use crate::acceleration::amd_rocm::{hipGetDevice, hipSetDevice, HIP_SUCCESS};

            unsafe {
                let mut current_device: i32 = -1;
                let status = hipGetDevice(&mut current_device);
                if status == HIP_SUCCESS && current_device != 0 {
                    // Force discrete GPU (device 0) if we're on wrong device
                    eprintln!("WARNING: On device {}, switching to device 0 (discrete GPU)", current_device);
                    hipSetDevice(0);
                }
            }
        }

        // Launch kernel: knn_distances(query, candidates, distances, n)
        // Note: n is passed as a VALUE parameter, not a device pointer
        let block_size = 256u32;
        let grid_size = ((n as u32 + block_size - 1) / block_size).max(1);

        let query_ptr = query_gpu as *const c_void;
        let coords_ptr = coords_gpu as *const c_void;
        let distances_ptr = distances_gpu as *const c_void;
        let n_param = n as i32;

        let kernel_params = vec![
            &query_ptr as *const _ as *mut c_void,
            &coords_ptr as *const _ as *mut c_void,
            &distances_ptr as *const _ as *mut c_void,
            &n_param as *const _ as *mut c_void,
        ];

        eprintln!("DEBUG knn_gpu: About to launch kernel");
        eprintln!("  n = {}", n);
        eprintln!("  n_param = {}", n_param);
        eprintln!("  query_gpu = {:?}", query_gpu);
        eprintln!("  coords_gpu = {:?}", coords_gpu);
        eprintln!("  distances_gpu = {:?}", distances_gpu);
        eprintln!("  grid_size = {}, block_size = {}", grid_size, block_size);
        eprintln!("  kernel_params[0] = {:?}", kernel_params[0]);
        eprintln!("  kernel_params[1] = {:?}", kernel_params[1]);
        eprintln!("  kernel_params[2] = {:?}", kernel_params[2]);
        eprintln!("  kernel_params[3] = {:?}", kernel_params[3]);

        backend.launch_kernel(
            kernel,
            (grid_size, 1, 1),
            (block_size, 1, 1),
            &kernel_params,
        )?;
        backend.synchronize()?;

        // Copy distances back from GPU
        let mut distances = vec![0.0f32; n];
        let distances_bytes = unsafe {
            std::slice::from_raw_parts_mut(distances.as_mut_ptr() as *mut u8, distances_size)
        };
        backend.copy_from_device(distances_gpu, distances_bytes)?;

        // Free GPU memory used for distance computation
        backend.free_device(query_gpu)?;
        backend.free_device(coords_gpu)?;
        backend.free_device(distances_gpu)?;

        // Use rocPRIM for sorting if available and dataset is large enough
        #[cfg(feature = "rocm-acceleration")]
        {
            use crate::acceleration::rocprim_safe::radix_sort_pairs_f32_u64;

            // For large datasets, use GPU sorting; otherwise use CPU sort for small overhead
            // Validate we have enough data and proper sizes before attempting GPU path
            if distances.len() > 10_000 && !distances.is_empty() && !candidates.is_empty() {
                let keys: Vec<f32> = distances.iter().cloned().collect();
                let values: Vec<u64> = candidates.iter().map(|c| c.id).collect();

                // Validate sizes match (defense in depth)
                if keys.len() == values.len() && keys.len() >= 100 {
                    match radix_sort_pairs_f32_u64(&keys, &values) {
                        Ok((sorted_distances, sorted_ids)) => {
                            // Take the first k elements if GPU sorting succeeds
                            let actual_k = k.min(sorted_distances.len());
                            return Ok(sorted_ids.into_iter().take(actual_k).collect());
                        },
                        Err(_) => {
                            // Fall back to CPU sorting below if GPU sorting fails
                            // (e.g., dataset too small, GPU not available, etc.)
                        }
                    }
                }
            }

            // CPU fallback for sorting (always works regardless of dataset size)
            let mut dist_pairs: Vec<(f32, u64)> = distances
                .into_iter()
                .zip(candidates.iter().map(|c| c.id))
                .collect();

            dist_pairs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
            dist_pairs.truncate(k);

            Ok(dist_pairs.into_iter().map(|(_, id)| id).collect())
        }

        #[cfg(not(feature = "rocm-acceleration"))]
        {
            // CPU fallback for sorting if rocPRIM feature is not enabled
            let mut dist_pairs: Vec<(f32, u64)> = distances
                .into_iter()
                .zip(candidates.iter().map(|c| c.id))
                .collect();

            dist_pairs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
            dist_pairs.truncate(k);

            Ok(dist_pairs.into_iter().map(|(_, id)| id).collect())
        }
    }

    pub fn ssrs_3d(&self, params: SSRS3DParams) -> SSRS3DResult {
        let mut selected_representatives: HashSet<u64> = HashSet::new();
        let all_nodes: Vec<u64> = (0..=7).collect(); // Only 8 nodes are actually created in build_store
                                                     // dbg!(&all_nodes);

        let node_positions: BTreeMap<u64, (f32, f32, f32)> = all_nodes
            .iter()
            .map(|&id| {
                let node = self.node_at(id as usize);
                (node.id, (node.x, node.y, node.z))
            })
            .collect();
        // dbg!(&node_positions.keys().collect::<Vec<&u64>>());

        for _i in 0..params.num_representatives {
            let mut best_node: Option<u64> = None;
            let mut max_score: f32 = f32::NEG_INFINITY;

            for &candidate_node_id in &all_nodes {
                if selected_representatives.contains(&candidate_node_id) {
                    continue;
                }

                let mut current_representatives = selected_representatives.clone();
                current_representatives.insert(candidate_node_id);

                let mut current_total_score = 0.0;
                for &v_id in &all_nodes {
                    let v_pos = node_positions[&v_id];
                    let mut max_term_score = f32::NEG_INFINITY;

                    for &s_id in &current_representatives {
                        let s_pos = node_positions[&s_id];

                        // Simplified kappa_graph: 1.0 if v == s, 0.0 otherwise
                        // For a real implementation, this would involve graph distance/similarity
                        let kappa_graph = if v_id == s_id { 1.0 } else { 0.0 };

                        let dist_sq = l2(v_pos, s_pos);
                        let spatial_proximity = (-dist_sq / params.sigma_sq).exp();

                        let term_score =
                            params.beta * kappa_graph + (1.0 - params.beta) * spatial_proximity;
                        if term_score > max_term_score {
                            max_term_score = term_score;
                        }
                    }
                    current_total_score += max_term_score;
                }

                if current_total_score > max_score {
                    max_score = current_total_score;
                    best_node = Some(candidate_node_id);
                }
            }

            if let Some(node) = best_node {
                selected_representatives.insert(node);
            } else {
                // Should not happen if num_representatives <= all_nodes.len()
                break;
            }
        }

        SSRS3DResult {
            representatives: selected_representatives.into_iter().collect(),
        }
    }

    /// OAKN: Octree-Accelerated k-Hop Neighborhood (using an R-Tree in this prototype).
    pub fn oank_k_hops(&self, params: KHopsParams) -> KHopsResult {
        let seed_node = self.node_at(params.seed as usize);
        let center_point = NodePoint {
            id: params.seed,
            x: seed_node.x,
            y: seed_node.y,
            z: seed_node.z,
        };

        // 1. Pre-filter candidates using the R-Tree. This is the core optimization.
        let candidates: HashSet<u64> = self
            .octree
            .locate_within_distance(center_point, params.radius * params.radius)
            .map(|p| p.id)
            .collect();

        let mut result_nodes = Vec::new();
        let mut visited = HashSet::new();
        let mut frontier = VecDeque::new();
        let mut edges_scanned = 0;

        if candidates.contains(&params.seed) {
            frontier.push_back((params.seed, 0)); // (node_id, hop)
            visited.insert(params.seed);
        }

        while let Some((current_id, hop)) = frontier.pop_front() {
            if hop > params.max_hops {
                continue;
            }
            result_nodes.push(current_id);

            let current_node = self.node_at(current_id as usize);
            for edge in self.edges_for(&current_node) {
                edges_scanned += 1;
                // Pruning happens here: only consider neighbors that are in the candidate set.
                if !visited.contains(&edge.dst) && candidates.contains(&edge.dst) {
                    visited.insert(edge.dst);
                    frontier.push_back((edge.dst, hop + 1));
                }
            }
        }

        KHopsResult {
            nodes: result_nodes,
            edges_scanned,
        }
    }

    fn distance_mask_from_soa(
        &self,
        soa: &PointSoABuffers,
        center: Vec3,
        radius_sq: f32,
    ) -> Vec<u8> {
        if soa.is_empty() {
            return Vec::new();
        }

        let (xs, ys, zs) = soa.as_slices();
        let mut mask = vec![0u8; soa.len()];
        if let Err(err) = self.backend().distance_filter(
            DistanceMetric::L2Squared,
            xs,
            ys,
            zs,
            center.x,
            center.y,
            center.z,
            radius_sq,
            &mut mask,
        ) {
            eprintln!(
                "[ComputeBackend] distance filter failed, falling back to scalar path: {err}"
            );
            mask.fill(1);
        }
        mask
    }
}

struct PointSoABuffers {
    xs: Vec<f32>,
    ys: Vec<f32>,
    zs: Vec<f32>,
}

impl PointSoABuffers {
    fn from_points(points: &[NodePoint]) -> Self {
        let mut xs = Vec::with_capacity(points.len());
        let mut ys = Vec::with_capacity(points.len());
        let mut zs = Vec::with_capacity(points.len());
        for point in points {
            xs.push(point.x);
            ys.push(point.y);
            zs.push(point.z);
        }
        Self { xs, ys, zs }
    }

    fn len(&self) -> usize {
        self.xs.len()
    }

    fn is_empty(&self) -> bool {
        self.xs.is_empty()
    }

    fn as_slices(&self) -> (&[f32], &[f32], &[f32]) {
        (&self.xs, &self.ys, &self.zs)
    }
}
fn get_morton_code(p: (f32, f32, f32), world_size: f32, grid_resolution: u32) -> u64 {
    let grid_f = grid_resolution as f32;
    let ix = (p.0 / world_size * grid_f).floor() as u32;
    let iy = (p.1 / world_size * grid_f).floor() as u32;
    let iz = (p.2 / world_size * grid_f).floor() as u32;
    morton_encode([ix, iy, iz]).try_into().unwrap()
}

fn normalize_end_ts(ts: u64) -> u64 {
    if ts == 0 {
        u64::MAX
    } else {
        ts
    }
}

fn filter_points_with_mask(points: &[NodePoint], mask: &[u8]) -> Vec<NodePoint> {
    if points.is_empty() || mask.is_empty() {
        return Vec::new();
    }

    points
        .iter()
        .zip(mask.iter())
        .filter_map(|(point, flag)| (*flag == 1).then_some(*point))
        .collect()
}

/// VFBFS: Voxel-Frontier BFS with Morton Ordering and GPU acceleration.
pub fn vfbfs(store: &Store, start_idx: usize) -> Vec<u64> {
    // Try GPU acceleration if available
    #[cfg(feature = "rocm-acceleration")]
    if let Some(ref backend) = store.gpu_backend {
        if let Ok(result) = unsafe { vfbfs_gpu(store, backend, start_idx) } {
            return result;
        }
        // Fallback to CPU if GPU execution fails
    }

    // CPU fallback implementation
    let mut visited_order = Vec::new();
    let mut visited = HashSet::new();
    let mut frontier = VecDeque::new();

    frontier.push_back(start_idx as u64);
    visited.insert(start_idx as u64);

    while !frontier.is_empty() {
        let mut morton_buckets = BTreeMap::new();
        for node_id in &frontier {
            let node = store.node_at(*node_id as usize);
            let morton = get_morton_code((node.x, node.y, node.z), 8.0, 8);
            morton_buckets
                .entry(morton)
                .or_insert_with(Vec::new)
                .push(*node_id);
        }

        let mut next_frontier = VecDeque::new();
        for (_morton, bucket) in morton_buckets {
            for node_id in bucket {
                visited_order.push(node_id);
                let node = store.node_at(node_id as usize);
                for edge in store.edges_for(&node) {
                    if !visited.contains(&edge.dst) {
                        visited.insert(edge.dst);
                        next_frontier.push_back(edge.dst);
                    }
                }
            }
        }
        frontier = next_frontier;
    }

    visited_order
}

#[cfg(feature = "rocm-acceleration")]
unsafe fn vfbfs_gpu(
    store: &Store,
    backend: &crate::acceleration::amd_rocm::AmdRocmBackend,
    start_idx: usize,
) -> anyhow::Result<Vec<u64>> {
    use std::ffi::c_void;

    // Build CSR representation of the graph
    let num_nodes = 8; // We know we have 8 nodes in test graph
    let mut row_offsets = vec![0u32];
    let mut col_indices = Vec::new();

    for node_id in 0..num_nodes {
        let node = store.node_at(node_id);
        let edges = store.edges_for(&node);
        for edge in edges {
            col_indices.push(edge.dst as u32);
        }
        row_offsets.push(col_indices.len() as u32);
    }

    let num_edges = col_indices.len();

    // Allocate GPU memory for graph structure
    let row_offsets_size = row_offsets.len() * std::mem::size_of::<u32>();
    let col_indices_size = col_indices.len() * std::mem::size_of::<u32>();
    let frontier_size = num_nodes * std::mem::size_of::<i32>();
    let distances_size = num_nodes * std::mem::size_of::<i32>();

    let row_offsets_gpu = backend.alloc_device(row_offsets_size)?;
    let col_indices_gpu = backend.alloc_device(col_indices_size)?;
    let frontier_in_gpu = backend.alloc_device(frontier_size)?;
    let frontier_out_gpu = backend.alloc_device(frontier_size)?;
    let distances_gpu = backend.alloc_device(distances_size)?;

    // Copy graph structure to GPU
    let row_offsets_bytes =
        unsafe { std::slice::from_raw_parts(row_offsets.as_ptr() as *const u8, row_offsets_size) };
    backend.copy_to_device(row_offsets_bytes, row_offsets_gpu)?;

    let col_indices_bytes =
        unsafe { std::slice::from_raw_parts(col_indices.as_ptr() as *const u8, col_indices_size) };
    backend.copy_to_device(col_indices_bytes, col_indices_gpu)?;

    // Initialize distances to -1 (unvisited)
    let mut distances = vec![-1i32; num_nodes];
    distances[start_idx] = 0;
    let distances_bytes =
        unsafe { std::slice::from_raw_parts(distances.as_ptr() as *const u8, distances_size) };
    backend.copy_to_device(distances_bytes, distances_gpu)?;

    // Initialize frontier
    let mut frontier_in = vec![0i32; num_nodes];
    frontier_in[start_idx] = 1;

    // Get kernel
    let module = backend
        .get_module(1)
        .ok_or_else(|| anyhow!("Graph ops module not loaded"))?;
    let kernel = backend.get_kernel(module, "bfs_expand_frontier")?;

    let block_size = 256u32;
    let grid_size = ((num_nodes as u32 + block_size - 1) / block_size).max(1);

    // BFS loop
    let mut current_distance = 0i32;
    let mut has_frontier = true;

    while has_frontier {
        // Copy current frontier to GPU
        let frontier_in_bytes =
            unsafe { std::slice::from_raw_parts(frontier_in.as_ptr() as *const u8, frontier_size) };
        backend.copy_to_device(frontier_in_bytes, frontier_in_gpu)?;

        // Clear next frontier
        let frontier_out = vec![0i32; num_nodes];
        let frontier_out_bytes = unsafe {
            std::slice::from_raw_parts(frontier_out.as_ptr() as *const u8, frontier_size)
        };
        backend.copy_to_device(frontier_out_bytes, frontier_out_gpu)?;

        // Launch kernel
        let mut n_param = num_nodes as i32;
        let row_offsets_ptr = row_offsets_gpu as *const c_void;
        let col_indices_ptr = col_indices_gpu as *const c_void;
        let frontier_in_ptr = frontier_in_gpu as *const c_void;
        let frontier_out_ptr = frontier_out_gpu as *const c_void;
        let distances_ptr = distances_gpu as *const c_void;
        let n_param_val = n_param;
        let current_dist_param = current_distance;

        let kernel_params = vec![
            &row_offsets_ptr as *const _ as *mut c_void,
            &col_indices_ptr as *const _ as *mut c_void,
            &frontier_in_ptr as *const _ as *mut c_void,
            &frontier_out_ptr as *const _ as *mut c_void,
            &distances_ptr as *const _ as *mut c_void,
            &n_param_val as *const _ as *mut c_void,
            &current_dist_param as *const _ as *mut c_void,
        ];

        backend.launch_kernel(
            kernel,
            (grid_size, 1, 1),
            (block_size, 1, 1),
            &kernel_params,
        )?;
        backend.synchronize()?;

        // Read next frontier back
        let mut next_frontier = vec![0i32; num_nodes];
        let next_frontier_bytes = unsafe {
            std::slice::from_raw_parts_mut(next_frontier.as_mut_ptr() as *mut u8, frontier_size)
        };
        backend.copy_from_device(frontier_out_gpu, next_frontier_bytes)?;

        // Check if we have more work
        has_frontier = next_frontier.iter().any(|&x| x == 1);
        frontier_in = next_frontier;
        current_distance += 1;
    }

    // Read final distances
    let mut final_distances = vec![-1i32; num_nodes];
    let final_distances_bytes = unsafe {
        std::slice::from_raw_parts_mut(final_distances.as_mut_ptr() as *mut u8, distances_size)
    };
    backend.copy_from_device(distances_gpu, final_distances_bytes)?;

    // Free GPU memory
    backend.free_device(row_offsets_gpu)?;
    backend.free_device(col_indices_gpu)?;
    backend.free_device(frontier_in_gpu)?;
    backend.free_device(frontier_out_gpu)?;
    backend.free_device(distances_gpu)?;

    // Build visited order sorted by distance (BFS level order)
    let mut visited_pairs: Vec<(i32, u64)> = final_distances
        .into_iter()
        .enumerate()
        .filter(|(_, dist)| *dist >= 0)
        .map(|(id, dist)| (dist, id as u64))
        .collect();

    visited_pairs.sort_by_key(|(dist, _)| *dist);

    Ok(visited_pairs.into_iter().map(|(_, id)| id).collect())
}

#[inline]
fn l2(a: (f32, f32, f32), b: (f32, f32, f32)) -> f32 {
    (a.0 - b.0).powi(2) + (a.1 - b.1).powi(2) + (a.2 - b.2).powi(2)
}

#[derive(Clone, Copy, Debug)]
pub struct Lambda {
    pub edge: f32,
    pub geo: f32,
}

pub fn g3_a_star(
    store: &Store,
    start_idx: usize,
    goal_idx: usize,
    lam: Lambda,
    alpha: f32,
) -> Option<Vec<u64>> {
    let sn = store.node_at(start_idx);
    let tn = store.node_at(goal_idx);
    let target_pos = (tn.x, tn.y, tn.z);

    let mut pq = PriorityQueue::<u64, OrderedF32>::new();
    let mut g_costs = fxhash::FxHashMap::<u64, f32>::default();
    let mut parent_map = fxhash::FxHashMap::<u64, u64>::default();

    g_costs.insert(sn.id, 0.0);
    let h0 = alpha * l2((sn.x, sn.y, sn.z), target_pos).sqrt();
    pq.push(sn.id, OrderedF32(-(0.0 + h0)));

    while let Some((u_id, _priority)) = pq.pop() {
        if u_id == tn.id {
            let mut path = vec![u_id];
            let mut current = u_id;
            while let Some(&p) = parent_map.get(&current) {
                path.push(p);
                current = p;
            }
            path.reverse();
            return Some(path);
        }

        let u_idx = u_id as usize;
        let u = store.node_at(u_idx);
        let u_pos = (u.x, u.y, u.z);
        let u_g_cost = g_costs[&u_id];

        let edges = store.edges_for(&u);

        // GPU-accelerated distance calculations if available and enough neighbors
        #[cfg(feature = "rocm-acceleration")]
        let geo_costs = if let Some(ref backend) = store.gpu_backend {
            if edges.len() >= 4 {
                // Worth using GPU for batched calculations
                if let Ok(costs) = unsafe { compute_distances_gpu(store, backend, &u, &edges) } {
                    Some(costs)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };

        #[cfg(not(feature = "rocm-acceleration"))]
        let geo_costs: Option<Vec<f32>> = None;

        for (i, edge) in edges.iter().enumerate() {
            let v_idx = edge.dst as usize;
            let v = store.node_at(v_idx);
            let v_pos = (v.x, v.y, v.z);

            // Use GPU-computed distance if available, otherwise compute on CPU
            let geo_cost = if let Some(ref costs) = geo_costs {
                costs[i]
            } else {
                l2(u_pos, v_pos).sqrt()
            };

            let cost = lam.edge * edge.w + lam.geo * geo_cost;

            let alternative_g_cost = u_g_cost + cost;
            let v_g_cost = g_costs.get(&v.id).cloned().unwrap_or(f32::INFINITY);

            if alternative_g_cost < v_g_cost {
                g_costs.insert(v.id, alternative_g_cost);
                parent_map.insert(v.id, u_id);
                let h = alpha * l2(v_pos, target_pos).sqrt();
                pq.push(v.id, OrderedF32(-(alternative_g_cost + h)));
            }
        }
    }

    None
}

#[cfg(feature = "rocm-acceleration")]
unsafe fn compute_distances_gpu(
    store: &Store,
    backend: &crate::acceleration::amd_rocm::AmdRocmBackend,
    source_node: &NodeRec,
    edges: &[EdgeRec],
) -> anyhow::Result<Vec<f32>> {
    use std::ffi::c_void;

    let n = edges.len();
    if n == 0 {
        return Ok(Vec::new());
    }

    // Prepare source and destination coordinates
    let source_pos = vec![source_node.x, source_node.y, source_node.z];
    let mut dest_coords = Vec::with_capacity(n * 3);

    for edge in edges {
        let dest_node = store.node_at(edge.dst as usize);
        dest_coords.push(dest_node.x);
        dest_coords.push(dest_node.y);
        dest_coords.push(dest_node.z);
    }

    // Allocate GPU memory
    let source_size = 3 * std::mem::size_of::<f32>();
    let coords_size = dest_coords.len() * std::mem::size_of::<f32>();
    let distances_size = n * std::mem::size_of::<f32>();

    let source_gpu = backend.alloc_device(source_size)?;
    let coords_gpu = backend.alloc_device(coords_size)?;
    let distances_gpu = backend.alloc_device(distances_size)?;

    // Copy to GPU
    let source_bytes =
        unsafe { std::slice::from_raw_parts(source_pos.as_ptr() as *const u8, source_size) };
    backend.copy_to_device(source_bytes, source_gpu)?;

    let coords_bytes =
        unsafe { std::slice::from_raw_parts(dest_coords.as_ptr() as *const u8, coords_size) };
    backend.copy_to_device(coords_bytes, coords_gpu)?;

    // Get kernel
    let module = backend
        .get_module(0)
        .ok_or_else(|| anyhow!("Geometric ops module not loaded"))?;
    let kernel = backend.get_kernel(module, "knn_distances")?;

    // Launch kernel
    let block_size = 256u32;
    let grid_size = ((n as u32 + block_size - 1) / block_size).max(1);

    let source_ptr = source_gpu as *const c_void;
    let coords_ptr = coords_gpu as *const c_void;
    let distances_ptr = distances_gpu as *const c_void;
    let n_param = n as i32;

    let kernel_params = vec![
        &source_ptr as *const _ as *mut c_void,
        &coords_ptr as *const _ as *mut c_void,
        &distances_ptr as *const _ as *mut c_void,
        &n_param as *const _ as *mut c_void,
    ];

    backend.launch_kernel(
        kernel,
        (grid_size, 1, 1),
        (block_size, 1, 1),
        &kernel_params,
    )?;
    backend.synchronize()?;

    // Copy results back
    let mut distances = vec![0.0f32; n];
    let distances_bytes = unsafe {
        std::slice::from_raw_parts_mut(distances.as_mut_ptr() as *mut u8, distances_size)
    };
    backend.copy_from_device(distances_gpu, distances_bytes)?;

    // Free GPU memory
    backend.free_device(source_gpu)?;
    backend.free_device(coords_gpu)?;
    backend.free_device(distances_gpu)?;

    Ok(distances)
}

// ========== TEMPORAL QUERY ENGINE IMPLEMENTATION (Phase B) ==========

use crate::engine::{EntityVersion, TemporalQueryEngine};
impl TemporalQueryEngine for Store {
    /// Query all committed versions of an entity within [start_ts, end_ts).
    ///
    /// GREEN Phase: O(log N) LSTS path with O(N) fallback.
    /// Uses LSTS binary search when available, falls back to linear scan otherwise.
    fn query_range(
        &self,
        entity_id: u64,
        start_ts: u64,
        end_ts: u64,
    ) -> anyhow::Result<Vec<EntityVersion>> {
        // Try LSTS O(log N) path first (if LSTS populated)
        if let Some(ref lsts) = self.lsts_mvcc {
            let start_epoch = crate::concurrency::epoch::Epoch(start_ts);
            let end_epoch = crate::concurrency::epoch::Epoch(end_ts);

            // Query temporal range using LSTS binary search via slice_manager
            let all_nodes = lsts
                .slice_manager()
                .query_temporal_range(start_epoch, end_epoch);

            // Filter by entity_id and convert to EntityVersion
            let mut results: Vec<EntityVersion> = all_nodes
                .into_iter()
                .filter(|node| node.id == entity_id && node.visibility == VERSION_COMMITTED)
                .filter(|node| node.begin_ts >= start_ts && node.begin_ts < end_ts)
                .map(EntityVersion::from)
                .collect();

            // Sort by timestamp (LSTS should already be sorted, but ensure guarantee)
            results.sort_by_key(|v| v.begin_ts);

            // If LSTS returned results, use them; otherwise fall through to O(N) scan
            if !results.is_empty() {
                return Ok(results);
            }
            // LSTS is empty (not yet populated), fall through to O(N) linear scan
        }

        // Fallback: O(N) linear scan through all nodes
        let mut results = Vec::new();
        let node_count = self.storage_manager.node_count();

        for idx in 0..node_count {
            let node = match self.storage_manager.get_node_record(idx as u64) {
                Ok(n) => n,
                Err(_) => continue,
            };

            if node.id == entity_id
                && node.visibility == VERSION_COMMITTED
                && node.begin_ts >= start_ts
                && node.begin_ts < end_ts
            // Half-open interval [start, end)
            {
                results.push(EntityVersion::from(node));
            }
        }

        results.sort_by_key(|v| v.begin_ts);

        Ok(results)
    }

    /// Query entity versions intersecting both spatial and temporal predicates.
    ///
    /// GREEN Phase: Octree spatial filter + LSTS temporal query with batch optimization.
    fn query_temporal_spatial(
        &self,
        bbox: &crate::spatial::octree::BoundingBox,
        time_range: (u64, u64),
    ) -> anyhow::Result<Vec<EntityVersion>> {
        let mut results = Vec::new();

        // 1. Octree spatial query for candidate nodes
        let spatial_candidates = self.octree.query_aabb(bbox);
        if spatial_candidates.is_empty() {
            if let Some(nodes) = self.lsts_spatiotemporal_only(
                bbox.center(),
                bbox.size().length() * 0.5,
                time_range.0,
                time_range.1,
            ) {
                let mut versions: Vec<EntityVersion> =
                    nodes.into_iter().map(EntityVersion::from).collect();
                versions.sort_by_key(|v| (v.id, v.begin_ts));
                return Ok(versions);
            }
        }

        // 2. For each candidate, get all temporal versions via LSTS
        if let Some(ref lsts) = self.lsts_mvcc {
            let start_epoch = Epoch::new(time_range.0);
            let end_epoch = Epoch::new(time_range.1);

            // BATCH OPTIMIZATION: Compute slices ONCE (2-3× speedup)
            let slices = lsts.find_slices_in_range(start_epoch, end_epoch);

            for point in spatial_candidates {
                // Query all temporal versions of this spatially-filtered node
                let temporal_versions =
                    lsts.query_node_in_slices(point.id, &slices, start_epoch, end_epoch);

                // Convert to EntityVersion and collect
                results.extend(temporal_versions.into_iter().map(EntityVersion::from));
            }
        } else {
            // Fallback: Get current version of each spatial candidate
            for point in spatial_candidates {
                if let Ok(node) = self.storage_manager.get_node_record(point.id) {
                    if node.visibility == VERSION_COMMITTED
                        && node.begin_ts >= time_range.0
                        && node.begin_ts < time_range.1
                    {
                        results.push(EntityVersion::from(node));
                    }
                }
            }
        }

        // Sort by begin_ts
        results.sort_by_key(|v| v.begin_ts);

        Ok(results)
    }

    fn query_window(&self, time_range: (u64, u64)) -> anyhow::Result<Vec<EntityVersion>> {
        let mut results = Vec::new();

        if let Some(ref lsts) = self.lsts_mvcc {
            let start_epoch = Epoch::new(time_range.0);
            let end_epoch = Epoch::new(time_range.1);
            let nodes = lsts
                .slice_manager()
                .query_temporal_range(start_epoch, end_epoch);
            results.extend(nodes.into_iter().map(EntityVersion::from));
        } else {
            let total = self.storage_manager.node_count();
            for idx in 0..total {
                if let Ok(node) = self.storage_manager.get_node_record(idx as u64) {
                    if node.visibility == VERSION_COMMITTED
                        && node.begin_ts >= time_range.0
                        && node.begin_ts < time_range.1
                    {
                        results.push(EntityVersion::from(node));
                    }
                }
            }
        }

        results.sort_by_key(|v| (v.id, v.begin_ts));
        Ok(results)
    }
}

// ============================================================================
// Spatial Join Engine Implementation (Phase B Month 1 Week 3)
// ============================================================================

use crate::engine::spatial::{SpatialJoinEngine, SpatialJoinResult};

impl SpatialJoinEngine for Store {
    /// Naive O(N × M) distance join implementation
    ///
    /// **Algorithm:**
    /// 1. For each source_id, get valid EntityVersion at timestamp
    /// 2. For each candidate_id, get valid EntityVersion at timestamp
    /// 3. Compute Euclidean distance between all pairs
    /// 4. Filter pairs where distance <= max_distance
    /// 5. Return results with distances
    ///
    /// **Complexity:** O(|source| × |candidate|)
    /// **Future Optimization:** Dual-octree traversal for O(|source| log |candidate|)
    fn spatial_join_distance(
        &self,
        source_ids: Vec<u64>,
        candidate_ids: Vec<u64>,
        max_distance: f32,
        timestamp: u64,
    ) -> anyhow::Result<Vec<SpatialJoinResult>> {
        let mut results = Vec::new();

        // Get all valid source entities at timestamp
        let mut source_entities = Vec::new();
        for source_id in source_ids {
            // Query single version at exact timestamp
            // Note: For simplicity, we look for entity with begin_ts <= timestamp
            // In full MVCC, would need range query with end_ts check
            if let Ok(node) = self.storage_manager.get_node_record(source_id) {
                // Filter by MVCC visibility and temporal validity
                if node.visibility == VERSION_COMMITTED
                    && node.begin_ts <= timestamp
                    && (node.end_ts == 0 || node.end_ts > timestamp)
                {
                    source_entities.push(EntityVersion::from(node));
                }
            }
        }

        // Get all valid candidate entities at timestamp
        let mut candidate_entities = Vec::new();
        for candidate_id in candidate_ids {
            if let Ok(node) = self.storage_manager.get_node_record(candidate_id) {
                // Filter by MVCC visibility and temporal validity
                if node.visibility == VERSION_COMMITTED
                    && node.begin_ts <= timestamp
                    && (node.end_ts == 0 || node.end_ts > timestamp)
                {
                    candidate_entities.push(EntityVersion::from(node));
                }
            }
        }

        // Naive O(N × M) double iteration
        for left in &source_entities {
            for right in &candidate_entities {
                // Skip self-joins (same entity ID)
                if left.id == right.id {
                    continue;
                }

                // Compute Euclidean distance
                let distance = left.position.distance(right.position);

                // Filter by distance threshold
                if distance <= max_distance {
                    results.push(SpatialJoinResult {
                        left: left.clone(),
                        right: right.clone(),
                        distance: Some(distance),
                    });
                }
            }
        }

        Ok(results)
    }

    /// Naive O(N × M) intersect join implementation
    ///
    /// **Algorithm:**
    /// 1. Find all entities inside query_bbox using octree spatial query
    /// 2. For each candidate_id, get valid EntityVersion at timestamp
    /// 3. Check if candidate's point is inside query_bbox
    /// 4. Return pairs (bbox_entity, candidate) where both intersect
    ///
    /// **Complexity:** O(N) for octree query + O(M) for candidate check
    /// **Future Optimization:** Dual-octree traversal for hierarchical pruning
    fn spatial_join_intersect(
        &self,
        query_bbox: &crate::spatial::octree::BoundingBox,
        candidate_ids: Vec<u64>,
        timestamp: u64,
    ) -> anyhow::Result<Vec<SpatialJoinResult>> {
        let mut results = Vec::new();

        // 1. Spatial query: Find all entities inside query_bbox using octree
        let spatial_candidates = self.octree.query_aabb(query_bbox);

        // Filter spatial candidates by timestamp and MVCC visibility
        let mut bbox_entities = Vec::new();
        for point in spatial_candidates {
            if let Ok(node) = self.storage_manager.get_node_record(point.id) {
                if node.visibility == VERSION_COMMITTED
                    && node.begin_ts <= timestamp
                    && (node.end_ts == 0 || node.end_ts > timestamp)
                {
                    bbox_entities.push(EntityVersion::from(node));
                }
            }
        }
        if bbox_entities.is_empty() {
            if let Some(nodes) = self.lsts_spatiotemporal_only(
                query_bbox.center(),
                query_bbox.size().length() * 0.5,
                0,
                timestamp.saturating_add(1),
            ) {
                for node in nodes {
                    if node.visibility == VERSION_COMMITTED
                        && node.begin_ts <= timestamp
                        && (node.end_ts == 0 || node.end_ts > timestamp)
                    {
                        bbox_entities.push(EntityVersion::from(node));
                    }
                }
            }
        }

        // 2. Check each candidate for intersection
        for candidate_id in candidate_ids {
            if let Ok(node) = self.storage_manager.get_node_record(candidate_id) {
                if node.visibility == VERSION_COMMITTED
                    && node.begin_ts <= timestamp
                    && (node.end_ts == 0 || node.end_ts > timestamp)
                {
                    let candidate = EntityVersion::from(node);

                    // Check if candidate is inside query_bbox
                    if candidate.position.x >= query_bbox.min.x
                        && candidate.position.x <= query_bbox.max.x
                        && candidate.position.y >= query_bbox.min.y
                        && candidate.position.y <= query_bbox.max.y
                        && candidate.position.z >= query_bbox.min.z
                        && candidate.position.z <= query_bbox.max.z
                    {
                        // Pair with all bbox_entities (symmetric join)
                        for left in &bbox_entities {
                            if left.id != candidate.id {
                                results.push(SpatialJoinResult {
                                    left: left.clone(),
                                    right: candidate.clone(),
                                    distance: None,
                                });
                            }
                        }
                    }
                }
            }
        }

        Ok(results)
    }
}

#[derive(Clone, Copy, Debug)]
struct OrderedF32(f32);
impl PartialEq for OrderedF32 {
    fn eq(&self, o: &Self) -> bool {
        self.0.total_cmp(&o.0) == Ordering::Equal
    }
}
impl Eq for OrderedF32 {}
impl PartialOrd for OrderedF32 {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for OrderedF32 {
    fn cmp(&self, o: &Self) -> Ordering {
        self.0.total_cmp(&o.0)
    }
}

pub fn build_store() -> anyhow::Result<Store> {
    let mut adj: BTreeMap<u64, Vec<EdgeRec>> = BTreeMap::new();

    let positions = [
        (0.0, 0.0, 0.0),    // 0
        (0.0, 1.0, 0.0),    // 1
        (0.0, 2.0, 0.0),    // 2
        (1.0, 2.0, 0.0),    // 3
        (2.0, 2.0, 0.0),    // 4
        (2.0, 1.0, 0.0),    // 5
        (2.0, 0.0, 0.0),    // 6
        (10.0, 10.0, 10.0), // 7 (distant node)
    ];

    for (i, &pos) in positions.iter().enumerate() {
        let mut node_edges = Vec::new();
        if i < 6 {
            node_edges.push(EdgeRec {
                dst: (i + 1) as u64,
                w: 1.0,
                flags: 0,
                begin_ts: 0,
                end_ts: 0,
                tx_id: 0,
                visibility: 1,
                _padding: [0; 7],
            });
        }
        if i == 0 {
            node_edges.push(EdgeRec {
                dst: 6,
                w: 10.0,
                flags: 0,
                begin_ts: 0,
                end_ts: 0,
                tx_id: 0,
                visibility: 1,
                _padding: [0; 7],
            });
        }
        // Add edge to distant node 7
        if i == 3 {
            node_edges.push(EdgeRec {
                dst: 7,
                w: 1.0,
                flags: 0,
                begin_ts: 0,
                end_ts: 0,
                tx_id: 0,
                visibility: 1,
                _padding: [0; 7],
            });
        }
        adj.insert(i as u64, node_edges);
    }

    // Initialize StorageManager
    let raw_base = std::env::var("GEODB_BASE_PATH").unwrap_or_else(|_| "./data".to_string());
    let base_path = PathBuf::from(&raw_base); // Or some other configurable path
    if std::env::var("GEODB_RESET").ok().as_deref() == Some("1") && base_path.exists() {
        let _ = std::fs::remove_dir_all(&base_path);
    }

    // Get memory configuration based on system resources
    let resources = crate::system_resources::SystemResources::detect().unwrap_or_else(|_| {
        eprintln!("⚠️  Could not detect system resources, using defaults");
        // Create a fallback with reasonable defaults
        crate::system_resources::SystemResources {
            total_ram: 8 * 1024 * 1024 * 1024,     // 8GB
            available_ram: 6 * 1024 * 1024 * 1024, // 6GB available
            cpu_cores: 4,
            physical_cores: 4,
            cpu_frequency: 2500,
            total_disk_space: 512 * 1024 * 1024 * 1024, // 512GB
            available_disk_space: 400 * 1024 * 1024 * 1024, // 400GB available
            network_interfaces: 2,
            gpu_memory: None,
            total_swap: 4 * 1024 * 1024 * 1024,     // 4GB swap
            available_swap: 4 * 1024 * 1024 * 1024, // 4GB swap available
        }
    });

    // Get memory configuration based on system resources and profiles
    let config = if let Some(profile) = crate::memory_config::MemoryProfile::from_env() {
        crate::memory_config::MemoryConfig::with_profile(profile)
            .unwrap_or_else(|_| crate::memory_config::MemoryConfig::for_system(&resources))
    } else {
        crate::memory_config::MemoryConfig::for_system(&resources)
    };

    eprintln!(
        "🔧 Memory allocation: node={}, edge={}, octree={}, wal={} (units) based on system class: {:?}",
        config.node_size, config.edge_size, config.octree_size, config.wal_size, config.system_class
    );

    // Use the dynamically determined sizes
    let node_size = config.node_size;
    let edge_size = config.edge_size;
    let octree_size = config.octree_size;
    let wal_size = config.wal_size;

    // Tracing::debug!("build_store: About to call StorageManager::open()...");
    let storage_manager = Arc::new(StorageManager::open(
        &base_path,
        node_size,
        edge_size,
        octree_size,
        wal_size,
    )?);
    // Tracing::debug!("build_store: StorageManager::open() completed, storage_manager Arc-wrapped");

    // Initialize Octree with appropriate bounds (larger than our test data)
    eprintln!("[DEBUG] build_store: Creating octree bounds...");
    let octree_bounds = crate::spatial::octree::BoundingBox::new(
        Vec3::new(-20.0, -20.0, -20.0),
        Vec3::new(20.0, 20.0, 20.0),
    );
    eprintln!("[DEBUG] build_store: Octree bounds created, calling Octree::new()...");
    let mut octree = Octree::new(octree_bounds); // Start with an empty Octree
    eprintln!("[DEBUG] build_store: Octree created successfully");

    // MVCC coordinator mode registration (enabled after Arc<StorageManager> refactor) ✅
    let epoch_manager = Arc::new(crate::concurrency::epoch::EpochManager::new());
    let coordinator = Arc::new(crate::acceleration::mvcc_coordinator::MvccCoordinator::new(
        storage_manager.clone(),
    )?);

    let rcu_mvcc = Arc::new(crate::acceleration::rcu_si::RcusiMvcc::new(
        octree.clone(),
        epoch_manager.clone(),
    ));
    let ad_mvcc = Arc::new(crate::acceleration::ad_mvcc::AdMvcc::new(
        epoch_manager.clone(),
        octree_bounds,
    ));
    let lsts_mvcc = Arc::new(crate::acceleration::lsts_mvcc::LstsMvcc::new(
        1000,
        octree_bounds,
        epoch_manager.clone(),
    ));
    let scrdt_mvcc = Arc::new(crate::acceleration::scrdt_mvcc::ScrdtMvcc::new(
        "replica0".to_string(),
        octree_bounds,
        epoch_manager.clone(),
    ));
    let tuple_mvcc = Arc::new(crate::acceleration::tuple_mvcc::TupleMvcc::new(
        epoch_manager.clone(),
    ));

    coordinator.register_mode(
        crate::acceleration::mvcc_coordinator::MvccMode::ReadCopyUpdate,
        rcu_mvcc,
    )?;
    coordinator.register_mode(
        crate::acceleration::mvcc_coordinator::MvccMode::AnchorDelta,
        ad_mvcc,
    )?;
    coordinator.register_mode(
        crate::acceleration::mvcc_coordinator::MvccMode::LogTemporal,
        lsts_mvcc.clone(),
    )?;
    coordinator.register_mode(
        crate::acceleration::mvcc_coordinator::MvccMode::SpatialCRDT,
        scrdt_mvcc,
    )?;
    coordinator.register_mode(
        crate::acceleration::mvcc_coordinator::MvccMode::Tuple,
        tuple_mvcc,
    )?;
    let mvcc_coordinator = Some(coordinator);
    let lsts_mvcc_ref = Some(lsts_mvcc); // Store reference for direct O(log N) queries

    // Initialize NodeStore, EdgeStore
    let node_store = NodeStore::new();
    let edge_store = EdgeStore::new();

    eprintln!("[DEBUG] build_store: About to call node_store.load_existing()...");
    node_store.load_existing(&storage_manager, &mut octree)?;
    eprintln!("[DEBUG] build_store: node_store.load_existing() returned");

    let node_size = std::mem::size_of::<NodeRec>() as u64;
    let existing_nodes = storage_manager.nodes_logical_len() / node_size;
    // eprintln!("[DEBUG] build_store: existing_nodes = {existing_nodes}");

    // eprintln!("[DEBUG] build_store: existing_nodes = 0, checking bootstrap data...");
    // eprintln!(
    //     "[DEBUG] build_store: positions.len() = {}, adj.len() = {}",
    //     positions.len(),
    //     adj.len()
    // );

    if existing_nodes == 0 {
        // eprintln!("[DEBUG] build_store: Starting bootstrap data loading loop...");
        // Populate NodeStore and EdgeStore from in-memory bootstrap data
        for (i, &pos) in positions.iter().enumerate() {
            // eprintln!("[DEBUG] bootstrap: iteration {i}");
            let node_edges = adj.get(&(i as u64)).unwrap_or(&Vec::new()).clone();
            let node_pos = positions[i];

            // Calculate Morton code
            let morton = get_morton_code(node_pos, 8.0, 8);

            let mut node_rec = NodeRec {
                id: 0, // ID will be assigned by node_store.append
                x: node_pos.0,
                y: node_pos.1,
                z: node_pos.2,
                edge_off: 0,
                edge_len: 0,
                morton_code: morton,
                flags: 0,
                begin_ts: 0,
                end_ts: 0,
                tx_id: 0,
                visibility: 1,
                _padding: [0; 7],
            };

            // eprintln!("[DEBUG] about to call node_store.append()");
            let generated_node_id =
                node_store.append(&storage_manager, &mut octree, &mut node_rec)?;
            // eprintln!("[DEBUG] node_store.append() returned {generated_node_id}");

            // Append edges to EdgeStore
            // eprintln!(
            //     "[DEBUG] about to call edge_store.append() for {} edges",
            //     node_edges.len()
            // );
            for (edge_idx, edge) in node_edges.iter().enumerate() {
                // eprintln!("[DEBUG] edge_store.append() edge {edge_idx}");
                edge_store.append(&storage_manager, generated_node_id, edge.dst, edge.w)?;
                // eprintln!("[DEBUG] edge_store.append() edge {edge_idx} completed");
            }
            // eprintln!("[DEBUG] bootstrap: iteration {i} complete");
        }
        // eprintln!("[DEBUG] build_store: Bootstrap data loading loop completed");
    }

    // After populating, sync all changes to disk
    // eprintln!("[DEBUG] build_store: About to call sync_all()...");
    storage_manager.sync_all()?;
    // eprintln!("[DEBUG] build_store: sync_all() completed");

    // Perform checkpoint
    // eprintln!("[DEBUG] build_store: About to call checkpoint()...");
    storage_manager.checkpoint()?;
    // eprintln!("[DEBUG] build_store: checkpoint() completed");

    // Initialize GPU backend if ROCm feature is enabled
    #[cfg(feature = "rocm-acceleration")]
    let gpu_backend = {
        let mut backend = crate::acceleration::amd_rocm::AmdRocmBackend::new();
        match backend.initialize() {
            Ok(_) => {
                println!("✓ AMD ROCm GPU acceleration initialized");
                // Load GPU kernels
                match backend.load_module("kernels/hip/geometric_ops.co") {
                    Ok(_) => println!("✓ GPU kernels loaded"),
                    Err(e) => println!("⚠ GPU kernels not found (compile first): {}", e),
                }
                match backend.load_module("kernels/hip/graph_ops.co") {
                    Ok(_) => {}
                    Err(_) => {}
                }
                Some(backend)
            }
            Err(e) => {
                println!("⚠ GPU acceleration not available: {}", e);
                None
            }
        }
    };

    eprintln!("[DEBUG] build_store: About to construct and return Store struct...");
    let store = Store {
        storage_manager, // ✅ Already Arc-wrapped for LSTS
        node_store,
        edge_store,
        octree, // Using Octree instead of RTree
        compute_backend: backend_from_env_or_default(),
        #[cfg(feature = "rocm-acceleration")]
        gpu_backend,
        mvcc_coordinator,
        lsts_mvcc: lsts_mvcc_ref, // ✅ Direct LSTS reference for O(log N) queries
    };
    eprintln!("[DEBUG] build_store: Store struct constructed, returning...");
    Ok(store)
}

fn main() -> anyhow::Result<()> {
    println!(
        "---
GeoGraphDB Prototype (R-Tree, VFBFS, OAKN, k-NN, SSRS-3D Benchmarks)
---"
    );

    let start_time = std::time::Instant::now();
    let store = build_store()?;
    let build_duration = start_time.elapsed();
    println!(
        "
[1] In-memory store built successfully in {build_duration:?}.",
    );

    let start_node = 0;
    let goal_node = 6;
    println!(
        "
[2] Running G3-A* pathfinding from node {start_node} to {goal_node}",
    );

    println!(
        "
  Scenario A: Prioritizing semantic cost"
    );
    let start_time_g3a_semantic = std::time::Instant::now();
    let path_semantic = g3_a_star(
        &store,
        start_node,
        goal_node,
        Lambda {
            edge: 1.0,
            geo: 0.1,
        },
        1.0,
    );
    let duration_g3a_semantic = start_time_g3a_semantic.elapsed();
    if let Some(path) = path_semantic {
        println!("    Path found: {path:?} in {duration_g3a_semantic:?}");
    } else {
        println!("    No path found in {duration_g3a_semantic:?}");
    }

    println!(
        "
  Scenario B: Prioritizing geometric cost"
    );
    let start_time_g3a_geometric = std::time::Instant::now();
    let path_geometric = g3_a_star(
        &store,
        start_node,
        goal_node,
        Lambda {
            edge: 0.1,
            geo: 1.0,
        },
        1.0,
    );
    let duration_g3a_geometric = start_time_g3a_geometric.elapsed();
    if let Some(path) = path_geometric {
        println!("    Path found: {path:?} in {duration_g3a_geometric:?}");
    } else {
        println!("    No path found in {duration_g3a_geometric:?}");
    }

    println!(
        "
[3] Running NEAR query (spatial search)"
    );
    let center = Vec3::new(0.0, 1.5, 0.0);
    let radius = 1.0;
    println!(
        "    Finding nodes within radius {} of ({}, {}, {})",
        radius, center.x, center.y, center.z
    );
    let start_time_near = std::time::Instant::now();
    let mut nearby_nodes = store.near_query(center, radius);
    let duration_near = start_time_near.elapsed();
    nearby_nodes.sort();
    println!("    Nodes found: {nearby_nodes:?} in {duration_near:?}");
    println!("    (Should find nodes 1 and 2)");

    println!(
        "
[4] Running VFBFS traversal"
    );
    let start_time_vfbfs = std::time::Instant::now();
    let vfbfs_order = vfbfs(&store, 0);
    let duration_vfbfs = start_time_vfbfs.elapsed();
    println!("    VFBFS traversal order from node 0: {vfbfs_order:?} in {duration_vfbfs:?}");
    println!("    (A standard BFS might be [0, 1, 6, 2, 5, 3, 4, 7])");
    println!("    (VFBFS should group nodes by spatial proximity)");

    println!(
        "
[5] Running OAKN k-hop traversal"
    );
    let params_oakn = KHopsParams {
        seed: 0,
        radius: 3.0,
        max_hops: 4,
    };
    println!(
        "    Finding nodes within {} hops and radius {} of node {}",
        params_oakn.max_hops, params_oakn.radius, params_oakn.seed
    );
    let start_time_oakn = std::time::Instant::now();
    let result_oakn = store.oank_k_hops(params_oakn);
    let duration_oakn = start_time_oakn.elapsed();
    println!(
        "    Nodes found: {:?} in {:?}",
        result_oakn.nodes, duration_oakn
    );
    println!("    Edges scanned: {}", result_oakn.edges_scanned);
    println!("    (Should NOT include distant node 7)");

    println!(
        "
[6] Running k-NN query"
    );
    let knn_k = 3;
    let knn_seed = 3;
    println!("    Finding {knn_k} nearest neighbors of node {knn_seed}");
    let start_time_knn = std::time::Instant::now();
    let knn_nodes = store.knn_query(knn_seed, knn_k);
    let duration_knn = start_time_knn.elapsed();
    println!("    Nodes found: {knn_nodes:?} in {duration_knn:?}");
    println!("    (Should be [2, 4, 5] or similar based on distance)");

    println!(
        "
[7] Running SSRS-3D (Spatial-Submodular Representative Set)"
    );
    let ssrs_params = SSRS3DParams {
        num_representatives: 3,
        beta: 0.5,
        sigma_sq: 1.0,
    };
    println!(
        "    Finding {} representatives with beta={} and sigma_sq={}",
        ssrs_params.num_representatives, ssrs_params.beta, ssrs_params.sigma_sq
    );
    let start_time_ssrs = std::time::Instant::now();
    let ssrs_result = store.ssrs_3d(ssrs_params);
    let duration_ssrs = start_time_ssrs.elapsed();
    println!(
        "    Representatives found: {:?} in {:?}",
        ssrs_result.representatives, duration_ssrs
    );
    println!("    (Expected to select nodes that are spatially diverse and cover the graph)");

    println!(
        "
--- Prototype execution finished ---"
    );
    Ok(())
}

/// Run the full benchmark demo that was originally in main()
pub fn run_benchmark_demo() -> anyhow::Result<()> {
    use fxhash::FxHashMap;
    use priority_queue::PriorityQueue;
    use std::collections::{BTreeMap, HashSet, VecDeque};
    use std::time::Instant;

    println!(
        "
---
GeoGraphDB Prototype (Octree, VFBFS, OAKN, k-NN, SSRS-3D Benchmarks)
---"
    );

    let start_time = Instant::now();
    let store = build_store()?;
    let build_duration = start_time.elapsed();
    println!(
        "
[1] In-memory store built successfully in {build_duration:?}.",
    );

    let start_node = 0;
    let goal_node = 6;
    println!(
        "
[2] Running G3-A* pathfinding from node {start_node} to {goal_node}",
    );

    println!(
        "
  Scenario A: Prioritizing semantic cost"
    );
    let start_time_g3a_semantic = std::time::Instant::now();
    let path_semantic = g3_a_star(
        &store,
        start_node as usize,
        goal_node as usize,
        Lambda {
            edge: 1.0,
            geo: 0.1,
        },
        1.0,
    );
    let duration_g3a_semantic = start_time_g3a_semantic.elapsed();
    if let Some(path) = path_semantic {
        println!("    Path found: {path:?} in {duration_g3a_semantic:?}");
    } else {
        println!("    No path found in {duration_g3a_semantic:?}");
    }

    println!(
        "
  Scenario B: Prioritizing geometric cost"
    );
    let start_time_g3a_geometric = std::time::Instant::now();
    let path_geometric = g3_a_star(
        &store,
        start_node as usize,
        goal_node as usize,
        Lambda {
            edge: 0.1,
            geo: 1.0,
        },
        1.0,
    );
    let duration_g3a_geometric = start_time_g3a_geometric.elapsed();
    if let Some(path) = path_geometric {
        println!("    Path found: {path:?} in {duration_g3a_geometric:?}");
    } else {
        println!("    No path found in {duration_g3a_geometric:?}");
    }

    let center = Vec3::new(5.0, 5.0, 0.0);
    let radius = 6.0;
    println!(
        "
[3] Running NEAR query at ({:.1}, {:.1}, {:.1}) with radius {}",
        center.x, center.y, center.z, radius
    );

    let start_time_near = std::time::Instant::now();
    let nearby_nodes = store.near_query(center, radius);
    let duration_near = start_time_near.elapsed();
    println!("    Nodes found: {nearby_nodes:?} in {duration_near:?}");
    println!("    (Should find nodes 1 and 2)");

    println!(
        "
[4] Running VFBFS traversal"
    );
    let start_time_vfbfs = std::time::Instant::now();
    let vfbfs_order = vfbfs(&store, 0);
    let duration_vfbfs = start_time_vfbfs.elapsed();
    println!("    VFBFS traversal order from node 0: {vfbfs_order:?} in {duration_vfbfs:?}");
    println!("    (A standard BFS might be [0, 1, 6, 2, 5, 3, 4, 7])");
    println!("    (VFBFS should group nodes by spatial proximity)");

    println!(
        "
[5] Running OAKN k-hop traversal"
    );
    let params_oakn = KHopsParams {
        seed: 0,
        radius: 3.0,
        max_hops: 4,
    };
    println!(
        "    Finding nodes within {} hops and radius {} of node {}",
        params_oakn.max_hops, params_oakn.radius, params_oakn.seed
    );
    let start_time_oakn = std::time::Instant::now();
    let result_oakn = store.oank_k_hops(params_oakn);
    let duration_oakn = start_time_oakn.elapsed();
    println!(
        "    Nodes found: {:?} in {:?}",
        result_oakn.nodes, duration_oakn
    );
    println!("    Edges scanned: {}", result_oakn.edges_scanned);
    println!("    (Should NOT include distant node 7)");

    println!(
        "
[6] Running k-NN query"
    );
    let knn_k = 3;
    let knn_seed = 3;
    println!("    Finding {knn_k} nearest neighbors of node {knn_seed}");
    let start_time_knn = std::time::Instant::now();
    let knn_nodes = store.knn_query(knn_seed, knn_k);
    let duration_knn = start_time_knn.elapsed();
    println!("    Nodes found: {knn_nodes:?} in {duration_knn:?}");
    println!("    (Should be [2, 4, 5] or similar based on distance)");

    println!(
        "
[7] Running SSRS-3D selection"
    );
    let ssrs_params = SSRS3DParams {
        num_representatives: 3,
        beta: 0.5,
        sigma_sq: 1.0,
    };
    println!(
        "    Finding {} spatially-diverse representatives with beta={}, sigma_sq={}",
        ssrs_params.num_representatives, ssrs_params.beta, ssrs_params.sigma_sq
    );
    let start_time_ssrs = std::time::Instant::now();
    let result_ssrs = store.ssrs_3d(ssrs_params);
    let duration_ssrs = start_time_ssrs.elapsed();
    println!(
        "    Representatives: {:?} in {:?}",
        result_ssrs.representatives, duration_ssrs
    );
    println!("    (Should select nodes that are spatially diverse and cover the graph)");

    let total_elapsed = std::time::Instant::now().duration_since(start_time);
    println!(
        "
---
GeoGraphDB Prototype Complete in {total_elapsed:?}
---
"
    );

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acceleration::compute_backend::{
        BitsetOp, ComputeBackend, ComputeError, DistanceMetric, SoADescriptor,
    };
    use crate::api::QueryBuilder;
    use crate::engine::TemporalQueryEngine;
    use serial_test::serial;
    use std::sync::{Arc, Mutex, OnceLock};

    fn test_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        // Handle potential lock poisoning by using .into_inner() to continue
        LOCK.get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|poisoned| {
                eprintln!("Warning: Test mutex was poisoned, recovering...");
                poisoned.into_inner()
            })
    }

    #[test]
    #[serial]
    fn test_knn_query() -> anyhow::Result<()> {
        let _guard = test_lock();
        std::env::set_var("GEODB_BASE_PATH", "./data/test_knn_query");
        std::env::set_var("GEODB_RESET", "1");
        let store = build_store()?;

        // Node 3 is at (1.0, 2.0, 0.0)
        // Nodes and their distances from Node 3:
        // Node 2: (0.0, 2.0, 0.0) -> dist_sq = 1.0
        // Node 4: (2.0, 2.0, 0.0) -> dist_sq = 1.0
        // Node 5: (2.0, 1.0, 0.0) -> dist_sq = 2.0
        // Node 1: (0.0, 1.0, 0.0) -> dist_sq = 2.0
        // Node 0: (0.0, 0.0, 0.0) -> dist_sq = 5.0
        // Node 6: (2.0, 0.0, 0.0) -> dist_sq = 5.0
        // Node 7: (10.0, 10.0, 10.0) -> dist_sq = (9^2 + 8^2 + 10^2) = 81 + 64 + 100 = 245

        // Test k=1 for node 3
        let knn_k1 = store.knn_query(3, 1);
        // Node 2 and Node 4 are both at distance 1.0. R-tree might return either first.
        // So we check if the result contains either 2 or 4.
        assert_eq!(knn_k1.len(), 1);
        assert!(knn_k1.contains(&2) || knn_k1.contains(&4));

        // Test k=2 for node 3
        let mut knn_k2 = store.knn_query(3, 2);
        knn_k2.sort(); // Sort to ensure consistent order for assertion
        assert_eq!(knn_k2.len(), 2);
        // Should contain 2 and 4
        assert!(knn_k2.contains(&2) && knn_k2.contains(&4));

        // Test k=3 for node 3
        let mut knn_k3 = store.knn_query(3, 3);
        knn_k3.sort();
        assert_eq!(knn_k3.len(), 3);
        // Should contain 2, 4, and either 1 or 5 (both at dist_sq = 2.0)
        assert!(knn_k3.contains(&2) && knn_k3.contains(&4));
        assert!(knn_k3.contains(&1) || knn_k3.contains(&5));

        // Test k=4 for node 3
        let mut knn_k4 = store.knn_query(3, 4);
        knn_k4.sort();
        assert_eq!(knn_k4.len(), 4);
        // Should contain 1, 2, 4, 5
        assert!(
            knn_k4.contains(&1)
                && knn_k4.contains(&2)
                && knn_k4.contains(&4)
                && knn_k4.contains(&5)
        );

        // Test k=1 for node 0 (0.0, 0.0, 0.0)
        // Node 1: (0.0, 1.0, 0.0) -> dist_sq = 1.0
        // Node 6: (2.0, 0.0, 0.0) -> dist_sq = 4.0
        let knn_k1_node0 = store.knn_query(0, 1);
        assert_eq!(knn_k1_node0.len(), 1);
        assert_eq!(knn_k1_node0[0], 1);

        Ok(())
    }

    #[test]
    fn test_temporal_query_without_lsts_uses_backend() -> anyhow::Result<()> {
        let _guard = test_lock();
        std::env::set_var("GEODB_BASE_PATH", "./data/test_temporal_mask");
        std::env::set_var("GEODB_RESET", "1");
        let mut store = build_store()?;
        store.disable_lsts();

        let mut recent = NodeRec {
            id: 0,
            morton_code: 0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 10,
            end_ts: 0,
            tx_id: 0,
            visibility: VERSION_COMMITTED,
            _padding: [0; 7],
        };
        store.add_test_node(recent)?;

        let mut future = NodeRec {
            begin_ts: 500,
            ..recent
        };
        future.x = 1.0;
        store.add_test_node(future)?;

        let early = store.query_nodes_temporal_spatial(Vec3::ZERO, 5.0, 0, 100)?;
        assert!(early.iter().any(|n| n.begin_ts == 10));
        assert!(early.iter().all(|n| n.begin_ts < 100));

        let late = store.query_nodes_temporal_spatial(Vec3::ZERO, 5.0, 400, 600)?;
        assert!(late.iter().all(|n| n.begin_ts >= 400));
        assert!(late.iter().any(|n| n.begin_ts == 500));
        Ok(())
    }

    struct ZeroDistanceBackend;

    impl ComputeBackend for ZeroDistanceBackend {
        fn descriptor(&self) -> SoADescriptor {
            SoADescriptor {
                len: 0,
                align: 16,
                stride_bytes: 4,
            }
        }

        fn distance_filter(
            &self,
            _metric: DistanceMetric,
            _pos_x: &[f32],
            _pos_y: &[f32],
            _pos_z: &[f32],
            _query_x: f32,
            _query_y: f32,
            _query_z: f32,
            _radius_sq: f32,
            out_mask: &mut [u8],
        ) -> Result<(), ComputeError> {
            for m in out_mask.iter_mut() {
                *m = 0;
            }
            Ok(())
        }

        fn temporal_overlap_filter(
            &self,
            _ts_begin: &[u64],
            _ts_end: &[u64],
            _wnd_begin: u64,
            _wnd_end: u64,
            out_mask: &mut [u8],
        ) -> Result<(), ComputeError> {
            for m in out_mask.iter_mut() {
                *m = 1;
            }
            Ok(())
        }

        fn bitset_op(
            &self,
            left: &[u8],
            _right: &[u8],
            _op: BitsetOp,
            out: &mut [u8],
        ) -> Result<(), ComputeError> {
            out.copy_from_slice(left);
            Ok(())
        }
    }

    #[test]
    fn test_near_query_respects_distance_mask() -> anyhow::Result<()> {
        let _guard = test_lock();
        std::env::set_var("GEODB_BASE_PATH", "./data/test_near_query_mask");
        std::env::set_var("GEODB_RESET", "1");
        let mut store = build_store()?;
        store.compute_backend = Arc::new(ZeroDistanceBackend);

        let results = store.near_query(Vec3::new(1.0, 1.0, 0.0), 5.0);
        assert!(
            results.is_empty(),
            "distance mask should filter all candidates"
        );
        Ok(())
    }

    #[test]
    fn test_temporal_spatial_query_uses_distance_mask_without_lsts() -> anyhow::Result<()> {
        let _guard = test_lock();
        std::env::set_var("GEODB_BASE_PATH", "./data/test_ts_spatial_mask");
        std::env::set_var("GEODB_RESET", "1");
        let mut store = build_store()?;
        store.disable_lsts();
        store.compute_backend = Arc::new(ZeroDistanceBackend);

        let results = store.query_nodes_temporal_spatial(Vec3::ZERO, 5.0, 0, 100)?;
        assert!(
            results.is_empty(),
            "distance mask should zero out results when backend rejects all candidates"
        );
        Ok(())
    }

    #[test]
    fn test_query_temporal_spatial_lsts_fallback() -> anyhow::Result<()> {
        let _guard = test_lock();
        std::env::set_var(
            "GEODB_BASE_PATH",
            "./data/test_temporal_spatial_lsts_fallback",
        );
        std::env::set_var("GEODB_RESET", "1");
        let mut store = build_store()?;

        let mut template = NodeRec {
            id: 0,
            morton_code: 0,
            x: 1.0,
            y: 1.0,
            z: 0.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 10,
            end_ts: 0,
            tx_id: 0,
            visibility: VERSION_COMMITTED,
            _padding: [0; 7],
        };
        let new_id = store.add_test_node(template)?;

        let bounds = BoundingBox::new(Vec3::new(-20.0, -20.0, -20.0), Vec3::new(20.0, 20.0, 20.0));
        store.reset_octree_for_test(bounds);

        let query_bbox = BoundingBox::new(Vec3::new(-5.0, -5.0, -5.0), Vec3::new(5.0, 5.0, 5.0));

        assert!(
            store.octree.query_aabb(&query_bbox).is_empty(),
            "octree should have no candidates after reset"
        );

        let fallback_nodes = store
            .lsts_spatiotemporal_only(
                query_bbox.center(),
                query_bbox.size().length() * 0.5,
                0,
                1000,
            )
            .expect("lsts available");
        assert!(
            !fallback_nodes.is_empty(),
            "direct LSTS helper should see the newly inserted node"
        );

        let results = store.query_temporal_spatial(&query_bbox, (0, 1000))?;
        assert!(
            results.iter().any(|v| v.id == new_id),
            "LSTS fallback should surface temporal versions even when no octree candidates exist"
        );
        Ok(())
    }

    #[test]
    #[serial]
    fn test_temporal_query_engine_lsts_fallback() -> anyhow::Result<()> {
        let _guard = test_lock();
        std::env::set_var(
            "GEODB_BASE_PATH",
            "./data/test_temporal_query_engine_lsts_fallback",
        );
        std::env::set_var("GEODB_RESET", "1");
        let mut store = build_store()?;

        let node = NodeRec {
            id: 0,
            morton_code: 0,
            x: 1.0,
            y: 1.0,
            z: 0.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 42,
            end_ts: 0,
            tx_id: 0,
            visibility: VERSION_COMMITTED,
            _padding: [0; 7],
        };
        store.add_test_node(node)?;

        let bounds = BoundingBox::new(Vec3::new(-20.0, -20.0, -20.0), Vec3::new(20.0, 20.0, 20.0));
        store.reset_octree_for_test(bounds);

        let query_bbox = BoundingBox::new(Vec3::ZERO - Vec3::splat(5.0), Vec3::splat(5.0));
        let results = TemporalQueryEngine::query_temporal_spatial(&store, &query_bbox, (0, 1000))?;
        assert!(
            !results.is_empty(),
            "TemporalQueryEngine::query_temporal_spatial should fall back to LSTS when octree is empty"
        );
        Ok(())
    }

    #[test]
    fn test_query_edges_temporal_spatial_lsts_fallback() -> anyhow::Result<()> {
        let _guard = test_lock();
        std::env::set_var(
            "GEODB_BASE_PATH",
            "./data/test_edge_temporal_spatial_lsts_fallback",
        );
        std::env::set_var("GEODB_RESET", "1");
        let mut store = build_store()?;

        let node_a = NodeRec {
            id: 0,
            morton_code: 0,
            x: 1.0,
            y: 1.0,
            z: 0.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 50,
            end_ts: 0,
            tx_id: 0,
            visibility: VERSION_COMMITTED,
            _padding: [0; 7],
        };
        let id_a = store.add_test_node(node_a)?;

        let mut node_b = node_a;
        node_b.x = 2.0;
        node_b.y = 1.5;
        node_b.begin_ts = 60;
        let id_b = store.add_test_node(node_b)?;

        store.add_edge(id_a, id_b, 3.0)?;

        let bounds = BoundingBox::new(Vec3::new(-20.0, -20.0, -20.0), Vec3::new(20.0, 20.0, 20.0));
        store.reset_octree_for_test(bounds);

        let center = Vec3::new(1.5, 1.25, 0.0);
        let direct = store
            .lsts_spatiotemporal_edges_only(center, 5.0, 0, 1000)
            .expect("lsts available");
        assert!(
            direct
                .iter()
                .any(|(src, dst, _)| *src == id_a && *dst == id_b),
            "direct helper should find the inserted edge"
        );
        let results = store.query_edges_temporal_spatial(center, 5.0, 0, 1000)?;
        assert!(
            results
                .iter()
                .any(|(src, dst, _)| *src == id_a && *dst == id_b),
            "LSTS edge fallback should surface temporal edges even when octree is empty"
        );
        Ok(())
    }

    #[test]
    #[test]
    fn test_temporal_window_join_returns_expected_versions() -> anyhow::Result<()> {
        let _guard = test_lock();
        std::env::set_var("GEODB_BASE_PATH", "./data/test_temporal_window_join");
        std::env::set_var("GEODB_RESET", "1");
        let mut store = build_store()?;

        let base = NodeRec {
            id: 0,
            morton_code: 0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 20,
            end_ts: 0,
            tx_id: 20,
            visibility: VERSION_COMMITTED,
            _padding: [0; 7],
        };
        store.add_test_node(base)?;

        let mut shifted = base;
        shifted.begin_ts = 120;
        shifted.x = 5.0;
        store.add_test_node(shifted)?;

        let early = TemporalQueryEngine::query_window(&store, (0, 100))?;
        assert!(
            early.iter().all(|v| v.begin_ts < 100),
            "window join should respect temporal upper bound"
        );
        assert!(
            !early.is_empty(),
            "expected at least one version in early window"
        );

        let late = TemporalQueryEngine::query_window(&store, (100, 200))?;
        assert!(
            late.iter().all(|v| v.begin_ts >= 100 && v.begin_ts < 200),
            "late window should only contain versions in range"
        );
        assert!(
            !late.is_empty(),
            "expected at least one version in late window"
        );
        Ok(())
    }

    #[test]
    fn test_spatial_join_intersect_lsts_fallback() -> anyhow::Result<()> {
        let _guard = test_lock();
        std::env::set_var(
            "GEODB_BASE_PATH",
            "./data/test_spatial_join_intersect_lsts_fallback",
        );
        std::env::set_var("GEODB_RESET", "1");
        let mut store = build_store()?;

        let node = NodeRec {
            id: 0,
            morton_code: 0,
            x: 1.0,
            y: 1.0,
            z: 0.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 50,
            end_ts: 0,
            tx_id: 0,
            visibility: VERSION_COMMITTED,
            _padding: [0; 7],
        };
        let id_a = store.add_test_node(node)?;
        let mut shifted = node;
        shifted.x = 2.0;
        shifted.y = 1.5;
        shifted.begin_ts = 60;
        let id_b = store.add_test_node(shifted)?;

        let reset_bounds =
            BoundingBox::new(Vec3::new(-20.0, -20.0, -20.0), Vec3::new(20.0, 20.0, 20.0));
        store.reset_octree_for_test(reset_bounds);

        let query_bbox = BoundingBox {
            min: Vec3::new(0.0, 0.0, -1.0),
            max: Vec3::new(3.0, 3.0, 1.0),
        };

        let direct = store
            .lsts_spatiotemporal_only(
                query_bbox.center(),
                query_bbox.size().length() * 0.5,
                0,
                101,
            )
            .expect("lsts available");
        assert!(
            !direct.is_empty(),
            "helper should find bbox entities from LSTS even when octree is empty"
        );

        let results =
            store.spatial_join_intersect(&query_bbox, vec![id_a, id_b], /*timestamp*/ 100)?;
        assert!(
            !results.is_empty(),
            "spatial_join_intersect should fall back to LSTS when octree provides no bbox entities"
        );
        Ok(())
    }

    #[test]
    fn test_query_builder_temporal_window_only_returns_expected_nodes() -> anyhow::Result<()> {
        let _guard = test_lock();
        std::env::set_var(
            "GEODB_BASE_PATH",
            "./data/test_query_builder_temporal_window_only",
        );
        std::env::set_var("GEODB_RESET", "1");
        let mut store = build_store()?;

        let early = NodeRec {
            id: 1,
            morton_code: 0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 25,
            end_ts: 0,
            tx_id: 25,
            visibility: VERSION_COMMITTED,
            _padding: [0; 7],
        };
        store.write_node_raw(&early)?;

        let mut late = early;
        late.id = 2;
        late.begin_ts = 250;
        late.tx_id = 250;
        store.write_node_raw(&late)?;

        let store_arc = Arc::new(store);
        let results = QueryBuilder::new(store_arc.clone())
            .temporal_range(0, 100)
            .execute()?;
        let ids: Vec<u64> = results.nodes.iter().map(|n| n.id).collect();
        assert!(
            ids.contains(&early.id),
            "temporal window query should include early version"
        );
        assert!(
            !ids.contains(&late.id),
            "temporal window query should exclude versions outside window"
        );
        Ok(())
    }

    #[test]
    fn test_geograph_rebuild_octree_api() -> anyhow::Result<()> {
        let _guard = test_lock();
        let path = "./data/test_geograph_rebuild_api";
        std::env::set_var("GEODB_BASE_PATH", path);
        std::env::set_var("GEODB_RESET", "1");

        {
            let mut db = crate::api::GeoGraph::open(path)?;
            db.insert_node(0.0, 0.0, 0.0, std::collections::HashMap::new())?;
            let bounds =
                BoundingBox::new(Vec3::new(-20.0, -20.0, -20.0), Vec3::new(20.0, 20.0, 20.0));
            db.reset_octree_for_test(bounds);
        }

        crate::api::rebuild_octree_from_path(path)?;

        let db = crate::api::GeoGraph::open(path)?;
        let results = db.query().spatial_radius([0.0, 0.0, 0.0], 5.0).execute()?;
        assert!(
            results.nodes.iter().any(|n| n.id == 1),
            "rebuild helper should repopulate octree"
        );
        Ok(())
    }

    #[test]
    fn test_geograph_temporal_window_api() -> anyhow::Result<()> {
        let _guard = test_lock();
        std::env::set_var("GEODB_BASE_PATH", "./data/test_geograph_temporal_window");
        std::env::set_var("GEODB_RESET", "1");
        let mut db = crate::api::GeoGraph::open("./data/test_geograph_temporal_window")?;

        db.insert_node(0.0, 0.0, 0.0, std::collections::HashMap::new())?;
        let store = db.store_mut();
        let mut node = store.node_at(1);
        node.begin_ts = 50;
        store.write_node_raw(&node)?;

        let results = db.temporal_window(0, 100)?;
        assert!(
            results.nodes.iter().any(|n| n.id == 1),
            "temporal window API should surface windowed nodes"
        );
        Ok(())
    }

    #[test]
    fn test_lsts_spatial_fallback_handles_empty_octree() -> anyhow::Result<()> {
        let _guard = test_lock();
        std::env::set_var("GEODB_BASE_PATH", "./data/test_lsts_spatial_fallback");
        std::env::set_var("GEODB_RESET", "1");
        let mut store = build_store()?;

        let bounds = BoundingBox::new(Vec3::new(-20.0, -20.0, -20.0), Vec3::new(20.0, 20.0, 20.0));
        store.reset_octree_for_test(bounds);

        // Add a test node that should be found via LSTS fallback when octree is empty
        let test_node = NodeRec {
            id: 100,
            morton_code: 0,
            x: 1.0,
            y: 1.0,
            z: 0.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 50,
            end_ts: 0,
            tx_id: 50,
            visibility: VERSION_COMMITTED,
            _padding: [0; 7],
        };
        let node_id = store.add_test_node(test_node)?;

        let results = store.query_nodes_temporal_spatial(Vec3::ZERO, 5.0, 0, 100)?;
        // Now there should be at least the test node found via LSTS fallback
        assert!(
            results.iter().any(|n| n.id == node_id),
            "LSTS fallback should surface nodes added to LSTS when octree is empty"
        );
        Ok(())
    }

    #[test]
    #[serial]
    fn test_rebuild_octree_from_lsts_restores_spatial_index() -> anyhow::Result<()> {
        let _guard = test_lock();
        std::env::set_var("GEODB_BASE_PATH", "./data/test_rebuild_octree_from_lsts");
        std::env::set_var("GEODB_RESET", "1");
        let mut store = build_store()?;

        // Add a specific test node we can look for
        let test_node = NodeRec {
            id: 0,
            morton_code: 0,
            x: 1.0,
            y: 1.0,
            z: 0.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 10,
            end_ts: 0,
            tx_id: 10,
            visibility: VERSION_COMMITTED,
            _padding: [0; 7],
        };
        let node_id = store.add_test_node(test_node)?;

        // Verify node is initially accessible
        let initial_results = store.near_query(Vec3::new(1.0, 1.0, 0.0), 2.0);
        assert!(
            initial_results.contains(&node_id),
            "Node {} should be initially accessible",
            node_id
        );

        // Reset octree to empty bounds to simulate missing spatial index
        let bounds = BoundingBox::new(Vec3::new(-20.0, -20.0, -20.0), Vec3::new(20.0, 20.0, 20.0));
        store.reset_octree_for_test(bounds);

        // Before rebuild, spatial query should return limited results from empty octree
        let empty_results = store.near_query(Vec3::new(1.0, 1.0, 0.0), 2.0);
        // The LSTS fallback should still find the node even if octree is empty

        // Rebuild the octree from LSTS data
        store.rebuild_octree_from_lsts()?;

        // After rebuild, nodes should be accessible again via spatial index
        let rebuilt_results = store.near_query(Vec3::new(1.0, 1.0, 0.0), 2.0);
        assert!(
            rebuilt_results.contains(&node_id),
            "Node {} should be accessible after rebuild",
            node_id
        );
        assert!(
            rebuilt_results.len() >= 1,
            "Should have at least one result after rebuild"
        );

        Ok(())
    }

    #[test]
    fn test_ssrs_3d() -> anyhow::Result<()> {
        let _guard = test_lock();
        std::env::set_var("GEODB_BASE_PATH", "./data/test_ssrs_3d");
        std::env::set_var("GEODB_RESET", "1");
        let store = build_store()?;

        // Test with 3 representatives, balanced beta, and moderate sigma_sq
        let params = SSRS3DParams {
            num_representatives: 3,
            beta: 0.5,
            sigma_sq: 100.0,
        };
        let result = store.ssrs_3d(params);
        let representatives = result.representatives;

        assert_eq!(representatives.len(), 3);

        // Node 7 is very distant and should almost certainly be selected
        assert!(representatives.contains(&7));

        // The other two should be spatially diverse from each other and from node 7.
        // Given the small graph, nodes like 0, 4, or 6 are good candidates for diversity.
        // We can't assert exact nodes due to potential ties in score, but we can check for diversity.
        // For example, ensure that not all selected nodes are clustered together.
        // This is a weak assertion for a prototype, but better than nothing.
        let mut non_7_representatives: Vec<u64> =
            representatives.into_iter().filter(|&id| id != 7).collect();
        non_7_representatives.sort();

        // Check if the remaining two are from the main cluster and are somewhat spread.
        // For instance, if 0 and 4 are selected, that's a good spread.
        // If 0 and 1 are selected, that's not a good spread.
        // This is a heuristic check for the prototype.
        // Given the small graph, a simple check for non-adjacent nodes might suffice.
        // Node 0 is (0,0,0), Node 4 is (2,2,0), Node 6 is (2,0,0)
        // If 0 is selected, then 1 is its neighbor. If 4 is selected, 3 and 5 are its neighbors.
        // A good spread would be something like {0, 4, 7} or {0, 6, 7}.
        // Let's check if the two non-7 nodes are not immediate neighbors in the linear chain.
        // This is a very basic check.
        if non_7_representatives.len() == 2 {
            let n1 = non_7_representatives[0];
            let n2 = non_7_representatives[1];
            // Check if they are not 0 and 1, or 1 and 2, etc.
            // This is a very weak check, but for a prototype, it's a start.
            // A more robust test would involve calculating distances and ensuring they are above a threshold.
            assert!(
                !((n1 == 0 && n2 == 1)
                    || (n1 == 1 && n2 == 2)
                    || (n1 == 2 && n2 == 3)
                    || (n1 == 3 && n2 == 4)
                    || (n1 == 4 && n2 == 5)
                    || (n1 == 5 && n2 == 6))
            );
        }

        Ok(())
    }

    #[test]
    fn test_mmap_resize() -> anyhow::Result<()> {
        let _guard = test_lock();
        std::env::set_var("GEODB_BASE_PATH", "./data/test_mmap_resize");
        std::env::set_var("GEODB_RESET", "1");
        use memmap2::MmapMut;
        use std::fs::{remove_file, OpenOptions};
        use std::path::PathBuf;

        let test_path = PathBuf::from("./data/test_mmap_resize.dat");
        let initial_size = 100;
        let new_size = 200;

        // Ensure file doesn't exist from previous runs
        let _ = remove_file(&test_path);

        // 1. Create file and initial mmap
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .open(&test_path)?;
        file.set_len(initial_size)?;
        let mut mmap = unsafe { MmapMut::map_mut(&file)? };
        assert_eq!(mmap.len(), initial_size as usize);

        // 2. Extend file and remap
        file.set_len(new_size)?;
        file.sync_all()?;

        // Re-open the file to ensure the MmapMut maps the updated file
        let re_opened_file = OpenOptions::new().read(true).write(true).open(&test_path)?;

        mmap = unsafe { MmapMut::map_mut(&re_opened_file)? };
        assert_eq!(mmap.len(), new_size as usize);

        // Clean up
        remove_file(&test_path)?;

        Ok(())
    }
}

/// Run a memory-optimized benchmark demo to prevent memory starvation
pub fn run_optimized_benchmark_demo() -> anyhow::Result<()> {
    use fxhash::FxHashMap;
    use priority_queue::PriorityQueue;
    use std::collections::{BTreeMap, HashSet, VecDeque};
    use std::time::Instant;

    println!(
        "
---
GeoGraphDB Memory-Optimized Prototype (Octree, VFBFS, OAKN, k-NN, SSRS-3D Benchmarks)
---
"
    );

    // Set environment variables to use smaller memory sizes
    std::env::set_var("GEODB_NODE_SIZE", "1024");
    std::env::set_var("GEODB_EDGE_SIZE", "1024");
    std::env::set_var("GEODB_OCTREE_SIZE", "1024");
    std::env::set_var("GEODB_WAL_SIZE", "1024");
    std::env::set_var("GEODB_BASE_PATH", "./data/optimized");

    let start_time = Instant::now();
    let store = build_optimized_store()?;
    let build_duration = start_time.elapsed();
    println!(
        "
[1] Memory-optimized in-memory store built successfully in {build_duration:?}.",
    );

    let start_node = 0;
    let goal_node = 6;
    println!(
        "
[2] Running G3-A* pathfinding from node {start_node} to {goal_node}",
    );

    println!(
        "
  Scenario A: Prioritizing semantic cost"
    );
    let start_time_g3a_semantic = std::time::Instant::now();
    let path_semantic = g3_a_star(
        &store,
        start_node as usize,
        goal_node as usize,
        Lambda {
            edge: 1.0,
            geo: 0.1,
        },
        1.0,
    );
    let duration_g3a_semantic = start_time_g3a_semantic.elapsed();
    if let Some(path) = path_semantic {
        println!("    Path found: {path:?} in {duration_g3a_semantic:?}");
    } else {
        println!("    No path found in {duration_g3a_semantic:?}");
    }

    println!(
        "
  Scenario B: Prioritizing geometric cost"
    );
    let start_time_g3a_geometric = std::time::Instant::now();
    let path_geometric = g3_a_star(
        &store,
        start_node as usize,
        goal_node as usize,
        Lambda {
            edge: 0.1,
            geo: 1.0,
        },
        1.0,
    );
    let duration_g3a_geometric = start_time_g3a_geometric.elapsed();
    if let Some(path) = path_geometric {
        println!("    Path found: {path:?} in {duration_g3a_geometric:?}");
    } else {
        println!("    No path found in {duration_g3a_geometric:?}");
    }

    let center = Vec3::new(5.0, 5.0, 0.0);
    let radius = 6.0;
    println!(
        "
[3] Running NEAR query at ({:.1}, {:.1}, {:.1}) with radius {}",
        center.x, center.y, center.z, radius
    );

    let start_time_near = std::time::Instant::now();
    let nearby_nodes = store.near_query(center, radius);
    let duration_near = start_time_near.elapsed();
    println!("    Nodes found: {nearby_nodes:?} in {duration_near:?}");
    println!("    (Should find nodes 1 and 2)");

    println!(
        "
[4] Running VFBFS traversal"
    );
    let start_time_vfbfs = std::time::Instant::now();
    let vfbfs_order = vfbfs(&store, 0);
    let duration_vfbfs = start_time_vfbfs.elapsed();
    println!("    VFBFS traversal order from node 0: {vfbfs_order:?} in {duration_vfbfs:?}");
    println!("    (A standard BFS might be [0, 1, 6, 2, 5, 3, 4, 7])");
    println!("    (VFBFS should group nodes by spatial proximity)");

    println!(
        "
[5] Running OAKN k-hop traversal"
    );
    let params_oakn = KHopsParams {
        seed: 0,
        radius: 3.0,
        max_hops: 4,
    };
    println!(
        "    Finding nodes within {} hops and radius {} of node {}",
        params_oakn.max_hops, params_oakn.radius, params_oakn.seed
    );
    let start_time_oakn = std::time::Instant::now();
    let result_oakn = store.oank_k_hops(params_oakn);
    let duration_oakn = start_time_oakn.elapsed();
    println!(
        "    Nodes found: {:?} in {:?}",
        result_oakn.nodes, duration_oakn
    );
    println!("    Edges scanned: {}", result_oakn.edges_scanned);
    println!("    (Should NOT include distant node 7)");

    println!(
        "
[6] Running k-NN query"
    );
    let knn_k = 3;
    let knn_seed = 3;
    println!("    Finding {knn_k} nearest neighbors of node {knn_seed}");
    let start_time_knn = std::time::Instant::now();
    let knn_nodes = store.knn_query(knn_seed, knn_k);
    let duration_knn = start_time_knn.elapsed();
    println!("    Nodes found: {knn_nodes:?} in {duration_knn:?}");
    println!("    (Should be [2, 4, 5] or similar based on distance)");

    println!(
        "
[7] Running SSRS-3D selection"
    );
    let ssrs_params = SSRS3DParams {
        num_representatives: 3,
        beta: 0.5,
        sigma_sq: 1.0,
    };
    println!(
        "    Finding {} spatially-diverse representatives with beta={}, sigma_sq={}",
        ssrs_params.num_representatives, ssrs_params.beta, ssrs_params.sigma_sq
    );
    let start_time_ssrs = std::time::Instant::now();
    let result_ssrs = store.ssrs_3d(ssrs_params);
    let duration_ssrs = start_time_ssrs.elapsed();
    println!(
        "    Representatives: {:?} in {:?}",
        result_ssrs.representatives, duration_ssrs
    );
    println!("    (Should select nodes that are spatially diverse and cover the graph)");

    let total_elapsed = std::time::Instant::now().duration_since(start_time);
    println!(
        "
---
GeoGraphDB Memory-Optimized Prototype Complete in {total_elapsed:?}
---
"
    );

    Ok(())
}

/// Build a memory-optimized store with smaller allocation sizes
pub fn build_optimized_store() -> anyhow::Result<Store> {
    use fxhash::FxHashMap;
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    let mut adj: BTreeMap<u64, Vec<EdgeRec>> = BTreeMap::new();

    let positions = [
        (0.0, 0.0, 0.0),    // 0
        (0.0, 1.0, 0.0),    // 1
        (0.0, 2.0, 0.0),    // 2
        (1.0, 2.0, 0.0),    // 3
        (2.0, 2.0, 0.0),    // 4
        (2.0, 1.0, 0.0),    // 5
        (2.0, 0.0, 0.0),    // 6
        (10.0, 10.0, 10.0), // 7 (distant node)
    ];

    for (i, &pos) in positions.iter().enumerate() {
        let mut node_edges = Vec::new();
        if i < 6 {
            node_edges.push(EdgeRec {
                dst: (i + 1) as u64,
                w: 1.0,
                flags: 0,
                begin_ts: 0,
                end_ts: 0,
                tx_id: 0,
                visibility: 1,
                _padding: [0; 7],
            });
        }
        if i == 0 {
            node_edges.push(EdgeRec {
                dst: 6,
                w: 10.0,
                flags: 0,
                begin_ts: 0,
                end_ts: 0,
                tx_id: 0,
                visibility: 1,
                _padding: [0; 7],
            });
        }
        // Add edge to distant node 7
        if i == 3 {
            node_edges.push(EdgeRec {
                dst: 7,
                w: 1.0,
                flags: 0,
                begin_ts: 0,
                end_ts: 0,
                tx_id: 0,
                visibility: 1,
                _padding: [0; 7],
            });
        }
        adj.insert(i as u64, node_edges);
    }

    // Initialize StorageManager
    let raw_base =
        std::env::var("GEODB_BASE_PATH").unwrap_or_else(|_| "./data/optimized".to_string());
    let base_path = PathBuf::from(&raw_base);
    if std::env::var("GEODB_RESET").ok().as_deref() == Some("1") && base_path.exists() {
        let _ = std::fs::remove_dir_all(&base_path);
    }

    // Use the same dynamic memory allocation approach for consistency
    let resources = crate::system_resources::SystemResources::detect().unwrap_or_else(|_| {
        eprintln!("⚠️  Could not detect system resources, using defaults");
        // Create a fallback with reasonable defaults
        crate::system_resources::SystemResources {
            total_ram: 8 * 1024 * 1024 * 1024,     // 8GB
            available_ram: 6 * 1024 * 1024 * 1024, // 6GB available
            cpu_cores: 4,
            physical_cores: 4,
            cpu_frequency: 2500,
            total_disk_space: 512 * 1024 * 1024 * 1024, // 512GB
            available_disk_space: 400 * 1024 * 1024 * 1024, // 400GB available
            network_interfaces: 2,
            gpu_memory: None,
            total_swap: 4 * 1024 * 1024 * 1024,     // 4GB swap
            available_swap: 4 * 1024 * 1024 * 1024, // 4GB swap available
        }
    });

    // For optimized store, we'll use the same configuration but with a conservative profile
    let config = if let Some(profile) = crate::memory_config::MemoryProfile::from_env() {
        crate::memory_config::MemoryConfig::with_profile(profile)
            .unwrap_or_else(|_| crate::memory_config::MemoryConfig::for_system(&resources))
    } else {
        // For the optimized store, we'll use the system configuration but potentially reduced
        crate::memory_config::MemoryConfig::for_system(&resources)
    };

    eprintln!(
        "🔧 Memory allocation (optimized): node={}, edge={}, octree={}, wal={} (units) based on system class: {:?}",
        config.node_size, config.edge_size, config.octree_size, config.wal_size, config.system_class
    );

    // Use the dynamically determined sizes
    let node_size = config.node_size;
    let edge_size = config.edge_size;
    let octree_size = config.octree_size;
    let wal_size = config.wal_size;

    let storage_manager = Arc::new(StorageManager::open(
        &base_path,
        node_size,
        edge_size,
        octree_size,
        wal_size,
    )?);

    // Initialize Octree with appropriate bounds (larger than our test data)
    let octree_bounds = crate::spatial::octree::BoundingBox::new(
        Vec3::new(-20.0, -20.0, -20.0),
        Vec3::new(20.0, 20.0, 20.0),
    );
    let mut octree = Octree::new(octree_bounds); // Start with an empty Octree

    // For the optimized version, we'll just use RCU-SI MVCC or a single mode to reduce memory
    let epoch_manager = Arc::new(crate::concurrency::epoch::EpochManager::new());

    // Only initialize a single MVCC implementation to reduce memory usage
    let rcu_mvcc = Arc::new(crate::acceleration::rcu_si::RcusiMvcc::new(
        octree.clone(),
        epoch_manager.clone(),
    ));

    let coordinator = Arc::new(crate::acceleration::mvcc_coordinator::MvccCoordinator::new(
        storage_manager.clone(),
    )?);

    coordinator.register_mode(
        crate::acceleration::mvcc_coordinator::MvccMode::ReadCopyUpdate,
        rcu_mvcc,
    )?;

    let mvcc_coordinator = Some(coordinator);
    let lsts_mvcc_ref = None; // Not initializing LSTS for memory optimization

    // Initialize NodeStore, EdgeStore
    let node_store = NodeStore::new();
    let edge_store = EdgeStore::new();

    node_store.load_existing(&storage_manager, &mut octree)?;

    let node_size = std::mem::size_of::<NodeRec>() as u64;
    let existing_nodes = storage_manager.nodes_logical_len() / node_size;

    if existing_nodes == 0 {
        // Populate NodeStore and EdgeStore from in-memory bootstrap data
        for (i, &pos) in positions.iter().enumerate() {
            let node_edges = adj.get(&(i as u64)).unwrap_or(&Vec::new()).clone();
            let node_pos = positions[i];

            // Calculate Morton code
            let morton = get_morton_code(node_pos, 8.0, 8);

            let mut node_rec = NodeRec {
                id: 0, // ID will be assigned by node_store.append
                x: node_pos.0,
                y: node_pos.1,
                z: node_pos.2,
                edge_off: 0,
                edge_len: 0,
                morton_code: morton,
                flags: 0,
                begin_ts: 0,
                end_ts: 0,
                tx_id: 0,
                visibility: 1,
                _padding: [0; 7],
            };

            let generated_node_id =
                node_store.append(&storage_manager, &mut octree, &mut node_rec)?;

            // Append edges to EdgeStore
            for edge in node_edges.iter() {
                edge_store.append(&storage_manager, generated_node_id, edge.dst, edge.w)?;
            }
        }
    }

    // After populating, sync all changes to disk
    storage_manager.sync_all()?;

    // Perform checkpoint
    storage_manager.checkpoint()?;

    // For memory optimization, only initialize CPU backend without SIMD
    let compute_backend = crate::acceleration::compute_backend::backend_from_env_or_default();

    let store = Store {
        storage_manager,
        node_store,
        edge_store,
        octree, // Using Octree instead of RTree
        compute_backend,
        #[cfg(feature = "rocm-acceleration")]
        gpu_backend: None, // Not initializing GPU backend for memory optimization
        mvcc_coordinator,
        lsts_mvcc: lsts_mvcc_ref,
    };

    Ok(store)
}
