//! 4D Spatiotemporal Octree for GeoGraphDB
//!
//! This module extends the 3D octree to 4D by adding a temporal dimension.
//! The key innovation is the 16-child structure: 8 spatial octants × 2 temporal directions.
//!
//! # Design
//!
//! Traditional 3D octree: 8 children (spatial only)
//! GeoGraphDB 4D octree: 16 children (8 spatial × 2 temporal)
//!
//! ```text
//! Parent Node
//!     |
//! +---+---+---+---+---+---+---+---+---+---+---+---+---+---+---+---+  
//! |0-P|0-F|1-P|1-F|2-P|2-F|3-P|3-F|4-P|4-F|5-P|5-F|6-P|6-F|7-P|7-F|
//! +---+---+---+---+---+---+---+---+---+---+---+---+---+---+---+---+
//!  BFL     BFR     BBL     BBR     TFL     TFR     TBL     TBR
//!  Past/Future pairs for each spatial octant
//! ```
//!
//! # Temporal Navigation
//!
//! - **Progression**: Forward traversal (Past → Future) for prediction
//! - **Regression**: Backward traversal (Future → Past) for forensics

use crate::{BoundingBox, NodePoint};
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// A timestamp in microseconds since epoch (or custom epoch)
pub type Timestamp = u64;

/// A time interval [start, end)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeInterval {
    /// Start time (inclusive)
    pub start: Timestamp,
    /// End time (exclusive)
    pub end: Timestamp,
}

impl TimeInterval {
    /// Create a new time interval
    pub fn new(start: Timestamp, end: Timestamp) -> Self {
        assert!(start <= end, "Interval start must be <= end");
        Self { start, end }
    }
    
    /// Create a point-in-time interval [t, t+1)
    pub fn at(t: Timestamp) -> Self {
        Self { start: t, end: t + 1 }
    }
    
    /// Check if this interval contains a timestamp
    pub fn contains(&self, t: Timestamp) -> bool {
        t >= self.start && t < self.end
    }
    
    /// Check if this interval contains another interval
    pub fn contains_interval(&self, other: &TimeInterval) -> bool {
        self.start <= other.start && self.end >= other.end
    }
    
    /// Check if this interval intersects with another
    pub fn intersects(&self, other: &TimeInterval) -> bool {
        self.start < other.end && self.end > other.start
    }
    
    /// Get the duration of this interval
    pub fn duration(&self) -> u64 {
        self.end - self.start
    }
    
    /// Get the midpoint of this interval
    pub fn midpoint(&self) -> Timestamp {
        self.start + self.duration() / 2
    }
    
    /// Subdivide into [start, mid) and [mid, end)
    pub fn subdivide(&self) -> [TimeInterval; 2] {
        let mid = self.midpoint();
        [
            TimeInterval { start: self.start, end: mid },
            TimeInterval { start: mid, end: self.end },
        ]
    }
    
    /// Create an interval representing "now" relative to a reference
    pub fn now(reference: Timestamp) -> Self {
        Self::at(reference)
    }
    
    /// Create an interval for the last N microseconds from reference
    pub fn last_micros(n: u64, reference: Timestamp) -> Self {
        Self {
            start: reference.saturating_sub(n),
            end: reference,
        }
    }
}

impl Default for TimeInterval {
    fn default() -> Self {
        Self { start: 0, end: u64::MAX }
    }
}

/// Direction for temporal traversal
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TemporalDirection {
    /// Past (t → t-1) - for regression/forensics
    Past = 0,
    /// Future (t → t+1) - for progression/prediction  
    Future = 1,
}

impl TemporalDirection {
    /// Get the opposite direction
    pub fn opposite(&self) -> Self {
        match self {
            TemporalDirection::Past => TemporalDirection::Future,
            TemporalDirection::Future => TemporalDirection::Past,
        }
    }
    
    /// Get the index for array access (0 for Past, 1 for Future)
    pub fn index(&self) -> usize {
        *self as usize
    }
    
    /// Get both directions
    pub fn both() -> [Self; 2] {
        [TemporalDirection::Past, TemporalDirection::Future]
    }
}

/// Temporal predicate for queries
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum TemporalPredicate {
    /// At exact timestamp
    At(Timestamp),
    /// During time interval
    During(TimeInterval),
    /// Before timestamp
    Before(Timestamp),
    /// After timestamp  
    After(Timestamp),
    /// Between two timestamps [start, end]
    Between(Timestamp, Timestamp),
}

impl TemporalPredicate {
    /// Check if a timestamp matches this predicate
    pub fn matches(&self, t: Timestamp) -> bool {
        match self {
            TemporalPredicate::At(ts) => *ts == t,
            TemporalPredicate::During(interval) => interval.contains(t),
            TemporalPredicate::Before(ts) => t < *ts,
            TemporalPredicate::After(ts) => t >= *ts,
            TemporalPredicate::Between(start, end) => t >= *start && t <= *end,
        }
    }
    
    /// Check if an interval matches this predicate
    pub fn matches_interval(&self, interval: &TimeInterval) -> bool {
        match self {
            TemporalPredicate::At(ts) => interval.contains(*ts),
            TemporalPredicate::During(pred_interval) => {
                pred_interval.intersects(interval)
            }
            TemporalPredicate::Before(ts) => interval.start < *ts,
            TemporalPredicate::After(ts) => interval.end > *ts,
            TemporalPredicate::Between(start, end) => {
                interval.end > *start && interval.start <= *end
            }
        }
    }
    
    /// Get the time interval that would satisfy this predicate
    pub fn to_interval(&self) -> TimeInterval {
        match self {
            TemporalPredicate::At(t) => TimeInterval::at(*t),
            TemporalPredicate::During(i) => *i,
            TemporalPredicate::Before(t) => TimeInterval { start: 0, end: *t },
            TemporalPredicate::After(t) => TimeInterval { start: *t, end: u64::MAX },
            TemporalPredicate::Between(start, end) => TimeInterval::new(*start, *end + 1),
        }
    }
}

/// A 4D bounding volume spanning space and time
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoundingVolume4D {
    /// Spatial bounds (3D)
    pub spatial: BoundingBox,
    /// Temporal bounds
    pub temporal: TimeInterval,
}

impl BoundingVolume4D {
    /// Create a new 4D bounding volume
    pub fn new(spatial: BoundingBox, temporal: TimeInterval) -> Self {
        Self { spatial, temporal }
    }
    
    /// Create a 4D volume from spatial bounds and time range
    pub fn from_bounds(min: Vec3, max: Vec3, start: Timestamp, end: Timestamp) -> Self {
        Self {
            spatial: BoundingBox::new(min, max),
            temporal: TimeInterval::new(start, end),
        }
    }
    
    /// Create an infinite temporal volume (all time)
    pub fn infinite_time(spatial: BoundingBox) -> Self {
        Self {
            spatial,
            temporal: TimeInterval::default(),
        }
    }
    
    /// Check if a 4D point is contained within this volume
    pub fn contains(&self, point: Vec3, time: Timestamp) -> bool {
        self.spatial.contains(point) && self.temporal.contains(time)
    }
    
    /// Check if this volume intersects with another
    pub fn intersects(&self, other: &BoundingVolume4D) -> bool {
        self.spatial.intersects(&other.spatial) 
            && self.temporal.intersects(&other.temporal)
    }
    
    /// Check spatial intersection only
    pub fn intersects_spatial(&self, spatial: &BoundingBox) -> bool {
        self.spatial.intersects(spatial)
    }
    
    /// Check temporal intersection only
    pub fn intersects_temporal(&self, temporal: &TimeInterval) -> bool {
        self.temporal.intersects(temporal)
    }
    
    /// Check if this volume matches a temporal predicate
    pub fn matches_temporal(&self, predicate: &TemporalPredicate) -> bool {
        predicate.matches_interval(&self.temporal)
    }
    
    /// Get the temporal midpoint
    pub fn temporal_midpoint(&self) -> Timestamp {
        self.temporal.midpoint()
    }
    
    /// Subdivide spatially into 8 octants
    pub fn subdivide_spatial(&self) -> [BoundingVolume4D; 8] {
        let spatial_octants = self.spatial.subdivide();
        std::array::from_fn(|i| BoundingVolume4D {
            spatial: spatial_octants[i],
            temporal: self.temporal,
        })
    }
    
    /// Subdivide temporally into [past, future]
    pub fn subdivide_temporal(&self) -> [BoundingVolume4D; 2] {
        let [past_time, future_time] = self.temporal.subdivide();
        [
            BoundingVolume4D {
                spatial: self.spatial,
                temporal: past_time,
            },
            BoundingVolume4D {
                spatial: self.spatial,
                temporal: future_time,
            },
        ]
    }
    
    /// Full 4D subdivision: 8 spatial × 2 temporal = 16 children
    /// Returns [spatial_octant][temporal_direction]
    pub fn subdivide_4d(&self) -> [[BoundingVolume4D; 2]; 8] {
        let spatial = self.subdivide_spatial();
        std::array::from_fn(|i| {
            let vol = BoundingVolume4D {
                spatial: spatial[i].spatial,
                temporal: self.temporal,
            };
            vol.subdivide_temporal()
        })
    }
}

/// A node point with temporal information
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TemporalNodePoint {
    /// Node ID
    pub id: u64,
    /// X coordinate
    pub x: f32,
    /// Y coordinate
    pub y: f32,
    /// Z coordinate
    pub z: f32,
    /// When this node state is valid
    pub valid_time: TimeInterval,
    /// Transaction time (when recorded in database)
    pub txn_time: Timestamp,
    /// Version number for this node's history
    pub version: u64,
}

impl TemporalNodePoint {
    /// Create a new temporal node point
    pub fn new(
        id: u64,
        x: f32,
        y: f32,
        z: f32,
        valid_time: TimeInterval,
        txn_time: Timestamp,
        version: u64,
    ) -> Self {
        Self { id, x, y, z, valid_time, txn_time, version }
    }
    
    /// Get position as Vec3
    pub fn position(&self) -> Vec3 {
        Vec3::new(self.x, self.y, self.z)
    }
    
    /// Check if valid at a specific time
    pub fn valid_at(&self, t: Timestamp) -> bool {
        self.valid_time.contains(t)
    }
    
    /// Check if this point matches a temporal predicate
    pub fn matches_temporal(&self, predicate: &TemporalPredicate) -> bool {
        // Check if valid_time intersects with predicate
        let pred_interval = predicate.to_interval();
        self.valid_time.intersects(&pred_interval)
    }
}

impl From<TemporalNodePoint> for NodePoint {
    fn from(tnp: TemporalNodePoint) -> Self {
        NodePoint {
            id: tnp.id,
            x: tnp.x,
            y: tnp.y,
            z: tnp.z,
        }
    }
}

/// Per-query instrumentation for 4D octree traversal analysis
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemporalQueryStats {
    /// Number of octree nodes visited
    pub nodes_visited: usize,
    /// Number of leaf nodes scanned
    pub leaf_nodes_scanned: usize,
    /// Number of points tested against predicates
    pub points_tested: usize,
    /// Number of points returned
    pub points_returned: usize,
    /// Number of temporal branches pruned
    pub temporal_prunes: usize,
    /// Number of spatial branches pruned
    pub spatial_prunes: usize,
}

impl TemporalQueryStats {
    /// Total number of prunes (spatial + temporal)
    pub fn total_prunes(&self) -> usize {
        self.temporal_prunes + self.spatial_prunes
    }
}

/// A node in the 4D spatiotemporal octree
#[derive(Debug, Clone)]
pub struct TemporalOctreeNode {
    /// 4D bounds (space + time)
    pub bounds: BoundingVolume4D,
    /// Depth in the octree (0 for root)
    pub depth: u32,
    /// Node points at this level
    pub points: Vec<TemporalNodePoint>,
    /// Children: 16-way split (8 spatial × 2 temporal)
    /// Organized as [spatial_octant][temporal_direction]
    pub children: Option<[[Box<TemporalOctreeNode>; 2]; 8]>,
    /// Whether this node has been subdivided
    pub is_subdivided: bool,
}

impl TemporalOctreeNode {
    /// Create a new 4D octree node
    pub fn new(bounds: BoundingVolume4D, depth: u32) -> Self {
        Self {
            bounds,
            depth,
            points: Vec::new(),
            children: None,
            is_subdivided: false,
        }
    }
    
    /// Check if this node is a leaf
    pub fn is_leaf(&self) -> bool {
        !self.is_subdivided
    }
    
    /// Get capacity for this level (increases with depth)
    pub fn capacity(&self) -> usize {
        (8 + self.depth as usize * 2).min(32)
    }
    
    /// Get maximum depth before stopping subdivision
    pub fn max_depth(&self) -> u32 {
        20 // Prevent excessive depth
    }
    
    /// Get minimum temporal granularity (don't subdivide below this)
    pub fn min_temporal_resolution(&self) -> u64 {
        1000 // 1 millisecond
    }
    
    /// Check if we should subdivide temporally
    pub fn should_subdivide_temporal(&self) -> bool {
        self.bounds.temporal.duration() > self.min_temporal_resolution()
    }
    
    /// Insert a temporal point into this node
    pub fn insert(&mut self, point: TemporalNodePoint) -> bool {
        // Check if point is within our 4D bounds
        if !self.bounds.contains(point.position(), point.valid_time.start) {
            return false;
        }
        
        if self.is_leaf() {
            // Check capacity or max depth
            if self.points.len() < self.capacity() 
                || self.depth >= self.max_depth()
                || !self.should_subdivide_temporal() {
                self.points.push(point);
                return true;
            }
            
            // Subdivide and redistribute
            self.subdivide();
            
            // Redistribute existing points
            let mut i = 0;
            while i < self.points.len() {
                let existing = self.points[i];
                if self.insert_into_children(existing) {
                    self.points.swap_remove(i);
                } else {
                    i += 1;
                }
            }
        }
        
        // Insert new point into appropriate child
        self.insert_into_children(point)
    }
    
    /// Subdivide this node into 16 children (8 spatial × 2 temporal)
    fn subdivide(&mut self) {
        let child_bounds = self.bounds.subdivide_4d();
        let child_depth = self.depth + 1;
        
        let children: [[Box<TemporalOctreeNode>; 2]; 8] = std::array::from_fn(|spatial_idx| {
            [
                Box::new(TemporalOctreeNode::new(child_bounds[spatial_idx][0], child_depth)),
                Box::new(TemporalOctreeNode::new(child_bounds[spatial_idx][1], child_depth)),
            ]
        });
        
        self.children = Some(children);
        self.is_subdivided = true;
    }
    
    /// Insert a point into the appropriate child
    fn insert_into_children(&mut self, point: TemporalNodePoint) -> bool {
        // Pre-calculate indices before borrowing children
        let point_pos = point.position();
        let spatial_idx = self.determine_spatial_octant(point_pos);
        let temporal_idx = if point.valid_time.start < self.bounds.temporal_midpoint() {
            TemporalDirection::Past.index()
        } else {
            TemporalDirection::Future.index()
        };
        
        if let Some(ref mut children) = self.children {
            return children[spatial_idx][temporal_idx].insert(point);
        }
        false
    }
    
    /// Determine which spatial octant a point belongs to
    fn determine_spatial_octant(&self, point: Vec3) -> usize {
        let center = self.bounds.spatial.center();
        let mut idx = 0usize;
        
        if point.x >= center.x { idx |= 1; }
        if point.y >= center.y { idx |= 2; }
        if point.z >= center.z { idx |= 4; }
        
        idx
    }
    
    /// 4D query: spatial bounds + temporal predicate
    pub fn query_4d(
        &self,
        spatial_bounds: &BoundingBox,
        temporal_pred: &TemporalPredicate,
        results: &mut Vec<TemporalNodePoint>,
        stats: &mut TemporalQueryStats,
    ) {
        stats.nodes_visited += 1;
        
        // Spatial rejection test
        if !self.bounds.intersects_spatial(spatial_bounds) {
            stats.spatial_prunes += 1;
            return;
        }
        
        // Temporal rejection test
        if !self.bounds.matches_temporal(temporal_pred) {
            stats.temporal_prunes += 1;
            return;
        }
        
        if self.is_leaf() {
            stats.leaf_nodes_scanned += 1;
            for point in &self.points {
                stats.points_tested += 1;
                let point_pos = point.position();
                
                // Check spatial containment
                if !spatial_bounds.contains(point_pos) {
                    continue;
                }
                
                // Check temporal predicate
                if !point.matches_temporal(temporal_pred) {
                    continue;
                }
                
                results.push(*point);
                stats.points_returned += 1;
            }
        } else {
            // Recurse into children
            if let Some(ref children) = self.children {
                for spatial_idx in 0..8 {
                    for temporal_idx in 0..2 {
                        children[spatial_idx][temporal_idx]
                            .query_4d(spatial_bounds, temporal_pred, results, stats);
                    }
                }
            }
        }
    }
    
    /// Progression query: navigate forward in time
    pub fn progression_query(
        &self,
        spatial_center: Vec3,
        spatial_radius: f32,
        start_time: Timestamp,
        steps: usize,
        results: &mut Vec<Vec<TemporalNodePoint>>,
        stats: &mut TemporalQueryStats,
    ) {
        stats.nodes_visited += 1;
        
        // Check spatial intersection
        if !self.intersects_sphere(spatial_center, spatial_radius) {
            stats.spatial_prunes += 1;
            return;
        }
        
        // Check if this node's time range is relevant
        if self.bounds.temporal.end <= start_time {
            // This node is entirely in the past of our query
            stats.temporal_prunes += 1;
            return;
        }
        
        // Collect points at this level
        let mut step_points = Vec::new();
        for point in &self.points {
            let point_pos = point.position();
            let dist_sq = (point_pos - spatial_center).length_squared();
            
            if dist_sq <= spatial_radius * spatial_radius 
                && point.valid_time.start >= start_time {
                step_points.push(*point);
            }
        }
        
        if !step_points.is_empty() {
            results.push(step_points);
        }
        
        // Recurse into future children if we have more steps
        if steps > 0 && !self.is_leaf() {
            if let Some(ref children) = self.children {
                for spatial_idx in 0..8 {
                    // Progression: navigate into Future children (index 1)
                    let child = &children[spatial_idx][TemporalDirection::Future.index()];
                    child.progression_query(
                        spatial_center, spatial_radius, 
                        start_time, steps - 1, results, stats
                    );
                }
            }
        }
    }
    
    /// Regression query: navigate backward in time
    pub fn regression_query(
        &self,
        spatial_center: Vec3,
        spatial_radius: f32,
        end_time: Timestamp,
        steps: usize,
        results: &mut Vec<Vec<TemporalNodePoint>>,
        stats: &mut TemporalQueryStats,
    ) {
        stats.nodes_visited += 1;
        
        // Check spatial intersection
        if !self.intersects_sphere(spatial_center, spatial_radius) {
            stats.spatial_prunes += 1;
            return;
        }
        
        // Check if this node's time range is relevant
        if self.bounds.temporal.start > end_time {
            // This node is entirely in the future of our query
            stats.temporal_prunes += 1;
            return;
        }
        
        // Collect points at this level
        let mut step_points = Vec::new();
        for point in &self.points {
            let point_pos = point.position();
            let dist_sq = (point_pos - spatial_center).length_squared();
            
            if dist_sq <= spatial_radius * spatial_radius 
                && point.valid_time.end <= end_time {
                step_points.push(*point);
            }
        }
        
        if !step_points.is_empty() {
            results.push(step_points);
        }
        
        // Recurse into past children if we have more steps
        if steps > 0 && !self.is_leaf() {
            if let Some(ref children) = self.children {
                for spatial_idx in 0..8 {
                    // Regression: navigate into Past children (index 0)
                    let child = &children[spatial_idx][TemporalDirection::Past.index()];
                    child.regression_query(
                        spatial_center, spatial_radius,
                        end_time, steps - 1, results, stats
                    );
                }
            }
        }
    }
    
    /// Check if this node intersects with a sphere
    fn intersects_sphere(&self, center: Vec3, radius: f32) -> bool {
        // Find closest point in bounding box to sphere center
        let closest_x = center.x.clamp(
            self.bounds.spatial.min.x, 
            self.bounds.spatial.max.x
        );
        let closest_y = center.y.clamp(
            self.bounds.spatial.min.y,
            self.bounds.spatial.max.y
        );
        let closest_z = center.z.clamp(
            self.bounds.spatial.min.z,
            self.bounds.spatial.max.z
        );
        let closest = Vec3::new(closest_x, closest_y, closest_z);
        
        let dist_sq = (closest - center).length_squared();
        dist_sq <= radius * radius
    }
    
    /// Get total point count in this subtree
    pub fn point_count(&self) -> usize {
        let mut count = self.points.len();
        if let Some(ref children) = self.children {
            for spatial_children in children.iter() {
                for child in spatial_children.iter() {
                    count += child.point_count();
                }
            }
        }
        count
    }
    
    /// Get leaf count
    pub fn leaf_count(&self) -> usize {
        if self.is_leaf() {
            1
        } else {
            let mut count = 0;
            if let Some(ref children) = self.children {
                for spatial_children in children.iter() {
                    for child in spatial_children.iter() {
                        count += child.leaf_count();
                    }
                }
            }
            count
        }
    }
    
    /// Get maximum depth of this subtree
    pub fn max_subtree_depth(&self) -> u32 {
        if self.is_leaf() {
            self.depth
        } else {
            let mut max_depth = self.depth;
            if let Some(ref children) = self.children {
                for spatial_children in children.iter() {
                    for child in spatial_children.iter() {
                        max_depth = max_depth.max(child.max_subtree_depth());
                    }
                }
            }
            max_depth
        }
    }
    
    /// Collect all points in this subtree
    pub fn collect_all_points(&self, results: &mut Vec<TemporalNodePoint>) {
        results.extend_from_slice(&self.points);
        if let Some(ref children) = self.children {
            for spatial_children in children.iter() {
                for child in spatial_children.iter() {
                    child.collect_all_points(results);
                }
            }
        }
    }
}

/// A 4D spatiotemporal octree
#[derive(Debug, Clone)]
pub struct TemporalOctree {
    /// Root node
    root: TemporalOctreeNode,
    /// Total point count
    point_count: usize,
}

impl TemporalOctree {
    /// Create a new 4D octree with given bounds
    pub fn new(bounds: BoundingVolume4D) -> Self {
        Self {
            root: TemporalOctreeNode::new(bounds, 0),
            point_count: 0,
        }
    }
    
    /// Create from a set of temporal points
    pub fn from_points(points: &[TemporalNodePoint]) -> Self {
        if points.is_empty() {
            return Self::new(BoundingVolume4D::new(
                BoundingBox::new(Vec3::ZERO, Vec3::ONE),
                TimeInterval::default(),
            ));
        }
        
        // Calculate bounds
        let mut min_pos = Vec3::new(points[0].x, points[0].y, points[0].z);
        let mut max_pos = min_pos;
        let mut min_time = points[0].valid_time.start;
        let mut max_time = points[0].valid_time.end;
        
        for p in points.iter().skip(1) {
            let pos = Vec3::new(p.x, p.y, p.z);
            min_pos = min_pos.min(pos);
            max_pos = max_pos.max(pos);
            min_time = min_time.min(p.valid_time.start);
            max_time = max_time.max(p.valid_time.end);
        }
        
        // Add padding
        let size = max_pos - min_pos;
        let padding = size * 0.1;
        let spatial = BoundingBox::new(min_pos - padding, max_pos + padding);
        let temporal = TimeInterval::new(min_time, max_time);
        
        let mut tree = Self::new(BoundingVolume4D::new(spatial, temporal));
        for &p in points {
            tree.insert(p);
        }
        tree
    }
    
    /// Insert a temporal point
    pub fn insert(&mut self, point: TemporalNodePoint) -> bool {
        if self.root.insert(point) {
            self.point_count += 1;
            true
        } else {
            false
        }
    }
    
    /// 4D query
    pub fn query_4d(
        &self,
        spatial_bounds: &BoundingBox,
        temporal_pred: &TemporalPredicate,
    ) -> (Vec<TemporalNodePoint>, TemporalQueryStats) {
        let mut results = Vec::new();
        let mut stats = TemporalQueryStats::default();
        self.root.query_4d(spatial_bounds, temporal_pred, &mut results, &mut stats);
        (results, stats)
    }
    
    /// Progression query
    pub fn progression_query(
        &self,
        spatial_center: Vec3,
        spatial_radius: f32,
        start_time: Timestamp,
        steps: usize,
    ) -> (Vec<Vec<TemporalNodePoint>>, TemporalQueryStats) {
        let mut results = Vec::new();
        let mut stats = TemporalQueryStats::default();
        self.root.progression_query(
            spatial_center, spatial_radius, start_time, steps, &mut results, &mut stats
        );
        (results, stats)
    }
    
    /// Regression query
    pub fn regression_query(
        &self,
        spatial_center: Vec3,
        spatial_radius: f32,
        end_time: Timestamp,
        steps: usize,
    ) -> (Vec<Vec<TemporalNodePoint>>, TemporalQueryStats) {
        let mut results = Vec::new();
        let mut stats = TemporalQueryStats::default();
        self.root.regression_query(
            spatial_center, spatial_radius, end_time, steps, &mut results, &mut stats
        );
        (results, stats)
    }
    
    /// Get bounds
    pub fn bounds(&self) -> &BoundingVolume4D {
        &self.root.bounds
    }
    
    /// Get point count
    pub fn len(&self) -> usize {
        self.point_count
    }
    
    /// Check if empty
    pub fn is_empty(&self) -> bool {
        self.point_count == 0
    }
    
    /// Get all points
    pub fn all_points(&self) -> Vec<TemporalNodePoint> {
        let mut results = Vec::with_capacity(self.point_count);
        self.root.collect_all_points(&mut results);
        results
    }
    
    /// Get statistics
    pub fn stats(&self) -> TemporalOctreeStats {
        TemporalOctreeStats {
            point_count: self.point_count,
            leaf_count: self.root.leaf_count(),
            max_depth: self.root.max_subtree_depth(),
        }
    }
}

/// Statistics for temporal octree
#[derive(Debug, Clone, Copy)]
pub struct TemporalOctreeStats {
    /// Total number of points in the octree
    pub point_count: usize,
    /// Total number of leaf nodes
    pub leaf_count: usize,
    /// Maximum depth of any node
    pub max_depth: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_time_interval() {
        let i = TimeInterval::new(100, 200);
        assert!(i.contains(100));
        assert!(i.contains(150));
        assert!(!i.contains(200));
        assert!(!i.contains(50));
        assert!(!i.contains(250));
        
        let [past, future] = i.subdivide();
        assert_eq!(past.start, 100);
        assert_eq!(past.end, 150);
        assert_eq!(future.start, 150);
        assert_eq!(future.end, 200);
    }
    
    #[test]
    fn test_temporal_predicate() {
        let at = TemporalPredicate::At(100);
        assert!(at.matches(100));
        assert!(!at.matches(101));
        
        let during = TemporalPredicate::During(TimeInterval::new(100, 200));
        assert!(during.matches(150));
        assert!(!during.matches(50));
        assert!(!during.matches(250));
    }
    
    #[test]
    fn test_bounding_volume_4d() {
        let vol = BoundingVolume4D::new(
            BoundingBox::new(Vec3::ZERO, Vec3::ONE),
            TimeInterval::new(0, 1000),
        );
        
        assert!(vol.contains(Vec3::new(0.5, 0.5, 0.5), 500));
        assert!(!vol.contains(Vec3::new(2.0, 0.5, 0.5), 500));
        assert!(!vol.contains(Vec3::new(0.5, 0.5, 0.5), 1500));
    }
    
    #[test]
    fn test_4d_subdivision() {
        let vol = BoundingVolume4D::new(
            BoundingBox::new(Vec3::new(-10.0, -10.0, -10.0), Vec3::new(10.0, 10.0, 10.0)),
            TimeInterval::new(0, 1000),
        );
        
        let children = vol.subdivide_4d();
        assert_eq!(children.len(), 8); // 8 spatial
        assert_eq!(children[0].len(), 2); // × 2 temporal each
        
        // Check past/future for first spatial octant
        assert_eq!(children[0][0].temporal.start, 0);
        assert_eq!(children[0][0].temporal.end, 500);
        assert_eq!(children[0][1].temporal.start, 500);
        assert_eq!(children[0][1].temporal.end, 1000);
    }
    
    #[test]
    fn test_temporal_octree_insert_and_query() {
        let mut tree = TemporalOctree::new(BoundingVolume4D::new(
            BoundingBox::new(Vec3::new(-100.0, -100.0, -100.0), Vec3::new(100.0, 100.0, 100.0)),
            TimeInterval::new(0, 10000),
        ));
        
        // Insert some temporal points
        let p1 = TemporalNodePoint::new(1, 10.0, 10.0, 10.0, TimeInterval::new(100, 200), 50, 1);
        let p2 = TemporalNodePoint::new(2, -10.0, -10.0, -10.0, TimeInterval::new(500, 600), 50, 1);
        let p3 = TemporalNodePoint::new(3, 50.0, 50.0, 50.0, TimeInterval::new(1000, 1100), 50, 1);
        
        assert!(tree.insert(p1));
        assert!(tree.insert(p2));
        assert!(tree.insert(p3));
        
        assert_eq!(tree.len(), 3);
        
        // Query all
        let (results, stats) = tree.query_4d(
            &BoundingBox::new(Vec3::new(-50.0, -50.0, -50.0), Vec3::new(50.0, 50.0, 50.0)),
            &TemporalPredicate::During(TimeInterval::new(0, 2000)),
        );
        
        assert_eq!(results.len(), 3);
        assert!(stats.nodes_visited > 0);
    }
    
    #[test]
    fn test_progression_query() {
        let mut tree = TemporalOctree::new(BoundingVolume4D::new(
            BoundingBox::new(Vec3::new(-100.0, -100.0, -100.0), Vec3::new(100.0, 100.0, 100.0)),
            TimeInterval::new(0, 10000),
        ));
        
        // Insert points at different times in the same spatial region
        for i in 0..5 {
            let t = i as u64 * 1000;
            let p = TemporalNodePoint::new(
                i as u64,
                10.0, 10.0, 10.0, // Same spatial location
                TimeInterval::new(t, t + 500),
                t,
                1
            );
            tree.insert(p);
        }
        
        // Progression query from time 0
        let (results, stats) = tree.progression_query(
            Vec3::new(10.0, 10.0, 10.0),
            5.0, // 5 unit radius
            0,
            10, // 10 steps
        );
        
        // Should find points as we progress through time
        assert!(!results.is_empty());
        assert!(stats.nodes_visited > 0);
    }
    
    #[test]
    fn test_temporal_pruning() {
        let mut tree = TemporalOctree::new(BoundingVolume4D::new(
            BoundingBox::new(Vec3::new(-100.0, -100.0, -100.0), Vec3::new(100.0, 100.0, 100.0)),
            TimeInterval::new(0, 10000),
        ));
        
        // Insert point at time 5000
        let p = TemporalNodePoint::new(1, 10.0, 10.0, 10.0, TimeInterval::new(5000, 6000), 5000, 1);
        tree.insert(p);
        
        // Query for time 0 (should not find anything)
        let (results, stats) = tree.query_4d(
            &BoundingBox::new(Vec3::new(-50.0, -50.0, -50.0), Vec3::new(50.0, 50.0, 50.0)),
            &TemporalPredicate::At(0),
        );
        
        assert!(results.is_empty());
        assert!(stats.temporal_prunes > 0 || stats.nodes_visited <= 2);
    }
}
