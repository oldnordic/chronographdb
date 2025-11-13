//! Temporal Query Engine - Phase B Month 1
//!
//! Provides temporal range queries and composite temporal-spatial predicates
//! built on verified LSTS (Log-Structured Time-Series) foundation.
//!
//! **Key Features:**
//! - Half-open interval `[start_ts, end_ts)` semantics
//! - MVCC-aware visibility filtering
//! - Iterator streaming for large result sets
//! - Octree-accelerated spatial predicates
//!
//! **Property Guarantees:**
//! - **Ordering:** Results sorted by non-decreasing timestamp
//! - **Completeness:** Every committed version in range appears exactly once
//! - **Consistency:** Adjacent interval queries reconstruct full timeline

use anyhow::Result;
use glam::Vec3;

use crate::spatial::octree::BoundingBox;
use crate::storage::data_structures::{NodeRec, VERSION_COMMITTED};

/// Versioned entity snapshot with MVCC metadata
#[derive(Clone, Debug, PartialEq)]
pub struct EntityVersion {
    /// Entity ID
    pub id: u64,

    /// 3D spatial position
    pub position: Vec3,

    /// Temporal validity range [begin_ts, end_ts)
    /// - begin_ts: When this version became valid
    /// - end_ts: When this version was superseded (0 = current)
    pub begin_ts: u64,
    pub end_ts: u64,

    /// Transaction metadata
    pub tx_id: u64,
    pub visibility: u8,

    /// Additional graph metadata
    pub edge_offset: u32,
    pub edge_count: u32,
}

impl From<NodeRec> for EntityVersion {
    fn from(node: NodeRec) -> Self {
        Self {
            id: node.id,
            position: Vec3::new(node.x, node.y, node.z),
            begin_ts: node.begin_ts,
            end_ts: node.end_ts,
            tx_id: node.tx_id,
            visibility: node.visibility,
            edge_offset: node.edge_off,
            edge_count: node.edge_len,
        }
    }
}

/// Temporal Query Engine trait
///
/// Provides efficient temporal range scans with optional spatial predicates.
pub trait TemporalQueryEngine {
    /// Return all visible versions of a single entity within [start_ts, end_ts).
    ///
    /// # Half-Open Interval Semantics
    /// - Inclusive start: versions with `begin_ts >= start_ts` included
    /// - Exclusive end: versions with `begin_ts < end_ts` included
    ///
    /// # MVCC Visibility
    /// - Only returns `VERSION_COMMITTED` versions
    /// - Filters out uncommitted and aborted versions
    ///
    /// # Property Guarantees
    /// - **Ordering:** Results sorted by `begin_ts` (non-decreasing)
    /// - **Completeness:** All committed versions in `[start_ts, end_ts)` returned
    /// - **Idempotence:** Multiple calls with same parameters yield identical results
    ///
    /// # Performance Target
    /// - <10ms for ranges spanning 1000 versions
    /// - Uses binary search on LSTS slice timeline
    ///
    /// # Example
    /// ```ignore
    /// // Query all versions of entity 42 between timestamps 100-200
    /// let versions = engine.query_range(42, 100, 200)?;
    /// assert!(versions.iter().all(|v| v.begin_ts >= 100 && v.begin_ts < 200));
    /// assert!(versions.windows(2).all(|w| w[0].begin_ts <= w[1].begin_ts));
    /// ```
    fn query_range(&self, entity_id: u64, start_ts: u64, end_ts: u64)
        -> Result<Vec<EntityVersion>>;

    /// Return all entity versions intersecting both a spatial region and a time window.
    ///
    /// # Composite Predicate Evaluation
    /// - Spatial filter: entity position intersects `bbox`
    /// - Temporal filter: version valid in `[time_range.0, time_range.1)`
    /// - Both predicates must be satisfied
    ///
    /// # Optimization Strategy
    /// 1. Octree spatial query → candidate entity IDs
    /// 2. For each candidate: temporal range scan
    /// 3. Filter by MVCC visibility
    ///
    /// # Performance Target
    /// - Leverages octree pruning (80-95% rejection rate)
    /// - <50ms for 10K entities × 100 versions each
    ///
    /// # Example
    /// ```ignore
    /// // Query all versions in spatial bbox [0,0,0]-[10,10,10] during time 100-200
    /// let bbox = BoundingBox { min: Vec3::ZERO, max: Vec3::splat(10.0) };
    /// let versions = engine.query_temporal_spatial(&bbox, (100, 200))?;
    /// ```
    fn query_temporal_spatial(
        &self,
        bbox: &BoundingBox,
        time_range: (u64, u64),
    ) -> Result<Vec<EntityVersion>>;

    /// Return all entity versions active within the supplied time window.
    ///
    /// # Semantics
    /// - Includes every committed version whose `begin_ts` falls inside `[time_range.0, time_range.1)`
    /// - Results are sorted by `(id, begin_ts)`
    ///
    /// # Use Case
    /// - Temporal window joins
    /// - Build-time analytics for \"who was active during this interval?\"
    fn query_window(&self, time_range: (u64, u64)) -> Result<Vec<EntityVersion>>;

    /// Optional iterator form for streaming large result sets.
    ///
    /// # Streaming Benefits
    /// - Avoids allocating entire result set upfront
    /// - Enables pipeline-style processing
    /// - Interruptible for early termination
    ///
    /// # Default Implementation
    /// - Eagerly evaluates `query_range()` and wraps in iterator
    /// - Concrete implementations can override for true streaming
    fn query_range_iter(
        &self,
        entity_id: u64,
        start_ts: u64,
        end_ts: u64,
    ) -> Result<Box<dyn Iterator<Item = EntityVersion> + '_>> {
        let results = self.query_range(entity_id, start_ts, end_ts)?;
        Ok(Box::new(results.into_iter()))
    }
}
