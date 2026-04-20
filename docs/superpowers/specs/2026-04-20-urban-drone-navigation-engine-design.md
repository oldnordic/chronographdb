# Urban Drone Navigation - Navigation Engine Design (Phase 2)

**Date:** 2026-04-20
**Status:** Design Draft
**Phase:** 2 of 4 (Navigation Engine)

---

## Goal

Build a real-time navigation system that flies a drone through 3D city maps while avoiding static and dynamic obstacles, demonstrating GeoMetriDB's G3-A* pathfinding and octree spatial indexing capabilities at 20Hz update rates.

**Success Criteria:**
- Plan static paths through 3D city maps using existing G3-A* algorithm
- Navigate with dynamic obstacles (static + moving) at 20Hz (50ms budget)
- Demonstrate real-time replanning when obstacles are detected
- Provide comprehensive engineering telemetry (path length, computation time, collision checks)
- Terminal ASCII visualization (2D top-down + altitude text)

**Existing Foundation (Phase 1):**
- ✅ OSM XML parser extracts buildings from OpenStreetMap data
- ✅ Building extrusion creates 3D AABB volumes
- ✅ GeoMetriDB octree spatial indexing with <1µs query latency
- ✅ ConstrainedAStar implementation in `graph_algorithms.rs`
- ✅ PathConstraints system (altitude, AvoidRegion, AvoidPoint)
- ✅ Obstacle type with grid discretization

---

## Architecture Overview

```
┌─────────────────────────────────────────────────────────────┐
│                    CLI Entry Point                          │
│             examples/drone_navigation.rs                    │
│  Modes: --plan-static | --navigate-dynamic | --benchmark   │
└────────────────────┬────────────────────────────────────────┘
                     │
                     ▼
┌─────────────────────────────────────────────────────────────┐
│                  DroneNavigator                             │
│  - plan_path(start, goal) → Path3D                         │
│  - navigate_with_obstacles(path, obstacles) → Telemetry    │
│  - replan_around_obstacle(current_pos, goal, obstacle)      │
└────────────────────┬────────────────────────────────────────┘
                     │
        ┌────────────┼────────────┐
        ▼            ▼             ▼
   ┌─────────┐  ┌──────────┐  ┌──────────┐
   │ G3-A*   │  │Obstacle  │  │   Geo    │
   │Pathfind │  │  Manager │  │  Graph   │
   │(existing)│ │          │  │          │
   └─────────┘  └──────────┘  └──────────┘
                                    │
                                    ▼
                            Octree Spatial Queries
                            (collision detection @ 20Hz)
```

**Key Design Decisions:**

1. **DroneNavigator wraps existing G3-A*** - No reinventing the wheel, just clean abstraction layer
2. **ObstacleManager separates concerns** - Static obstacles (new buildings) vs moving (drones, vehicles)
3. **GeoGraph for spatial queries** - Octree already provides <1µs collision detection (500× faster than 20Hz requirement)
4. **20Hz = 50ms budget** - Octree queries are ~500× faster than needed, leaving ample room for pathfinding

---

## Components

### Component 1: DroneNavigator (`src/navigation/drone_navigator.rs`)

**Responsibility:** High-level navigation orchestration

**Interface:**
```rust
pub struct DroneNavigator<'a> {
    db: &'a mut GeoGraph,
    astar: ConstrainedAStar,
    current_path: Option<Path3D>,
    metrics: NavigationMetrics,
}

impl<'a> DroneNavigator<'a> {
    pub fn new(db: &'a mut GeoGraph) -> Self;

    // Static path planning (uses existing ConstrainedAStar::find_path)
    pub fn plan_path(&mut self, start: Vec3, goal: Vec3) -> Result<Path3D>;

    // Navigate with dynamic obstacles (20Hz loop)
    pub fn navigate_with_obstacles(
        &mut self,
        path: &Path3D,
        obstacles: &ObstacleManager
    ) -> Result<NavigationResult>;

    // Replan around new obstacle (re-runs A* with obstacle constraint)
    pub fn replan_around_obstacle(
        &mut self,
        current_pos: Vec3,
        goal: Vec3,
        obstacle: &Obstacle
    ) -> Result<Path3D>;

    // Load buildings from GeoGraph and convert to Obstacle set
    fn load_buildings_as_obstacles(&self) -> Result<HashSet<Obstacle>>;
}
```

**Key Methods:**
- `plan_path()` - Calls existing `ConstrainedAStar::find_path()` once, returns static path
- `navigate_with_obstacles()` - 20Hz loop: check collisions via octree, replan if needed
- `replan_around_obstacle()` - Re-runs `ConstrainedAStar::find_path()` with obstacle as `PathConstraint::AvoidRegion`

---

### Component 2: ObstacleManager (`src/navigation/obstacle.rs`)

**Responsibility:** Track and query dynamic obstacles

**Types:**
```rust
pub enum ObstacleType {
    StaticBuilding(AABB),           // New building that appeared
    MovingObject {                   // Drone/vehicle in motion
        position: Vec3,
        velocity: Vec3,
        radius: f32,
    },
}

pub struct Obstacle {
    pub id: u64,
    pub obstacle_type: ObstacleType,
}

pub struct ObstacleManager {
    obstacles: Vec<Obstacle>,
}

impl ObstacleManager {
    pub fn new() -> Self;
    pub fn add_obstacle(&mut self, obstacle: Obstacle);
    pub fn remove_obstacle(&mut self, id: u64);
    pub fn update_moving_obstacles(&mut self, dt: f32);  // Advance positions

    // Query: which obstacles collide with this AABB?
    pub fn query_collisions(&self, aabb: AABB) -> Vec<&Obstacle>;

    // Convert ObstacleManager to HashSet<Obstacle> for ConstrainedAStar
    pub fn to_obstacle_set(&self) -> HashSet<Obstacle>;
}
```

**Key Features:**
- Separates static obstacles (buildings) from moving obstacles (vehicles, drones)
- `update_moving_obstacles(dt)` advances positions based on velocity
- `query_collisions()` returns obstacles intersecting an AABB (for collision detection)

---

### Component 3: Path3D (`src/navigation/path.rs`)

**Responsibility:** Represent 3D paths with waypoints

**Types:**
```rust
pub struct Waypoint {
    pub position: Vec3,
    pub altitude: f32,           // Explicit (for visualization)
    pub index: usize,
}

pub struct Path3D {
    pub waypoints: Vec<Waypoint>,
    pub total_length: f32,
    pub estimated_time: f32,     // seconds @ 10 m/s drone speed
}

impl Path3D {
    // Convert from existing ConstrainedPath
    pub fn from_constrained_path(path: ConstrainedPath) -> Self;

    pub fn get_waypoint(&self, index: usize) -> Option<&Waypoint>;
    pub fn length(&self) -> f32;

    // Validate path doesn't intersect buildings
    pub fn validate(&self, buildings: &[Building3D]) -> Result<bool>;
}
```

---

### Component 4: NavigationMetrics (`src/navigation/metrics.rs`)

**Responsibility:** Engineering telemetry

**Types:**
```rust
pub struct NavigationMetrics {
    pub pathfinding_time_ms: f32,       // G3-A* computation time
    pub collision_checks_per_second: u32,
    pub replan_count: usize,
    pub path_length_meters: f32,
    pub avg_loop_time_ms: f32,           // 20Hz loop average
    pub max_loop_time_ms: f32,
}

pub struct NavigationResult {
    pub success: bool,
    pub final_position: Vec3,
    pub metrics: NavigationMetrics,
    pub collision_events: Vec<CollisionEvent>,
}

pub struct CollisionEvent {
    pub timestamp_ms: u64,
    pub position: Vec3,
    pub obstacle_id: u64,
    pub replan_successful: bool,
}
```

---

## Data Flow

### Static Path Planning Mode

```
CLI: --plan-static --start "0,0,10" --goal "100,100,30"
    │
    ▼
DroneNavigator::plan_path(start, goal)
    │
    ├─► Load buildings from GeoGraph (AABBs)
    │
    ├─► Convert building AABBs → Obstacle set
    │   (Building3D.aabb → HashSet<Obstacle>)
    │   For each building:
    │     For x in (min.x)..=(max.x):
    │       For y in (min.y)..=(max.y):
    │         For z in (min.z)..=(max.z):
    │           obstacles.insert(Obstacle {x, y, z})
    │
    ├─► Create PathConstraints
    │   - MinAltitude(5.0)    // Stay above 5m
    │   - MaxAltitude(120.0)  // Stay below 120m (FAA limit)
    │
    ├─► Call ConstrainedAStar::find_path(start, goal, constraints, obstacles)
    │   - Returns ConstrainedPath with waypoints
    │
    ├─► Convert ConstrainedPath → Path3D
    │   Path3D {
    │       waypoints: constrained_path.waypoints
    │           .into_iter()
    │           .enumerate()
    │           .map(|(i, pos)| Waypoint {
    │               position: pos,
    │               altitude: pos.z,
    │               index: i,
    │           })
    │           .collect(),
    │       total_length: constrained_path.total_length,
    │       estimated_time: (constrained_path.estimated_duration_ms as f32) / 1000.0,
    │   }
    │
    └─► Visualize: ASCII top-down + altitude text
```

### Dynamic Navigation Mode (20Hz)

```
CLI: --navigate-dynamic --start "0,0,10" --goal "100,100,30"
    │
    ▼
DroneNavigator::navigate_with_obstacles()
    │
    ├─► Initial: plan_path() → get static path
    │
    └─► 20Hz Loop (50ms budget per iteration):
        │
        ├─► Update obstacle positions (if moving)
        │   ObstacleManager::update_moving_obstacles(dt = 0.05s)
        │
        ├─► Check collisions:
        │   - Get current waypoint position
        │   - GeoGraph::query_spatial_radius(position, 10m)
        │   - Check if any returned nodes = buildings
        │   - If collision: trigger replan
        │
        ├─► If collision detected:
        │   - Call replan_around_obstacle()
        │   - Add obstacle as PathConstraint::AvoidRegion { min, max }
        │   - Re-run ConstrainedAStar::find_path()
        │   - Update metrics (replan_count++)
        │
        ├─► Move drone along path:
        │   - Advance to next waypoint
        │   - Record position
        │
        ├─► Collect metrics:
        │   - Loop time (ms)
        │   - Collision checks
        │   - Path length
        │
        └─► Every 10 iterations (0.5s): print telemetry
            "Status: Flying at (x,y,z), alt=50m, 120 checks/sec"
```

---

## Error Handling

### Error Types

```rust
pub enum NavigationError {
    /// No path found (A* failed)
    NoPathFound {
        start: Vec3,
        goal: Vec3,
        reason: String,
    },

    /// Invalid start/goal position
    InvalidPosition {
        position: Vec3,
        reason: String,  // "Inside building", "Below ground", etc.
    },

    /// Collision detected during navigation
    CollisionDetected {
        position: Vec3,
        obstacle_id: u64,
    },

    /// Cannot replan (all paths blocked)
    ReplanFailed {
        current_pos: Vec3,
        goal: Vec3,
        obstacle_count: usize,
    },

    /// GeoGraph query failed
    DatabaseError(anyhow::Error),

    /// Timing constraint violated (20Hz loop too slow)
    RealtimeViolation {
        loop_time_ms: f32,
        budget_ms: f32,
    },
}
```

### Error Handling Strategy

**1. Path Planning Errors (Fail Fast):**
```rust
pub fn plan_path(&mut self, start: Vec3, goal: Vec3) -> Result<Path3D> {
    // Validate positions first
    if !self.validate_position(start)? {
        return Err(NavigationError::InvalidPosition { ... });
    }

    // Call A* (may fail)
    let constrained_path = self.astar.find_path(...);
    if !constrained_path.is_valid {
        return Err(NavigationError::NoPathFound { ... });
    }

    Ok(Path3D::from_constrained_path(constrained_path))
}
```

**2. Navigation Errors (Recoverable):**
```rust
pub fn navigate_with_obstacles(...) -> Result<NavigationResult> {
    for iteration in 0..max_iterations {
        let loop_start = Instant::now();

        // Check collisions
        if let Some(collision) = self.check_collision()? {
            // Try to replan
            match self.replan_around_obstacle(...current_pos..., collision) {
                Ok(new_path) => {
                    self.metrics.replan_count += 1;
                    self.current_path = Some(new_path);
                }
                Err(NavigationError::ReplanFailed { .. }) => {
                    // Cannot continue, return partial result
                    return Ok(NavigationResult {
                        success: false,
                        final_position: self.current_position,
                        metrics: self.metrics.clone(),
                        reason: "All paths blocked, emergency landing".to_string(),
                    });
                }
                Err(e) => return Err(e),  // Propagate other errors
            }
        }

        // Check 20Hz timing constraint
        let loop_time = loop_start.elapsed().as_secs_f64() * 1000.0;
        if loop_time > 50.0 {  // 50ms budget
            eprintln!("WARNING: 20Hz violation! Loop took {:.2}ms", loop_time);
            self.metrics.max_loop_time_ms = loop_time as f32;
            // Continue anyway (degraded mode)
        }
    }
}
```

**3. Database Errors (Propagate):**
```rust
fn check_collision(&self, position: Vec3) -> Result<Option<Collision>> {
    let nearby_nodes = self.db.query()
        .spatial_radius([position.x, position.y, position.z], 10.0)
        .execute()
        .map_err(|e| NavigationError::DatabaseError(e))?;

    // Check if any nearby nodes are buildings
    for node in nearby_nodes {
        if self.is_building(node)? {
            return Ok(Some(Collision { ... }));
        }
    }
    Ok(None)
}
```

### Error Recovery Strategies

| Error Type | Recovery Strategy | User Action |
|------------|------------------|-------------|
| NoPathFound (initial) | Fail fast | Check start/goal positions |
| CollisionDetected | Automatic replan | None (automatic) |
| ReplanFailed | Emergency landing | Manual intervention |
| RealtimeViolation | Degrade mode | Reduce obstacle check frequency |
| DatabaseError | Abort | Check database health |

---

## Testing Strategy

### Unit Tests (`src/navigation/` module tests)

**1. DroneNavigator Tests:**
```rust
#[test]
fn test_plan_path_simple() {
    // Open database with 2 buildings
    // Plan path from (0,0,10) to (100,100,30)
    // Assert: Path found, length > 0, all waypoints above buildings
}

#[test]
fn test_plan_path_impossible() {
    // Create "wall" of buildings blocking path
    // Plan path from one side to other
    // Assert: Returns NoPathFound error
}

#[test]
fn test_replan_around_obstacle() {
    // Plan initial path
    // Add obstacle in path
    // Replan
    // Assert: New path avoids obstacle, replan_count = 1
}
```

**2. ObstacleManager Tests:**
```rust
#[test]
fn test_add_remove_obstacle() {
    // Add static obstacle
    // Assert: Query returns it
    // Remove obstacle
    // Assert: Query returns empty
}

#[test]
fn test_update_moving_obstacle() {
    // Add moving obstacle at (0,0,0) with velocity (1,0,0)
    // Update 10 times (dt = 0.1s)
    // Assert: Final position ≈ (1.0, 0, 0)
}

#[test]
fn test_query_collisions() {
    // Add 3 obstacles
    // Query AABB that intersects 2 of them
    // Assert: Returns 2 obstacles
}
```

**3. Path3D Tests:**
```rust
#[test]
fn test_path_from_constrained_path() {
    // Create ConstrainedPath with 3 waypoints
    // Convert to Path3D
    // Assert: 3 waypoints, altitudes match, length correct
}

#[test]
fn test_get_waypoint_bounds() {
    // Test get_waypoint(0), get_waypoint(999)
    // Assert: Some(waypoint) for valid, None for invalid
}
```

---

### Integration Tests (`tests/drone_navigation_tests.rs`)

**1. End-to-End Static Planning:**
```rust
#[test]
fn test_full_static_planning_pipeline() {
    // 1. Load city (4x4 synthetic grid)
    // 2. Plan path from (0,0,10) to (100,100,30)
    // 3. Validate: Path doesn't intersect buildings
    // 4. Validate: All waypoints within altitude bounds
    // 5. Visualize: ASCII map (to stdout)
}
```

**2. Dynamic Navigation with Static Obstacle:**
```rust
#[test]
fn test_dynamic_navigation_static_obstacle() {
    // 1. Plan initial path
    // 2. Simulate navigation for 5 seconds
    // 3. At t=2s, add static obstacle in path
    // 4. Assert: Replan triggered, new path avoids obstacle
    // 5. Assert: Drone reaches goal
}
```

**3. Dynamic Navigation with Moving Obstacle:**
```rust
#[test]
fn test_dynamic_navigation_moving_obstacle() {
    // 1. Plan initial path
    // 2. Add moving obstacle crossing path
    // 3. Simulate 10 seconds @ 20Hz
    // 4. Assert: Collision detected, replan occurs
    // 5. Assert: Drone reaches goal, no collisions
}
```

---

### Performance Tests (`tests/pathfinding_benchmarks.rs`)

**1. 20Hz Validation:**
```rust
#[test]
fn test_20hz_collision_detection() {
    // Setup: City with 100 buildings
    // Run 100 iterations of collision checking
    // Measure: Average loop time
    // Assert: < 50ms (20Hz requirement)
    // Assert: > 95% of iterations < 50ms
}

#[test]
fn test_pathfinding_performance() {
    // Setup: City with 100 buildings
    // Plan 10 random paths
    // Measure: Average pathfinding time
    // Assert: < 100ms per path
}
```

**2. Scalability Tests:**
```rust
#[test]
fn test_collision_checking_scaling() {
    // Test with 10, 100, 1000 buildings
    // Measure collision check time
    // Assert: Sub-linear scaling (octree provides this)
}
```

---

## CLI Interface

### CLI Structure (`examples/drone_navigation.rs`)

```rust
#[derive(Debug, Clone)]
enum Mode {
    PlanStatic,           // Static path planning only
    NavigateDynamic,      // Full navigation with dynamic obstacles
    Benchmark,            // Performance testing
}

#[derive(Debug, Clone)]
struct Config {
    mode: Mode,
    start_pos: Vec3,
    goal_pos: Vec3,
    obstacles: ObstacleConfig,
    area: AreaType,        // synthetic, real, campus (from Phase 1)
    osm_file: Option<String>,
    synthetic_config: GridConfig,
    visualization: VisualizationConfig,
}
```

### CLI Arguments

| Argument | Type | Required | Default | Description |
|----------|------|----------|---------|-------------|
| `--mode` | plan-static, navigate-dynamic, benchmark | Yes | - | Navigation mode |
| `--start` | "x,y,z" | Yes | - | Start position (meters) |
| `--goal` | "x,y,z" | Yes | - | Goal position (meters) |
| `--obstacles` | "static:x,y,z;moving:x,y,z,alt" | No | None | Obstacle definitions |
| `--area` | synthetic, real, campus | No | synthetic | Data source |
| `--blocks` | N | No | 4 | Synthetic grid size |
| `--osm-file` | path | Conditional | - | Required if area=real |
| `--no-visualization` | flag | No | false | Disable ASCII output |
| `--telemetry-interval` | seconds | No | 1.0 | Print telemetry every N seconds |

### Output Format

**Static Planning Mode:**
```
╔════════════════════════════════════════════════════════════╗
║              Drone Navigation - Path Planning               ║
╠════════════════════════════════════════════════════════════╣
║  Mode: Static Planning                                      ║
║  Start: (0.0, 0.0, 10.0)                                    ║
║  Goal: (100.0, 100.0, 30.0)                                 ║
║  Area: 4×4 synthetic grid                                   ║
╚════════════════════════════════════════════════════════════╝

📍 Loading buildings...
   ✅ Loaded 16 buildings

🔮 Planning path...
   ✅ Path found in 2.3ms
   Waypoints: 7
   Length: 156.3m
   Estimated time: 15.6s @ 10 m/s

📊 Path Validation:
   ✅ No collisions with buildings
   ✅ All waypoints within altitude bounds [5m, 120m]
   ✅ Path is optimal (A* heuristic)

🗺️  Top-Down View (Altitude in meters):
   100│    ·→·→·→·→G (30)
     90│    ↗       │
     80│  ↗         │
     70│·            ·
     ...
   0│S (10)         ·
      └───────────────────────X→
   Legend: S=Start, G=Goal, →=Waypoint, altitude in parentheses
```

**Dynamic Navigation Mode:**
```
╔════════════════════════════════════════════════════════════╗
║            Drone Navigation - Dynamic Mode                  ║
╠════════════════════════════════════════════════════════════╣
║  Mode: Navigate with Dynamic Obstacles                     ║
║  Start: (0.0, 0.0, 10.0)                                    ║
║  Goal: (100.0, 100.0, 30.0)                                ║
╚════════════════════════════════════════════════════════════╝

📍 Loading buildings... ✅ 16 buildings
🔮 Planning initial path... ✅ 7 waypoints, 156.3m
⚠️  Obstacles: 1 static, 1 moving

🚀 Starting navigation (20Hz)...

[00:00] Status: FLYING | Pos: (0.0, 0.0, 10.0m) | Alt: 10m | Checks: 20/s
[01:00] Status: FLYING | Pos: (25.3, 20.1, 15.2m) | Alt: 15m | Checks: 19/s
[02:00] Status: FLYING | Pos: (45.8, 38.2, 18.7m) | Alt: 19m | Checks: 20/s
[03:00] ⚠️  COLLISION DETECTED at (50.0, 50.0, 20.0m)
        Replanning path... ✅ New path: 9 waypoints, +23.1m
[04:00] Status: FLYING | Pos: (65.2, 62.1, 24.3m) | Alt: 24m | Checks: 20/s
[05:00] Status: FLYING | Pos: (82.1, 79.8, 27.5m) | Alt: 28m | Checks: 20/s
[06:00] ⚠️  MOVING OBACLE CROSSED PATH at (85.0, 85.0, 28.0m)
        Replanning path... ✅ New path: 11 waypoints, +15.7m
[07:00] Status: FLYING | Pos: (92.3, 94.1, 29.5m) | Alt: 30m | Checks: 20/s
[08:00] ✅ GOAL REACHED at (100.0, 100.0, 30.0m)

╔════════════════════════════════════════════════════════════╗
║                  NAVIGATION COMPLETE                        ║
╠════════════════════════════════════════════════════════════╣
║  Success: true                                              ║
║  Total time: 8.0s                                          ║
║  Path length: 195.1m (final)                              ║
║  Replans: 2                                                ║
║  Avg loop time: 2.3ms (20Hz budget: 50ms)                ║
║  Max loop time: 8.1ms                                     ║
║  Collision checks: 160 (avg 20/s)                         ║
╚════════════════════════════════════════════════════════════╝
```

**Benchmark Mode:**
```
╔════════════════════════════════════════════════════════════╗
║              Navigation Performance Benchmarks              ║
╠════════════════════════════════════════════════════════════╣
║  Iterations: 1000                                          ║
║  Buildings: 16 (4×4 grid)                                 ║
╚════════════════════════════════════════════════════════════╝

🔬 Running benchmarks...

Path Planning (static):
  Min: 1.8ms
  Max: 5.2ms
  Avg: 2.3ms
  P95: 3.1ms
  P99: 4.1ms
  ✅ All < 100ms threshold

Collision Detection (20Hz):
  Min: 0.8ms
  Max: 8.1ms
  Avg: 2.3ms
  P95: 3.5ms
  P99: 5.2ms
  ✅ 99.8% < 50ms (20Hz budget)

Dynamic Navigation (with replanning):
  Replan success rate: 98.5%
  Avg replans per navigation: 1.2
  Avg time to replan: 3.1ms
  ✅ Meets real-time requirements
```

---

## File Structure

```
src/navigation/
├── mod.rs                    # Module exports
├── drone_navigator.rs        # Main navigator abstraction
├── obstacle.rs               # Obstacle types and manager
├── path.rs                   # Path3D, waypoints, trajectory
└── metrics.rs                # NavigationMetrics, telemetry

examples/
└── drone_navigation.rs       # CLI entry point (new)

tests/
├── drone_navigation_tests.rs # Integration tests
└── pathfinding_benchmarks.rs # 20Hz performance validation
```

---

## Dependencies

**No new dependencies required** - Uses existing:

- `anyhow` - Error handling
- `glam` - Vec3 math (already in Phase 1)
- `graph_algorithms` - Existing ConstrainedAStar
- `GeoGraph` - Database and spatial queries
- Phase 1 modules: `buildings`, `coord`, `synthetic`, `osm_import`, `validate`

---

## Open Questions

**None** - All design decisions are explicit and grounded in existing code.

---

## Next Steps

Once this design is approved:

1. **Create implementation plan** - Break down into bite-sized tasks with TDD steps
2. **Execute plan** - Use subagent-driven development workflow
3. **Integration testing** - Validate end-to-end navigation scenarios
4. **Benchmarking** - Verify 20Hz real-time performance
5. **Demo polish** - ASCII visualization and telemetry output
