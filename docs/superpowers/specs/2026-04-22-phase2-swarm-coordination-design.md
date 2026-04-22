# Phase 2: Swarm Coordination for 4D Spatial Database

**Status:** Design Complete - Pending Review
**Last Updated:** 2026-04-22
**Duration:** 4-5 weeks
**Scope:** 3-5 drones, formation flying + collaborative mapping

---

## Executive Summary

Phase 2 implements swarm coordination for autonomous space drones, transforming the swarm into a **living 4D spatial database**. Drones collectively build and maintain a spatiotemporal graph of the asteroid environment, enabling queries like "show me this region 2 hours ago" and "how has this area changed?"

### Vision

The swarm isn't just using GeoMetriDB - the swarm **IS** GeoMetriDB. Each drone is a database node storing, indexing, and querying a 4D graph (x, y, z, time). With 50-100 drones, this becomes a horizontally scalable, distributed spatial database for asteroid mining operations.

### Key Innovations

1. **4D Spatiotemporal Indexing** - Every landmark is timestamped and versioned (x, y, z, time)
2. **Gossip as Database Replication** - Peer-to-peer data sharing = distributed database sync
3. **Formation = Data Locality** - Drones fly in formation to stay near data they need
4. **Swarm-Centric Error Recovery** - Every error triggers peer collaboration for intelligent recovery
5. **Temporal Change Detection** - Query environment evolution (mining progress, erosion, etc.)

### Scope

**In Scope:**
- 3-5 drone swarm (proof of concept)
- Formation flying (hybrid static/dynamic with potential fields)
- Collaborative mapping (gossip consensus, conflict resolution)
- 4D spatiotemporal queries (temporal diffs, evolution tracking)
- Intelligent error handling (peer collaboration, fallback cascades)
- Multi-drone simulation testing

**Out of Scope (Phase 3):**
- Task distribution (mining, transport, scouting)
- Mission orchestration (complex multi-stage missions)
- Swarm sizes >10 drones
- Autonomous task allocation
- Human swarm oversight interface

---

## Table of Contents

1. [Architecture Overview](#1-architecture-overview)
2. [Component Design](#2-component-design)
3. [Data Flow & Error Handling](#3-data-flow--error-handling)
4. [Testing Strategy](#4-testing-strategy)
5. [Performance Requirements](#5-performance-requirements)
6. [Implementation Roadmap](#6-implementation-roadmap)

---

## 1. Architecture Overview

### 1.1 System Architecture

```
┌─────────────────────────────────────────────────────────────────┐
│                    Swarm Coordination Layer                     │
│  (New crate: geographdb_swarm)                                  │
│                                                                  │
│  ┌────────────────┐  ┌─────────────────┐  ┌─────────────────┐  │
│  │ swarm_topology │  │formation_control│  │ collaborative   │  │
│  │  (P2P mesh)    │  │  (potential     │  │   mapping       │  │
│  │                │  │   fields)       │  │  (gossip DB     │  │
│  │ - Peer disc.   │  │                 │  │   replication)  │  │
│  │ - Heartbeats   │  │ - Formation     │  │                 │  │
│  │ - Link quality │  │   patterns      │  │ - Gossip proto  │  │
│  │                │  │ - Collision     │  │ - Landmark      │  │
│  │                │  │   avoidance     │  │   fusion        │  │
│  └────────┬───────┘  └────────┬────────┘  └────────┬────────┘  │
│           │                   │                     │           │
│           └───────────────────┼─────────────────────┘           │
│                               │                                 │
│                  ┌────────────▼─────────────┐                    │
│                  │  spatiotemporal (4D)     │ ⭐ INNOVATION    │
│                  │  - TemporalOctree        │                   │
│                  │  - Change detection      │                   │
│                  │  - Temporal queries      │                   │
│                  │  - Versioning            │                   │
│                  └────────────┬─────────────┘                    │
└───────────────────────────────┼─────────────────────────────────┘
                                │
┌───────────────────────────────▼─────────────────────────────────┐
│                    Phase 1 Navigation Layer                     │
│  (Reuse existing components)                                     │
│                                                                  │
│  • GPS-denied localization (visual, dead reckoning)             │
│  • Path planning (uncertainty-aware)                             │
│  • EKF2 covariance interface                                     │
│  • Shared memory (PX4 integration)                               │
└─────────────────────────────────────────────────────────────────┘
```

### 1.2 Key Design Principles

1. **4D-First:** All data is spatiotemporal (x, y, z, time). The database doesn't just store "where" - it stores "when" too.

2. **Swarm as Database:** Each drone stores a shard of the 4D graph based on spatial proximity. Drones gossip to replicate data.

3. **Formation = Data Locality:** Drones fly in formation not just for coordination, but to stay near drones whose data they need to query.

4. **Eventual Consistency:** Gossip protocol ensures all drones eventually converge on the same 4D graph state.

5. **Horizontal Scalability:** Architecture designed to scale from 3 drones → 100 drones by adding more database nodes.

### 1.3 Data Flow Example

```
1. Drone A captures visual landmarks at (100, 200, 50) at T=12345
   ↓
2. Drone A localizes position using Phase 1 visual localizer
   ↓
3. CollaborativeMapper::observe_landmark() inserts into 4D octree
   ↓
4. Landmark buffered for gossip (pending_updates)
   ↓
5. FormationController computes setpoint (data locality forces applied)
   ↓
6. Path planner routes to setpoint (avoiding obstacles)
   ↓
7. PX4 executes flight (via shared memory)
   ↓
8. Gossip round: Drone A sends update to peers B, C, D
   ↓
9. Peers merge update into their 4D octrees (conflict resolution)
   ↓
10. All drones now have consistent view of landmark at T=12345
    ↓
11. Future query: "Show me region X from 2 hours ago"
    → SpatiotemporalOctree::query_at_time(region, T=old)
```

---

## 2. Component Design

### 2.1 Module: `swarm_topology` (P2P Mesh Management)

**Purpose:** Manage peer-to-peer network topology for 3-5 drones, scalable to 100.

**Key Types:**

```rust
pub struct SwarmTopology {
    mesh: P2PMesh,
    local_id: DroneId,
    peers: BTreeMap<DroneId, PeerState>,
    link_quality: BTreeMap<(DroneId, DroneId), LinkQuality>,
}

pub enum PeerStatus {
    Active,
    Degraded,
    Offline,
}

pub struct P2PMesh {
    transport: Box<dyn Transport>,
    router: MeshRouter,
    heartbeat_interval: Duration,
}
```

**Key Methods:**
- `discover_peers()` - Find all drones in range
- `send_to()` - Send message to specific peer (direct or multi-hop)
- `broadcast()` - Send to all peers
- `update_heartbeat_interval()` - Adaptive based on link quality
- `mesh_state()` - Get topology for formation control

**Error Handling:**
- Peer timeout → Remove from mesh, trigger formation reconfiguration
- Send failure → Retry with exponential backoff
- Mesh partition → Enter safe mode (maintain position)

**Lines of Code:** ~400

---

### 2.2 Module: `formation_control` (Potential Fields)

**Purpose:** Maintain formation patterns using virtual spring-mass system, optimizing for data locality.

**Key Types:**

```rust
pub struct FormationController {
    pattern: FormationPattern,
    springs: Vec<SpringConstraint>,
    repulsion: Vec<RepulsionField>,
    data_locality_aware: bool,
}

pub enum FormationPattern {
    VFormation { spacing: f32, angle: f32 },
    Grid { spacing: f32, rows: usize, cols: usize },
    Sphere { radius: f32, drone_count: usize },
    Adaptive { min_spacing: f32, max_spacing: f32 },
    Elastic { stiffness: f32, damping: f32 },
}

pub struct SpringConstraint {
    drone_a: DroneId,
    drone_b: DroneId,
    rest_length: f32,
    stiffness: f32,
    damping: f32,
}
```

**Key Methods:**
- `compute_setpoint()` - Calculate desired position for drone
- `switch_formation()` - Change formation (smooth transition)
- `reconfigure()` - Handle drone joining/leaving

**Forces Calculation:**
1. Spring forces (maintain formation)
2. Repulsion forces (collision avoidance)
3. Data locality forces (attract to peers with needed data) ⭐

**Integration with Phase 1:**
- Formation setpoints fed to Phase 1 path planner
- Collision avoidance uses Phase 1 uncertainty margins

**Lines of Code:** ~500

---

### 2.3 Module: `collaborative_mapping` (Gossip Protocol + 4D Database)

**Purpose:** Fuse landmark observations from multiple drones into unified 4D spatiotemporal graph.

**Key Types:**

```rust
pub struct CollaborativeMapper {
    gossip: GossipProtocol,
    octree: SpatiotemporalOctree,
    resolver: ConflictResolver,
    query_router: QueryRouter,
}

pub struct GossipProtocol {
    local_shard: OctreeRegion,
    peer_shards: BTreeMap<DroneId, OctreeRegion>,
    gossip_interval: Duration,
    pending_updates: Vec<LandmarkUpdate>,
}

pub struct LandmarkUpdate {
    id: LandmarkId,
    observation: LandmarkObservation,
    timestamp: Timestamp,
    confidence: f32,
    source: DroneId,
    vector_clock: VectorClock,
}
```

**Key Methods:**
- `observe_landmark()` - Local drone observes landmark
- `gossip_round()` - Exchange updates with peers (database replication!)
- `merge_update()` - Merge peer update with conflict resolution

**Gossip as Database Replication:**
- Not just "sharing landmarks" - **replicating the database**
- Each drone maintains a shard of the 4D graph
- Changes propagate through gossip = **eventual consistency**
- Weighted average = **data fusion** from multiple sensors

**Lines of Code:** ~600

---

### 2.4 Module: `spatiotemporal` (4D Database Core) ⭐

**Purpose:** Core 4D spatiotemporal indexing engine - foundation for distributed queries and scaling.

**Key Types:**

```rust
pub struct SpatiotemporalOctree {
    spatial: Octree<Landmark>,
    temporal: BTreeMap<Timestamp, OctreeVersion>,
    current_time: Timestamp,
}

pub struct OctreeVersion {
    snapshot: Octree<Landmark>,
    delta: VersionDelta,
    vector_clock: VectorClock,
}

pub struct ChangeDetector {
    changes: BTreeMap<Timestamp, RegionChange>,
}
```

**Key Methods:**

**4D Insertion:**
```rust
pub fn insert_4d(&mut self, pos: Vec3, landmark: Landmark, time: Timestamp) {
    let new_version = self.spatial.clone();
    new_version.insert(pos, landmark);
    
    self.temporal.insert(time, OctreeVersion {
        snapshot: new_version,
        delta: VersionDelta::Insert(pos, landmark),
        vector_clock: VectorClock::new(),
    });
}
```

**Temporal Query:**
```rust
pub fn query_at_time(&self, pos: Vec3, time: Timestamp, radius: f32) -> Vec<Landmark> {
    let version = self.temporal
        .range(..=time)
        .next_back()
        .map(|(_, v)| v)
        .unwrap_or(self.spatial.root());
    
    version.snapshot.query_radius(pos, radius)
}
```

**Temporal Diff:**
```rust
pub fn temporal_diff(&self, region: AABB, t1: Timestamp, t2: Timestamp) -> TemporalDiff {
    let v1 = self.get_version_at(t1);
    let v2 = self.get_version_at(t2);
    
    TemporalDiff {
        added: v2.snapshot.in_region(region) - v1.snapshot.in_region(region),
        removed: v1.snapshot.in_region(region) - v2.snapshot.in_region(region),
        modified: /* ... */,
    }
}
```

**Landmark Evolution:**
```rust
pub fn landmark_history(&self, landmark_id: LandmarkId) -> Vec<LandmarkObservation> {
    self.temporal.values()
        .filter_map(|version| version.snapshot.get_landmark(landmark_id))
        .collect()
}
```

**Lines of Code:** ~700 (YOUR CORE INNOVATION!)

---

### 2.5 Module Summary

| Module | Lines | Innovation | Phase 3 Ready |
|--------|-------|------------|---------------|
| `swarm_topology` | ~400 | P2P mesh with adaptive heartbeats | ✅ Scales to 100 drones |
| `formation_control` | ~500 | Data-locality-aware formations | ✅ Foundation for task distribution |
| `collaborative_mapping` | ~600 | Gossip as DB replication + 4D fusion | ✅ Ready for distributed queries |
| `spatiotemporal` | ~700 | **4D indexing engine** ⭐ | ✅ Foundation for everything |

**Total:** ~2,200 lines

---

## 3. Data Flow & Error Handling

### 3.1 Complete Data Flow

**Scenario:** Drone A observes visual landmark at (100, 200, 50) at T=12345

```
Step 1: Sensor Capture (Phase 1)
  Camera Frame → VisualFeatureExtractor → VisualFeatures

Step 2: Single-Drone Localization (Phase 1)
  VisualLandmarkLocalizer::localize(features, estimate)
  → LocalizedPosition { position, uncertainty, method: VisualLandmark }

Step 3: Collaborative Mapping Ingestion (Phase 2)
  CollaborativeMapper::observe_landmark(pos, landmark, confidence)
  → 3a. Insert into local 4D octree: insert_4d(pos, landmark, T)
  → 3b. Create LandmarkUpdate for gossip
  → 3c. Buffer for gossip: pending_updates.push(update)

Step 4: Formation Control Adjustment (Phase 2)
  FormationController::compute_setpoint(drone, swarm, octree)
  → 4a. Compute spring forces (maintain formation)
  → 4b. Compute repulsion forces (collision avoidance)
  → 4c. Compute data locality forces (attract to data owners) ⭐
  → 4d. Combined setpoint: target_pos = current_pos + forces

Step 5: Path Planning (Phase 1)
  DroneNavigator::plan_path(current_pos, target_pos)
  → 5a. Query obstacles from octree
  → 5b. Plan path using G3-A*
  → Path3D { waypoints, uncertainty_aware }

Step 6: Flight Execution (Phase 1 + PX4)
  6a. Send waypoint to PX4 via shared memory
  6b. PX4 EKF2 fuses IMU + position estimate
  6c. PX4 PID controllers adjust motors
  6d. Drone moves to waypoint

Step 7: Gossip Round (Database Replication!)
  CollaborativeMapper::gossip_round()
  → 7a. Select random peer (anti-entropy)
  → 7b. Send pending updates to peer
  → 7c. Receive peer's updates
  → 7d. Merge peer updates (CRDT-style conflict resolution)
  → 7e. Clear pending updates buffer

Step 8: Temporal Query (4D Database in Action!)
  Mission Control: "Show me Sector 7 from last 2 hours"
  SpatiotemporalIndex::query_time_window(Sector7, T-2h, T)
  → Vec<TimestampedLandmark> (temporal evolution!)
```

### 3.2 Error Handling with Swarm Collaboration

**Philosophy:** Fail-safe behavior for autonomous space drones. Every error triggers intelligent recovery using peer collaboration.

#### Error Catalog Structure

```rust
pub struct ErrorDefinition {
    pub code: ErrorCode,
    pub description: &'static str,
    pub category: ErrorCategory,
    pub severity: ErrorSeverity,
    pub triggers: Vec<TriggerCondition>,
    pub recovery_strategies: Vec<RecoveryStrategy>,
    pub broadcast_to_peers: bool,
    pub telemetry_data: Vec<TelemetryField>,
}

pub struct RecoveryStrategy {
    pub name: &'static str,
    pub action: RecoveryAction,
    pub peer_collaboration: Option<PeerCollaboration>,
    pub estimated_duration: Duration,
    pub success_criteria: SuccessCriteria,
}

pub enum PeerCollaboration {
    RequestData { data_type: DataType, from_peers: PeerSelection, timeout: Duration },
    RequestAction { action: SwarmAction, from_peers: PeerSelection },
    RequestReconfiguration { new_config: SwarmConfig, from_peers: PeerSelection },
    RequestVerification { what_to_verify: VerificationType, from_peers: PeerSelection },
}
```

#### Example: InsufficientLandmarks Error

**Trigger:** Visual localizer only finds 2 landmarks (need 3+)

**Recovery Strategies:**
1. **Request landmark data from nearby peers**
   - Action: Switch to swarm relative localization
   - Collaboration: `RequestData { LandmarksInRegion, Nearby { radius: 50m }, 2s timeout }`
   - Success: Receive ≥3 landmarks from peers

2. **Use peer positions for relative localization**
   - Action: Switch to swarm relative
   - Collaboration: `RequestData { PeerPositions, Nearby { radius: 100m }, 1s timeout }`
   - Success: Receive ≥2 peer positions

3. **Fall back to dead reckoning**
   - Action: Switch to dead reckoning
   - Collaboration: None
   - Success: Position updated (with uncertainty growth)

**Broadcast:** Yes (swarm needs to know I'm in degraded mode)

**Telemetry:** Landmark count, localization method, position uncertainty, nearby peer count

#### Example: LandmarkConflict Error

**Trigger:** Two drones observe same landmark at positions >2m apart

**Recovery Strategies:**
1. **Request peer's raw observation data for re-fusion**
   - Action: Re-fuse with peer's metadata
   - Collaboration: `RequestData { RawObservation, Specific { conflicting_peer }, 1s timeout }`
   - Success: Data fused, conflict resolved

2. **Request third opinion from another peer**
   - Action: Weighted average with third observation
   - Collaboration: `RequestData { LandmarkObservation, RandomSubset { 2 }, 2s timeout }`
   - Success: Consensus reached

3. **Mark landmark as uncertain, use weighted average**
   - Action: Merge with confidence weighting
   - Collaboration: None
   - Success: Landmark updated

**Broadcast:** No (handle locally first)

**Telemetry:** Landmark ID, position delta, confidence scores, observation sources

#### Error Recovery Flow

```rust
impl ErrorHandler {
    pub async fn handle_error(&mut self, error: SwarmError, context: &ErrorContext) -> Result<RecoveryResult> {
        let def = ERROR_CATALOG.get(&error.code())?;
        
        // Log error with telemetry
        self.log_error(&error, context, &def);
        
        // Broadcast if critical
        if def.broadcast_to_peers {
            self.broadcast_error(&error, &def).await?;
        }
        
        // Try recovery strategies in order
        for strategy in &def.recovery_strategies {
            // Collaborate with peers if needed
            if let Some(collaboration) = &strategy.peer_collaboration {
                self.peer_collaborate(collaboration).await?;
            }
            
            // Execute recovery action
            let result = self.execute_action(&strategy.action).await?;
            
            // Verify success criteria
            if self.verify_success(&strategy.success_criteria, &result) {
                return Ok(RecoveryResult::success(result));
            }
        }
        
        // All strategies failed
        Err(SwarmError::RecoveryExhausted)
    }
}
```

---

## 4. Testing Strategy

### 4.1 Testing Pyramid

```
                    Multi-Drone Sims (10-15 tests)
                    ─────────────────────
                         ↓ Slow (~1-5s)
                    Integration Tests (20-25 tests)
                    ─────────────────────
                         ↓ Medium (~100-500ms)
                    Unit Tests (80-100 tests)
                    ─────────────────────
                         ↓ Fast (~1-2ms)
```

### 4.2 Unit Test Examples

**swarm_topology:**
- `test_peer_discovery_finds_all_peers`
- `test_heartbeat_timeout_marks_peer_degraded`
- `test_adaptive_heartbeat_increases_on_unstable_link`
- `test_multi_hop_routing_finds_path`

**formation_control:**
- `test_spring_force_attracts_to_rest_length`
- `test_repulsion_prevents_collision`
- `test_formation_switch_is_smooth`
- `test_data_locality_attraction_to_data_owner`

**spatiotemporal:**
- `test_insert_4d_creates_temporal_version`
- `test_query_at_time_returns_correct_landmarks`
- `test_temporal_diff_detects_changes`
- `test_landmark_evolution_tracks_position_changes`
- `test_incremental_query_only_processes_changes`

### 4.3 Integration Test Examples

```rust
#[tokio::test]
async fn test_peer_discovery_and_gossip_workflow() {
    // 3 drones in mesh
    // Drone A observes landmark
    // Gossip round
    // Assert: Drones B and C received landmark
}

#[tokio::test]
async fn test_formation_maintenance_with_potential_fields() {
    // 3 drones in V-formation
    // Run formation control loop for 100 iterations
    // Assert: Formation deviation <1m
}

#[tokio::test]
async fn test_insufficient_landmarks_triggers_peer_request() {
    // Drone A has 2 landmarks (need 3+)
    // Drone B has 10 landmarks
    // Connect peers
    // Assert: Drone A requested data from B
    // Assert: Localization improved to 12 landmarks
}

#[tokio::test]
async fn test_landmark_conflict_resolution_via_weighted_average() {
    // Drone A observes landmark at (100, 200, 50) with confidence 0.7
    // Drone B observes landmark at (102, 201, 51) with confidence 0.9
    // Gossip sync
    // Assert: Fused position = weighted average = (101.25, ...)
}
```

### 4.4 Multi-Drone Simulation Tests

```rust
#[tokio::test]
async fn test_3_drone_survey_mission() {
    // Asteroid environment with 50 landmarks
    // 3 drones in V-formation
    // Execute survey mission
    // Assert: All drones completed mission
    // Assert: Mapped 60%+ of landmarks
    // Assert: Formation deviation <5m
}

#[tokio::test]
async fn test_drone_failure_triggers_formation_reconfiguration() {
    // 4 drones in mission
    // Fail drone 3 (battery depleted)
    // Assert: Formation reconfigured to 3 drones
    // Assert: Mission continues
}

#[tokio::test]
async fn test_temporal_evolution_query_detects_mining_progress() {
    // Simulate mining at (100, 100, 50) for 1 hour
    // Map before and after
    // Query: What changed?
    // Assert: Mining progress detected (volume removed >0)
}
```

### 4.5 Performance Benchmarks

| Benchmark | Target | Validation |
|-----------|--------|------------|
| `gossip_latency` | <100ms (5 drones) | `bench_gossip_latency` |
| `formation_control_loop` | <5ms (200Hz) | `bench_formation_control_loop` |
| `4d_temporal_query` | <10ms (1K landmarks) | `bench_4d_temporal_query` |
| `incremental_vs_full_query` | Incremental <1% of full | `bench_incremental_vs_full_query` |

### 4.6 Test Coverage Goals

| Metric | Target | Tool |
|--------|--------|------|
| Line Coverage | >90% | grcov |
| Branch Coverage | >85% | grcov |
| Function Coverage | 100% (public APIs) | Manual audit |
| Integration Tests | 20+ tests | cargo test --test |
| Simulation Tests | 10+ tests | Mission scenarios |
| Performance Tests | All pass | cargo bench |

---

## 5. Performance Requirements

### 5.1 Quantitative Requirements

#### PR-1: Swarm Communication Latency
- **Peer discovery:** <2 seconds
- **Direct message:** <50ms (one-way)
- **Gossip round:** <100ms (5 drones)
- **Multi-hop (2 hops):** <200ms
- **Success:** 95th percentile < target

#### PR-2: Formation Control Performance
- **Control loop rate:** 20Hz (50ms/iteration)
- **Setpoint computation:** <5ms
- **Formation reconfiguration:** <5 seconds
- **Collision detection:** <1ms
- **Success:** 95% iterations meet deadline

#### PR-3: 4D Spatiotemporal Query Performance
- **Query at time T:** <10ms (1K landmarks)
- **Temporal diff:** <50ms
- **Incremental query:** <1ms (vs full query)
- **Landmark evolution:** <20ms
- **Success:** Sub-linear scaling O(log n)

#### PR-4: Collaborative Mapping Throughput
- **Landmark ingestion:** >100 landmarks/sec
- **Gossip throughput:** >50 updates/sec
- **Conflict resolution:** <5ms per conflict
- **Map convergence:** <10 seconds (5 drones)
- **Success:** No buffer backlog

#### PR-5: Memory & Storage
- **Per-drone memory:** <100MB (5K landmarks)
- **4D octree size:** <1KB per landmark-version
- **Gossip buffer:** <10MB (pending updates)
- **Temporal index:** <50MB (100K versions)

#### PR-6: Error Recovery Time
- **Insufficient landmarks:** <2 seconds
- **Peer unreachable:** <5 seconds
- **Formation impossible:** <10 seconds
- **Battery low:** <5 minutes
- **Success:** 90% recover within target

### 5.2 Functional Requirements

#### FR-1: Peer-to-Peer Mesh Networking
- [ ] All drones discover each other within 2 seconds
- [ ] Mesh tolerates single drone failure
- [ ] Multi-hop routes established automatically
- [ ] Link quality monitored and degraded peers identified
- [ ] Heartbeat interval adapts to link quality

#### FR-2: Formation Keeping
- [ ] Static formations maintained within ±2m
- [ ] Dynamic formations adapt to obstacles
- [ ] Formation switches complete within 5 seconds
- [ ] Collision avoidance maintains >5m separation
- [ ] Data locality optimization reduces query latency by >30%

#### FR-3: Collaborative Mapping
- [ ] All drones converge on consistent map within 10 seconds
- [ ] Landmark conflicts resolved via weighted average
- [ ] Map contains temporal evolution
- [ ] Map accuracy improves with swarm size
- [ ] Gossip tolerates 50% packet loss

#### FR-4: GPS-Denied Localization with Swarm Backup
- [ ] Visual landmarks: <5m accuracy
- [ ] Swarm relative: <10m accuracy (≥2 peers)
- [ ] Dead reckoning: <20m drift/minute
- [ ] Automatic fallback cascade
- [ ] Peer data requests improve localization by >40%

#### FR-5: 4D Spatiotemporal Queries
- [ ] `query_at_time()` returns landmarks at specific timestamp
- [ ] `temporal_diff()` detects additions, removals, modifications
- [ ] `landmark_evolution()` tracks position changes over time
- [ ] `mining_progress_report()` calculates excavation volume
- [ ] Incremental queries only process changed regions (100x faster)

#### FR-6: Error Handling and Recovery
- [ ] Every error has trigger conditions defined
- [ ] Every error has ≥1 recovery strategy with peer collaboration
- [ ] Recovery attempts follow ordered preference
- [ ] Critical errors broadcast to swarm immediately
- [ ] All error paths tested and validated

### 5.3 Scalability Requirements

**Drone Scaling:**
| Drones | Formation | Gossip | 4D Queries | Memory |
|--------|-----------|--------|------------|--------|
| 3 | ✓ (all) | <100ms | <10ms | <100MB |
| 5 | ✓ (all) | <150ms | <15ms | <150MB |
| 10 | ✓ (static) | <300ms | <30ms | <250MB |
| 50 | ✗ (Phase 3) | <2s | <200ms | <1GB |

**Landmark Scaling:**
| Landmarks | Query Time | Memory | Convergence |
|-----------|------------|--------|-------------|
| 100 | <1ms | <1MB | <2s |
| 1,000 | <10ms | <10MB | <5s |
| 10,000 | <50ms | <100MB | <15s |
| 100,000 | <500ms | <1GB | <60s |

**Phase 2 Target:** 3-5 drones, 1K-10K landmarks per drone

---

## 6. Implementation Roadmap

### 6.1 Development Phases

**Phase 2.1: Foundation (Week 1)**
- Set up `geographdb_swarm` crate
- Implement `swarm_topology` module
- Unit tests for P2P mesh
- Integration test: peer discovery

**Phase 2.2: Formation Control (Week 2)**
- Implement `formation_control` module
- Potential fields (springs + repulsion)
- Data locality awareness
- Tests: formation maintenance, collision avoidance

**Phase 2.3: Collaborative Mapping (Week 3)**
- Implement `collaborative_mapping` module
- Gossip protocol
- Landmark fusion (conflict resolution)
- Tests: gossip workflow, conflict resolution

**Phase 2.4: 4D Spatiotemporal Engine (Week 3-4)**
- Implement `spatiotemporal` module ⭐
- Temporal octree
- Change detection
- Temporal queries
- Tests: 4D insertion, temporal queries, evolution tracking

**Phase 2.5: Error Handling (Week 4)**
- Implement error catalog
- Peer collaboration protocols
- Recovery strategies
- Tests: All error paths, recovery cascades

**Phase 2.6: Integration & Validation (Week 4-5)**
- Multi-drone simulation tests
- Performance benchmarks
- End-to-end mission tests
- Documentation

### 6.2 Success Criteria (Go/No-Go Gates)

**Gate 1: All Tests Pass ✅**
- [ ] Unit tests: 80+ tests, >90% coverage
- [ ] Integration tests: 20+ tests
- [ ] Simulation tests: 10+ tests
- [ ] Benchmarks: All targets met

**Gate 2: Performance Requirements Met ✅**
- [ ] PR-1: Swarm latency <200ms
- [ ] PR-2: Formation control 20Hz
- [ ] PR-3: 4D queries <10ms
- [ ] PR-4: Gossip >50 updates/sec
- [ ] PR-5: Memory <100MB
- [ ] PR-6: Error recovery <5s (90%)

**Gate 3: Functional Requirements Validated ✅**
- [ ] FR-1: P2P mesh discovery <2s
- [ ] FR-2: Formation ±2m tolerance
- [ ] FR-3: Map convergence <10s
- [ ] FR-4: Swarm relative <10m
- [ ] FR-5: Temporal queries work
- [ ] FR-6: All errors have peer recovery

**Gate 4: End-to-End Mission Success ✅**
- [ ] Mission 1: 3-drone survey maps 60%+ landmarks
- [ ] Mission 2: Formation maintained 5+ minutes
- [ ] Mission 3: Drone failure handled, mission continues
- [ ] Mission 4: Mesh partition heals
- [ ] Mission 5: Mining progress detected

**Gate 5: Production Readiness ✅**
- [ ] Zero memory leaks (valgrind clean)
- [ ] Zero undefined behavior (sanitizers clean)
- [ ] Thread-safe (ThreadSanitizer clean)
- [ ] Documentation complete
- [ ] Code review approved

### 6.3 Deliverables

**Code:**
- `crates/geographdb_swarm/` crate (~2,200 lines)
- 4 modules: topology, formation, mapping, spatiotemporal
- 100+ tests (unit + integration + simulation)

**Documentation:**
- API docs for all public types
- Architecture diagrams
- Error handling catalog
- Performance benchmark results

**Commits:**
- 16+ commits (following Phase 1 pattern)
- Each module separately committed
- Test commits for validation

**Estimated Duration:** 4-5 weeks

---

## Appendix A: Error Catalog Summary

| Error Code | Category | Severity | Trigger | Peer Collaboration |
|------------|----------|----------|---------|-------------------|
| `PeerUnreachable` | Network | Warning | 3 failed sends, 50% packet loss | Retry with backoff, request alternate route |
| `MeshPartitioned` | Network | Error | <40% peers reachable | Continue with partition, establish relay |
| `InsufficientLandmarks` | Localization | Warning | <3 landmarks detected | Request landmarks from nearby peers |
| `UncertaintyTooHigh` | Localization | Error | Position uncertainty >5m | Request high-confidence data, verification |
| `LandmarkConflict` | Database | Warning | Same landmark >2m apart | Request raw data, third opinion |
| `FormationImpossible` | Formation | Warning | Insufficient drones | Switch to pair formation, wait |
| `CollisionImminent` | Formation | Critical | Distance <2m | Emergency evasion, coordinate evasion |
| `BatteryLow` | Resource | Error | Battery <20% | Return to base, handover tasks |

---

## Appendix B: Timeline and Milestones

**Week 1:** Foundation + P2P Mesh
- ✅ Crate setup, module structure
- ✅ `swarm_topology` implemented
- ✅ Peer discovery working
- ✅ Unit tests passing

**Week 2:** Formation Control
- ✅ `formation_control` implemented
- ✅ Potential fields working
- ✅ Data locality optimization
- ✅ Formation tests passing

**Week 3:** Collaborative Mapping
- ✅ `collaborative_mapping` implemented
- ✅ Gossip protocol working
- ✅ Landmark fusion working
- ✅ Gossip tests passing

**Week 3-4:** 4D Spatiotemporal Engine ⭐
- ✅ `spatiotemporal` implemented
- ✅ Temporal octree working
- ✅ Change detection working
- ✅ Temporal query tests passing

**Week 4:** Error Handling
- ✅ Error catalog complete
- ✅ Peer collaboration working
- ✅ All error paths tested

**Week 4-5:** Integration & Validation
- ✅ Multi-drone simulations passing
- ✅ Performance benchmarks validated
- ✅ End-to-end missions successful
- ✅ Documentation complete

**Week 5:** Review and Release
- ✅ Code review approved
- ✅ All gates passed
- ✅ Phase 2 marked complete
- ✅ Ready for Phase 3 (Task Distribution)

---

**End of Design Document**

**Next Steps:**
1. User reviews and approves this design
2. Invoke `writing-plans` skill to create detailed implementation plan
3. Execute plan using `subagent-driven-development` skill
4. Complete Phase 2 in 4-5 weeks
