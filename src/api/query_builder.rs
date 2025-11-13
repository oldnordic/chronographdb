//! Fluent query builder for GeoGraphDB.

use super::types::{Node, QueryResults};
use crate::engine::TemporalQueryEngine;
use crate::Store;
use anyhow::Result;
use std::sync::Arc;

/// Fluent query builder for spatiotemporal queries.
pub struct QueryBuilder {
    store: Arc<Store>,
    temporal_range: Option<(u64, u64)>,
    spatial_radius: Option<([f32; 3], f32)>,
    spatial_box: Option<([f32; 3], [f32; 3])>,
}

impl QueryBuilder {
    pub(crate) fn new(store: Arc<Store>) -> Self {
        Self {
            store,
            temporal_range: None,
            spatial_radius: None,
            spatial_box: None,
        }
    }

    /// Filter by temporal range (logical time).
    ///
    /// # Arguments
    /// * `start_epoch` - Start of temporal range (inclusive)
    /// * `end_epoch` - End of temporal range (inclusive)
    pub fn temporal_range(mut self, start_epoch: u64, end_epoch: u64) -> Self {
        self.temporal_range = Some((start_epoch, end_epoch));
        self
    }

    /// Filter by spatial radius around a center point.
    ///
    /// # Arguments
    /// * `center` - Center point [x, y, z] in meters
    /// * `radius` - Search radius in meters
    pub fn spatial_radius(mut self, center: [f32; 3], radius: f32) -> Self {
        self.spatial_radius = Some((center, radius));
        self
    }

    /// Filter by spatial bounding box.
    ///
    /// # Arguments
    /// * `min` - Minimum corner [x, y, z] in meters
    /// * `max` - Maximum corner [x, y, z] in meters
    pub fn spatial_box(mut self, min: [f32; 3], max: [f32; 3]) -> Self {
        self.spatial_box = Some((min, max));
        self
    }

    /// Execute the query and return results.
    pub fn execute(self) -> Result<QueryResults> {
        let mut results = QueryResults::new();

        // If we have both temporal and spatial filters, use optimized spatiotemporal query
        if let (Some((start_epoch, end_epoch)), Some((center, radius))) =
            (self.temporal_range, self.spatial_radius)
        {
            // Use LSTS-accelerated spatiotemporal query
            let center_vec = glam::Vec3::new(center[0], center[1], center[2]);
            let node_recs = self.store.query_nodes_temporal_spatial(
                center_vec,
                radius,
                start_epoch,
                end_epoch,
            )?;

            for node_rec in node_recs {
                results.nodes.push(Node {
                    id: node_rec.id,
                    x: node_rec.x,
                    y: node_rec.y,
                    z: node_rec.z,
                    properties: Default::default(),
                });
            }
        } else if let Some((center, radius)) = self.spatial_radius {
            // Spatial-only query using octree
            let center_vec = glam::Vec3::new(center[0], center[1], center[2]);
            let node_ids = self.store.near_query(center_vec, radius);
            let node_points: Vec<_> = node_ids
                .iter()
                .map(|&id| {
                    let node = self.store.node_at(id as usize);
                    crate::storage::data_structures::NodePoint {
                        id: node.id,
                        x: node.x,
                        y: node.y,
                        z: node.z,
                    }
                })
                .collect();
            for point in node_points {
                results.nodes.push(Node {
                    id: point.id,
                    x: point.x,
                    y: point.y,
                    z: point.z,
                    properties: Default::default(),
                });
            }
        } else if let Some((start_epoch, end_epoch)) = self.temporal_range {
            let versions = self.store.query_window((start_epoch, end_epoch))?;
            for version in versions {
                results.nodes.push(Node {
                    id: version.id,
                    x: version.position.x,
                    y: version.position.y,
                    z: version.position.z,
                    properties: Default::default(),
                });
            }
        }

        Ok(results)
    }
}
