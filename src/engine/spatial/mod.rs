//! Spatial Join Engine for GeoGraphDB
//!
//! Provides spatial join operators that combine geometric proximity with temporal validity
//! and MVCC consistency. All joins respect VERSION_COMMITTED visibility rules.
//!
//! **Current Implementation:** Naive O(N × M) double iteration
//! **Future Optimization:** Dual-octree traversal for O(N log M) complexity
//!
//! # Join Types
//!
//! 1. **Distance Join**: Find all node pairs within a distance threshold
//!    - Use case: "Find all edges within 10 units of node X at timestamp T"
//!    - Returns: Vec<(EntityVersion, EntityVersion, f32)> with distances
//!
//! 2. **Intersect Join**: Find all nodes whose bounding boxes intersect
//!    - Use case: "Find all nodes overlapping with region R at timestamp T"
//!    - Returns: Vec<(EntityVersion, EntityVersion)> for overlapping pairs
//!
//! # Temporal Integration
//!
//! All spatial joins support temporal predicates:
//! - Respect MVCC visibility (VERSION_COMMITTED only)
//! - Filter by timestamp (begin_ts constraint)
//! - Reuse EntityVersion type from temporal engine
//!
//! # Performance Characteristics
//!
//! **Naive Implementation (Current):**
//! - Distance join: O(N × M) where N = left set, M = right set
//! - Intersect join: O(N × M) with bounding box checks
//! - Memory: O(1) auxiliary space (streaming)
//!
//! **Future with Dual-Octree (Month 2):**
//! - Distance join: O(N log M) with spatial pruning
//! - Intersect join: O(N log M) with octree traversal
//! - 10-100x speedup expected for localized queries

use anyhow::Result;
use glam::Vec3;

use crate::engine::temporal::EntityVersion;
use crate::spatial::octree::BoundingBox;

/// Spatial join result containing two matched entities and optional distance
#[derive(Clone, Debug, PartialEq)]
pub struct SpatialJoinResult {
    /// Left entity (e.g., source node)
    pub left: EntityVersion,

    /// Right entity (e.g., candidate neighbor)
    pub right: EntityVersion,

    /// Euclidean distance between entities (if distance join)
    pub distance: Option<f32>,
}

impl SpatialJoinResult {
    /// Create a distance join result with computed distance
    pub fn with_distance(left: EntityVersion, right: EntityVersion) -> Self {
        let distance = left.position.distance(right.position);
        Self {
            left,
            right,
            distance: Some(distance),
        }
    }

    /// Create an intersect join result (no distance needed)
    pub fn without_distance(left: EntityVersion, right: EntityVersion) -> Self {
        Self {
            left,
            right,
            distance: None,
        }
    }
}

/// Spatial join engine trait for geometric proximity queries
///
/// Implementations must:
/// - Respect MVCC visibility (VERSION_COMMITTED only)
/// - Support temporal predicates (timestamp filtering)
/// - Provide symmetric results (A join B == B join A)
/// - Ensure idempotence (joining same set yields same results)
pub trait SpatialJoinEngine {
    /// Distance join: Find all node pairs within max_distance at given timestamp
    ///
    /// Returns pairs (left, right, distance) where:
    /// - `left` is from the source set
    /// - `right` is from the candidate set
    /// - `distance <= max_distance`
    /// - Both entities are VERSION_COMMITTED at `timestamp`
    ///
    /// # Arguments
    ///
    /// * `source_ids` - Entity IDs to join from (left side)
    /// * `candidate_ids` - Entity IDs to join with (right side)
    /// * `max_distance` - Maximum Euclidean distance threshold
    /// * `timestamp` - Temporal validity constraint (begin_ts must match)
    ///
    /// # Performance
    ///
    /// - Current: O(|source| × |candidate|) naive iteration
    /// - Future: O(|source| log |candidate|) with dual-octree
    ///
    /// # Example
    ///
    /// ```rust,ignore
    /// // Find all nodes within 10 units of node 42 at timestamp 1000
    /// let results = store.spatial_join_distance(
    ///     vec![42],           // Source: single node
    ///     (0..1000).collect(), // Candidates: all nodes
    ///     10.0,               // Distance threshold
    ///     1000,               // Timestamp
    /// )?;
    ///
    /// for result in results {
    ///     println!("Node {} is {} units from node {}",
    ///         result.right.id,
    ///         result.distance.unwrap(),
    ///         result.left.id
    ///     );
    /// }
    /// ```
    fn spatial_join_distance(
        &self,
        source_ids: Vec<u64>,
        candidate_ids: Vec<u64>,
        max_distance: f32,
        timestamp: u64,
    ) -> Result<Vec<SpatialJoinResult>>;

    /// Intersect join: Find all nodes whose bounding boxes intersect with query region
    ///
    /// Returns pairs (left, right) where:
    /// - `left` is from the source set (nodes inside query_bbox)
    /// - `right` is from the candidate set (nodes potentially overlapping)
    /// - Bounding boxes intersect spatially
    /// - Both entities are VERSION_COMMITTED at `timestamp`
    ///
    /// # Arguments
    ///
    /// * `query_bbox` - Spatial region to intersect with
    /// * `candidate_ids` - Entity IDs to test for intersection
    /// * `timestamp` - Temporal validity constraint
    ///
    /// # Performance
    ///
    /// - Current: O(N × M) with bounding box checks
    /// - Future: O(N log M) with octree spatial index
    ///
    /// # Example
    ///
    /// ```rust,ignore
    /// use glam::Vec3;
    /// use crate::spatial::octree::BoundingBox;
    ///
    /// // Find all nodes intersecting with region [0,0,0] to [10,10,10]
    /// let bbox = BoundingBox {
    ///     min: Vec3::new(0.0, 0.0, 0.0),
    ///     max: Vec3::new(10.0, 10.0, 10.0),
    /// };
    ///
    /// let results = store.spatial_join_intersect(
    ///     &bbox,
    ///     (0..1000).collect(), // All nodes
    ///     1000,                // Timestamp
    /// )?;
    /// ```
    fn spatial_join_intersect(
        &self,
        query_bbox: &BoundingBox,
        candidate_ids: Vec<u64>,
        timestamp: u64,
    ) -> Result<Vec<SpatialJoinResult>>;

    /// Optional: Iterator version of distance join for streaming large results
    ///
    /// Use when result sets are large (>10K pairs) to avoid memory overhead.
    /// Default implementation collects into Vec (can be overridden for streaming).
    fn spatial_join_distance_iter<'a>(
        &'a self,
        source_ids: Vec<u64>,
        candidate_ids: Vec<u64>,
        max_distance: f32,
        timestamp: u64,
    ) -> Result<Box<dyn Iterator<Item = SpatialJoinResult> + 'a>> {
        let results = self.spatial_join_distance(
            source_ids,
            candidate_ids,
            max_distance,
            timestamp,
        )?;
        Ok(Box::new(results.into_iter()))
    }
}

/// Helper: Compute bounding box for a point with radius (for distance queries)
pub fn point_bounding_box(center: Vec3, radius: f32) -> BoundingBox {
    BoundingBox {
        min: Vec3::new(center.x - radius, center.y - radius, center.z - radius),
        max: Vec3::new(center.x + radius, center.y + radius, center.z + radius),
    }
}

/// Helper: Check if two bounding boxes intersect
pub fn bboxes_intersect(a: &BoundingBox, b: &BoundingBox) -> bool {
    // AABB intersection test: boxes intersect if they overlap on all three axes
    a.max.x >= b.min.x && a.min.x <= b.max.x
        && a.max.y >= b.min.y && a.min.y <= b.max.y
        && a.max.z >= b.min.z && a.min.z <= b.max.z
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_point_bounding_box() {
        let center = Vec3::new(5.0, 5.0, 5.0);
        let bbox = point_bounding_box(center, 2.0);

        assert_eq!(bbox.min, Vec3::new(3.0, 3.0, 3.0));
        assert_eq!(bbox.max, Vec3::new(7.0, 7.0, 7.0));
    }

    #[test]
    fn test_bboxes_intersect() {
        let a = BoundingBox {
            min: Vec3::new(0.0, 0.0, 0.0),
            max: Vec3::new(10.0, 10.0, 10.0),
        };

        let b = BoundingBox {
            min: Vec3::new(5.0, 5.0, 5.0),
            max: Vec3::new(15.0, 15.0, 15.0),
        };

        let c = BoundingBox {
            min: Vec3::new(20.0, 20.0, 20.0),
            max: Vec3::new(30.0, 30.0, 30.0),
        };

        assert!(bboxes_intersect(&a, &b)); // Overlapping
        assert!(!bboxes_intersect(&a, &c)); // Disjoint
        assert!(bboxes_intersect(&a, &a)); // Self-intersection
    }
}
