# 4D Spatiotemporal Octree Design Document

## Overview

Extending GeoGraphDB from 3D spatial to 4D spatiotemporal by adding a temporal dimension to the octree structure. The key innovation is treating **time as a peer to space** rather than a separate index.

## Core Design: 16-Child Octree (8 Spatial × 2 Temporal)

```
Traditional 3D Octree (8 children):
                    [Parent Node]
                          |
        +--------+--------+--------+--------+--------+--------+--------+--------+
        |        |        |        |        |        |        |        |        |
       [0]      [1]      [2]      [3]      [4]      [5]      [6]      [7]
     BFL      BFR      BBL      BBR      TFL      TFR      TBL      TBR
     (Bottom-Front-Left variants to Top-Back-Right)

GeoGraphDB 4D Octree (16 children):
                    [Parent Node]
                          |
        +--------+--------+--------+--------+--------+--------+--------+--------+
        |        |        |        |        |        |        |        |        |
     [0-P]    [0-F]    [1-P]    [1-F]    [2-P]    [2-F]   ...    [7-P]    [7-F]
     BFL      BFL      BFR      BFR      BBL      BBL             TBR      TBR
     Past    Future   Past    Future   Past    Future           Past    Future

Where: [spatial_octant][temporal_direction]
  - P = Past (t-1 to t_center)
  - F = Future (t_center to t+1)
```

## Data Structures

### 4D Bounding Volume

```rust
/// A 4D bounding volume spanning space and time
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundingVolume4D {
    /// Spatial bounds (3D)
    pub spatial: BoundingBox,
    /// Temporal bounds [start, end)
    pub temporal: TimeInterval,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeInterval {
    pub start: Timestamp,
    pub end: Timestamp,
}

pub type Timestamp = u64; // Microseconds since epoch (or custom epoch)
```

### 4D Octree Node

```rust
/// A node in the 4D spatiotemporal octree
#[derive(Debug, Clone)]
pub struct TemporalOctreeNode {
    /// 4D bounds (space + time)
    pub bounds: BoundingVolume4D,
    /// Depth in the octree (0 for root)
    pub depth: u32,
    /// Node points with timestamps at this level
    pub points: Vec<TemporalNodePoint>,
    /// Children: 16-way split (8 spatial × 2 temporal)
    /// Organized as [spatial_octant][temporal_direction]
    pub children: Option<[[Box<TemporalOctreeNode>; 2]; 8]>,
    /// Whether this node has been subdivided
    pub is_subdivided: bool,
}

/// A node point with temporal information
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TemporalNodePoint {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// When this node state is valid
    pub valid_time: TimeInterval,
    /// Transaction time (when recorded)
    pub txn_time: Timestamp,
    /// Version number for this node's history
    pub version: u64,
}
```

### Temporal Navigation

```rust
/// Direction for temporal traversal
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemporalDirection {
    Past,   // Regression: t → t-1 → t-2 ...
    Future, // Progression: t → t+1 → t+2 ...
    Both,   // Bidirectional
}

/// Temporal query predicate
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TemporalPredicate {
    /// At exact time T
    At(Timestamp),
    /// During interval [start, end)
    During(TimeInterval),
    /// Before time T
    Before(Timestamp),
    /// After time T
    After(Timestamp),
    /// Valid at time T (bitemporal)
    ValidAt {
        valid_time: Timestamp,
        txn_time: Timestamp,
    },
}
```

## Subdivision Strategy

### Spatial Subdivision (same as 3D)

```rust
impl BoundingVolume4D {
    /// Subdivide spatially into 8 octants
    pub fn subdivide_spatial(&self) -> [BoundingVolume4D; 8] {
        let spatial_octants = self.spatial.subdivide();
        std::array::from_fn(|i| BoundingVolume4D {
            spatial: spatial_octants[i],
            temporal: self.temporal, // Same temporal range for all
        })
    }
}
```

### Temporal Subdivision (NEW)

```rust
impl BoundingVolume4D {
    /// Subdivide temporally into [past, future]
    pub fn subdivide_temporal(&self) -> [BoundingVolume4D; 2] {
        let mid_time = self.temporal.start + 
            (self.temporal.end - self.temporal.start) / 2;
        
        [
            // Past: [start, mid)
            BoundingVolume4D {
                spatial: self.spatial,
                temporal: TimeInterval {
                    start: self.temporal.start,
                    end: mid_time,
                },
            },
            // Future: [mid, end)
            BoundingVolume4D {
                spatial: self.spatial,
                temporal: TimeInterval {
                    start: mid_time,
                    end: self.temporal.end,
                },
            },
        ]
    }
    
    /// Full 4D subdivision: 8 spatial × 2 temporal = 16 children
    pub fn subdivide_4d(&self) -> [[BoundingVolume4D; 2]; 8] {
        let spatial = self.subdivide_spatial();
        std::array::from_fn(|i| {
            let vol = BoundingVolume4D {
                spatial: spatial[i],
                temporal: self.temporal,
            };
            vol.subdivide_temporal()
        })
    }
}
```

## Query Operations

### 4D Spatiotemporal Query

```rust
impl TemporalOctreeNode {
    /// Query for nodes matching spatial and temporal predicates
    pub fn query_4d(
        &self,
        spatial_bounds: &BoundingBox,
        temporal_pred: TemporalPredicate,
        results: &mut Vec<TemporalNodePoint>,
    ) {
        // Quick rejection tests
        if !self.spatial_intersects(spatial_bounds) {
            return;
        }
        if !self.temporal_matches(&temporal_pred) {
            return;
        }
        
        if self.is_leaf() {
            // Check all points at this level
            for point in &self.points {
                if spatial_bounds.contains(point.position()) 
                   && temporal_pred.matches(point.valid_time) {
                    results.push(*point);
                }
            }
        } else {
            // Navigate to children
            if let Some(ref children) = self.children {
                for spatial_octant in 0..8 {
                    for temporal_dir in 0..2 {
                        let child = &children[spatial_octant][temporal_dir];
                        child.query_4d(spatial_bounds, temporal_pred, results);
                    }
                }
            }
        }
    }
}
```

### Temporal Navigation (Progression/Regression)

```rust
impl TemporalOctreeNode {
    /// Navigate forward in time from current position
    /// Used for: predictive collision avoidance, trajectory planning
    pub fn progression_query(
        &self,
        spatial_center: Vec3,
        spatial_radius: f32,
        start_time: Timestamp,
        steps: usize,
        results: &mut Vec<Vec<TemporalNodePoint>>, // Results per time step
    ) {
        // Find the temporal child containing start_time
        if let Some(ref children) = self.children {
            let temporal_idx = if start_time < self.temporal_midpoint() { 0 } else { 1 };
            
            for spatial_idx in 0..8 {
                let child = &children[spatial_idx][temporal_idx];
                if child.spatial_intersects_sphere(spatial_center, spatial_radius) {
                    // Recurse into this child's future
                    if steps > 0 {
                        child.progression_query(
                            spatial_center, spatial_radius, 
                            start_time, steps - 1, results
                        );
                    }
                }
            }
        }
        
        // Collect points at this level that match the time criteria
        let step_results: Vec<TemporalNodePoint> = self.points
            .iter()
            .filter(|p| p.valid_time.contains(start_time))
            .filter(|p| spatial_center.distance(p.position()) <= spatial_radius)
            .copied()
            .collect();
        
        if !step_results.is_empty() {
            results.push(step_results);
        }
    }
    
    /// Navigate backward in time (forensic analysis)
    /// Used for: accident reconstruction, audit trails, debugging
    pub fn regression_query(
        &self,
        spatial_center: Vec3,
        spatial_radius: f32,
        end_time: Timestamp,
        steps: usize,
        results: &mut Vec<Vec<TemporalNodePoint>>,
    ) {
        // Similar to progression but traverses [past] children
        // Implementation mirrors progression_query with temporal_idx = 0
    }
}
```

## API Design

### High-Level API

```rust
impl GeoGraph {
    /// Insert a node with temporal information
    pub fn insert_node_at_time(
        &mut self,
        x: f32,
        y: f32,
        z: f32,
        valid_time: TimeInterval,
        properties: HashMap<String, String>,
    ) -> Result<u64> {
        // Creates TemporalNodePoint with current txn_time
    }
    
    /// 4D query: Where was entity X at time T?
    pub fn where_was_at(
        &self,
        entity_id: u64,
        time: Timestamp,
    ) -> Result<Option<NodeState>> {
        // TemporalPointQuery
    }
    
    /// 4D query: What entities were in region R during interval I?
    pub fn what_happened_in_region(
        &self,
        spatial_bounds: BoundingBox,
        time_interval: TimeInterval,
    ) -> Result<Vec<TemporalEvent>> {
        // TemporalRangeQuery
    }
    
    /// Progression: Predict future states
    pub fn predict_trajectory(
        &self,
        entity_id: u64,
        steps: usize,
    ) -> Result<Vec<PredictedState>> {
        // Uses progression_query internally
    }
    
    /// Regression: Trace history backward
    pub fn trace_history(
        &self,
        entity_id: u64,
        steps: usize,
    ) -> Result<Vec<HistoricalState>> {
        // Uses regression_query internally
    }
    
    /// Bitemporal query (when did we know X?)
    pub fn when_known(
        &self,
        entity_id: u64,
        valid_time: Timestamp,
    ) -> Result<Vec<Timestamp>> {
        // Returns all transaction times when this valid state was recorded
    }
}
```

### Query Builder Pattern

```rust
pub struct SpatiotemporalQuery {
    spatial: Option<BoundingBox>,
    temporal: Option<TemporalPredicate>,
    include_versions: bool,
    direction: TemporalDirection,
}

impl SpatiotemporalQuery {
    pub fn new() -> Self { /* ... */ }
    pub fn within_region(mut self, bounds: BoundingBox) -> Self { /* ... */ }
    pub fn at_time(mut self, timestamp: Timestamp) -> Self { /* ... */ }
    pub fn during(mut self, interval: TimeInterval) -> Self { /* ... */ }
    pub fn progressing(mut self) -> Self { /* ... */ }
    pub fn regressing(mut self) -> Self { /* ... */ }
    pub fn execute(&self, graph: &GeoGraph) -> Result<Vec<TemporalNodePoint>> { /* ... */ }
}

// Usage:
let results = SpatiotemporalQuery::new()
    .within_region(drone_sensor_range)
    .during(TimeInterval::last_minute())
    .progressing()
    .execute(&graph)?;
```

## Storage Considerations

### Temporal Partitioning Strategy

```
Storage layout on disk:

/geodb_data/
  ├── nodes/
  │   ├── spatial_chunk_0/
  │   │   ├── temporal_slice_0.bin   # [t0, t1)
  │   │   ├── temporal_slice_1.bin   # [t1, t2)
  │   │   └── ...
  │   ├── spatial_chunk_1/
  │   │   └── ...
  │   └── ...
  └── temporal_index/
      └── global_time_to_chunk.bin
```

### Lazy Loading with Temporal Locality

```rust
pub struct TemporalChunkManager {
    /// Currently loaded temporal slices
    loaded_slices: RwLock<HashMap<(ChunkId, TemporalSliceId), Arc<MmapMut>>>,
    /// LRU cache for temporal slices
    cache: TemporalSliceCache,
    /// Maximum number of temporal slices to keep in memory
    max_slices: usize,
}

impl TemporalChunkManager {
    /// Load a temporal slice on-demand
    pub fn get_slice(
        &self,
        chunk: ChunkId,
        time: Timestamp,
    ) -> Result<Arc<MmapMut>> {
        let slice_id = self.time_to_slice(time);
        
        // Check cache first
        if let Some(slice) = self.loaded_slices.read().get(&(chunk, slice_id)) {
            return Ok(slice.clone());
        }
        
        // Lazy load from disk
        let path = self.slice_path(chunk, slice_id);
        let file = File::open(&path)?;
        let mmap = unsafe { MmapMut::map_mut(&file) }?;
        let arc = Arc::new(mmap);
        
        // Insert into cache
        self.loaded_slices.write().insert((chunk, slice_id), arc.clone());
        
        Ok(arc)
    }
}
```

## Use Cases

### 1. Drone Fleet Management (Predictive)

```rust
// Predict collisions 30 seconds into future
let predictions = graph
    .query_spatiotemporal()
    .within_region(fleet_operating_area)
    .progressing()
    .steps(30) // 30 seconds
    .execute()?;

// Check for trajectory intersections
for (drone_a, drone_b) in predictions.pairs() {
    if drone_a.will_collide_with(&drone_b, safety_margin) {
        alert_collision_risk(drone_a.id, drone_b.id);
    }
}
```

### 2. Accident Reconstruction (Forensic)

```rust
// Trace all vehicle positions backward from crash time
let crash_location = BoundingBox::around(crash_site, radius=100m);
let crash_time = Timestamp::from("2026-03-17T14:30:00Z");

let history = graph
    .query_spatiotemporal()
    .within_region(crash_location)
    .regressing()
    .from(crash_time)
    .steps(300) // 5 minutes prior
    .execute()?;

// Reconstruct sequence of events
let timeline = Timeline::from_results(history);
println!("Vehicle A entered intersection at {:?}", timeline.first_entry(vehicle_a));
println!("Vehicle B ran red light at {:?}", timeline.red_light_violation(vehicle_b));
```

### 3. Supply Chain Audit (Bitemporal)

```rust
// When did we know the package was delayed?
let package_history = graph.when_known(package_id, valid_time_of_delay)?;

// Get the state of the package at any point in reality or database time
let state = graph.query_bitemporal()
    .entity(package_id)
    .valid_at(shipment_date)
    .as_known_by(reporting_date)
    .execute()?;
```

## Implementation Phases

### Phase 1: Core 4D Structure
- [ ] Define `BoundingVolume4D`, `TimeInterval`, `TemporalNodePoint`
- [ ] Implement `TemporalOctreeNode` with 16 children
- [ ] Implement 4D subdivision logic
- [ ] Add basic 4D insert and query

### Phase 2: Temporal Navigation
- [ ] Implement `progression_query` (forward traversal)
- [ ] Implement `regression_query` (backward traversal)
- [ ] Add temporal predicate evaluation
- [ ] Optimize temporal pruning

### Phase 3: Storage & Persistence
- [ ] Design temporal slice storage format
- [ ] Implement `TemporalChunkManager`
- [ ] Add temporal index (time → chunk mapping)
- [ ] Integrate with lazy loading

### Phase 4: API & Use Cases
- [ ] High-level `GeoGraph` temporal API
- [ ] Query builder pattern
- [ ] Example applications (drone, AV, supply chain)
- [ ] Performance benchmarks

### Phase 5: Advanced Features
- [ ] Bitemporal queries (valid + transaction time)
- [ ] Temporal versioning strategies
- [ ] Compression for temporal sequences
- [ ] Distributed temporal queries

## Open Questions

1. **Time representation**: u64 microseconds since epoch vs. custom epoch vs. floating point?
2. **Temporal resolution**: Fixed intervals (1 second, 1 minute) vs. dynamic subdivision?
3. **Versioning strategy**: Store deltas vs. full snapshots vs. hybrid?
4. **Temporal indexing**: Separate time index or integrated into octree?
5. **Clock synchronization**: How to handle distributed temporal consistency?

---

*Document Version: 1.0*  
*Date: 2026-03-17*  
*Status: Design Complete - Ready for Implementation*
