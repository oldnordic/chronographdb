# Phase 3: Task Distribution & Mission Orchestration - Design Spec

**Status:** Design Complete - Pending Implementation

**Date:** 2026-04-22

**Dependencies:** Phase 2 (Swarm Coordination) - Complete

## Overview

Phase 3 implements task distribution and mission orchestration for GeoMetriDB's autonomous drone swarm, enabling resource-aware allocation, human oversight, and resilient mission execution. This completes the core swarm intelligence capabilities needed for autonomous lunar mapping operations.

**Vision:** Drones ARE a living 4D spatial database - they collect spatial data, share via gossip (database replication), index spatiotemporally (x, y, z, time), and enable temporal queries. Phase 3 adds intelligent task distribution and mission orchestration to make this vision operational.

## Scope

**Swarm Size:** 6-10 drones (modest but meaningful scale from Phase 2)

**Task Types:**
- Survey/scout missions - Spatial mapping and landmark discovery
- Autonomous recharge - Solar-powered recharging on wireless charging pads

**Out of Scope:**
- Mining operations (deferred to future phase)
- Transport operations (deferred to future phase)
- Swarms larger than 10 drones (future enhancement)

## Business Logic Focus

**Resource Coordination:** Energy/bandwidth-aware task allocation
- Drones bid based on battery cost, time estimate, confidence level, opportunity cost
- System optimizes for utility while respecting resource constraints
- Charging station contention management with queue prioritization

## System Architecture

### High-Level Architecture

```
Human Operator → Mission Control Center (Ground Control)
                        ↓
                  Primary Auctioneer
                        ↓
              ┌─────────┴─────────┐
              ↓                   ↓
        Drone Swarm        Redundant Auctioneers
        (6-10 drones)      (Consensus-based)
              ↓                   ↓
      Collaborative Mapping (Phase 2)
      Formation Control (Phase 2)
      Spatiotemporal Octree (Phase 2)
```

**Components:**

1. **Mission Control Center** (Ground Control Station)
   - Primary auctioneer for task allocation
   - Human oversight interface with full control
   - Mission planning and phase definition
   - Consensus coordinator for redundant auctioneers

2. **Drone Swarm** (6-10 drones)
   - Redundant auctioneers (consensus-based)
   - Autonomous task execution with reporting
   - Multi-attribute bidding (battery cost, time estimate, confidence, opportunity cost)
   - Collaborative mapping and formation control (from Phase 2)

3. **Communication Layer**
   - Layered fallback: Swarm → Ground Control → Return to Base
   - Weighted voting with location-based authority
   - 3-retry timeout before trigger fallback

### Auctioneer Roles

**Primary Auctioneer:** Ground Control Station
- Resource-rich, reliable communication
- Centralized decision making for normal operations
- Single point of failure (mitigated by redundancy)

**Redundant Auctioneers:** Drones with consensus
- Take over when ground control unavailable
- Location-weighted voting for decision authority
- Raft/Paxos-style consensus for agreement

## Core Workflows

### Task Allocation Workflow

**Phase 1: Mission Definition**
1. Human operator specifies high-level goal via dashboard
2. Mission Control breaks goal into phases
3. For each phase, Mission Control generates coarse-grained tasks

**Phase 2: Task Announcement**
1. Auctioneer announces task to swarm
2. Message includes task specification and allocation window (3 seconds)

**Phase 3: Bidding Process**
1. Free drones with sufficient resources evaluate task
2. Each drone computes multi-attribute bid:
   - Battery cost: estimated energy consumption
   - Time estimate: flight time + survey time + return time
   - Confidence level: how well-suited (sensor capabilities, terrain familiarity)
   - Opportunity cost: what else could it be doing
3. Drones submit bids asynchronously within 3-second window

**Phase 4: Weighted Voting**
1. If Ground Control available: collects bids, computes utility, selects winner
2. If Ground Control unavailable: redundant drone auctioneers collect bids, initiate consensus
3. Location-weighted voting: drones closer to task zone have higher vote weight
4. Majority voting with justification when proximity equal

**Phase 5: Task Assignment**
1. Winner drone receives task confirmation
2. Task marked as "in progress" in shared state
3. Drone executes task, reports progress periodically

**Phase 6: Adaptive Refinement**
1. If task too large or drone has spare capacity: task subdivides into finer chunks
2. Subtasks go back through auction for remaining drones
3. Continues until phase complete or deadline expires

### Mission Completion Criteria

**Hybrid Approach (operator specifies which apply):**
- Coverage threshold: >90% of target region surveyed
- Time budget: allocated time expires (e.g., 2-hour survey window)
- Discovery-based: N new landmarks discovered or diminishing returns (<X landmarks/hour)
- Mission complete when ANY specified criterion is met

### Failure Recovery Workflow

**Graceful Degradation (30-second timeout):**
1. Detect drone failure or timeout
2. Mark task as degraded, start 30-second timeout
3. Wait to see if drone recovers
4. If recovered: resume monitoring
5. If not recovered: proceed to task splitting

**Task Splitting:**
1. Get partial completion state from drone's last report
2. Remove original task from active tasks
3. Split into subtasks based on granularity:
   - Coarse tasks → Medium chunks (octree-based)
   - Medium tasks → Fine chunks
   - Fine tasks → Reassign as-is
4. Mark surveyed regions to avoid duplication
5. Put subtasks up for auction
6. Remaining drones bid on subtasks

## Core Data Structures

### Task Representation

```rust
pub struct Task {
    pub id: TaskId,
    pub task_type: TaskType,  // Survey, Recharge
    pub zone: SpatialZone,    // (center, radius) or octree path
    pub priority: Priority,   // High, Medium, Low
    pub deadline: Option<Duration>,
    pub phase: PhaseId,       // Which mission phase
    pub granularity: Granularity, // Coarse, Medium, Fine
    pub requirements: TaskRequirements,
}

pub struct TaskRequirements {
    pub min_battery: f32,      // Minimum battery level
    pub min_confidence: f32,   // Minimum capability confidence
    pub required_sensors: Vec<SensorType>,
}
```

### Multi-Attribute Bid

```rust
pub struct TaskBid {
    pub task_id: TaskId,
    pub drone_id: DroneId,
    pub battery_cost: f32,           // Estimated energy consumption
    pub time_estimate: Duration,     // Flight + execution + return
    pub confidence: f32,             // How well-suited (0.0 - 1.0)
    pub opportunity_cost: f32,       // Utility of alternative tasks
    pub justification: BidJustification, // Why this drone is good fit
    pub current_position: Vec3,
    pub current_battery: f32,
}

pub enum BidJustification {
    Proximity { distance: f32 },
    Capability { available_sensors: Vec<SensorType> },
    Availability { queue_depth: usize },
    TerrainFamiliarity { region_known: bool },
}
```

### Auctioneer State

```rust
pub struct Auctioneer {
    pub auctioneer_id: AuctioneerId,
    pub role: AuctioneerRole,  // Primary, Redundant
    pub active_tasks: HashMap<TaskId, Task>,
    pub pending_auctions: HashMap<TaskId, AuctionState>,
    pub task_history: Vec<TaskResult>,
    pub consensus_state: ConsensusState,
}

pub struct AuctionState {
    pub task: Task,
    pub bids: Vec<TaskBid>,
    pub deadline: Instant,
    pub status: AuctionStatus,
}
```

### Drone State

```rust
pub struct DroneState {
    pub drone_id: DroneId,
    pub position: Vec3,
    pub battery_level: f32,
    pub current_task: Option<TaskId>,
    pub task_queue: Vec<TaskId>,
    pub capabilities: DroneCapabilities,
    pub status: DroneStatus,
}

pub enum DroneStatus {
    Idle,
    Bidding,
    Executing(TaskId),
    Recharging,
    ReturningToBase,
    Disconnected { retries_remaining: u8 },
}
```

## Decision-Making Logic

### Utility Function

**Utility Score Calculation:**
```rust
pub fn compute_utility(bid: &TaskBid, task: &Task) -> f32 {
    // Weight factors (tunable per mission)
    let battery_weight = 0.3;
    let time_weight = 0.3;
    let confidence_weight = 0.25;
    let opportunity_weight = 0.15;

    // Normalize and invert costs (lower is better)
    let battery_score = 1.0 / (bid.battery_cost + 0.1);
    let time_score = 1.0 / (bid.time_estimate.as_secs_f32() + 1.0);

    // Confidence is already 0-1 (higher is better)
    let confidence_score = bid.confidence;

    // Opportunity cost (lower is better)
    let opportunity_score = 1.0 / (bid.opportunity_cost + 0.1);

    // Weighted sum
    battery_weight * battery_score
        + time_weight * time_score
        + confidence_weight * confidence_score
        + opportunity_weight * opportunity_score
}
```

### Location-Weighted Voting

```rust
pub fn compute_vote_weight(
    voter_position: Vec3,
    task_location: Vec3,
    base_distance: f32,  // Distance at which weight = 1.0
) -> f32 {
    let distance = (voter_position - task_location).magnitude();

    // Exponential decay: closer drones have exponentially more weight
    if distance < base_distance {
        2.0  // Minimum weight for proximity
    } else {
        let decay = (distance - base_distance) / base_distance;
        (2.0 * (-decay).exp()).max(0.5)  // Never below 0.5
    }
}
```

**Selection Logic:**
1. Compute utility scores for all bids
2. Apply location-weighted voting (drones closer to task have more authority)
3. Select bid with highest weighted utility
4. In consensus scenarios, require quorum of auctioneers to agree

## Consensus Algorithm

### Consensus State

```rust
pub struct ConsensusState {
    pub view_number: u64,           // For leader rotation
    pub auctioneer_role: AuctioneerRole,
    pub peers: HashMap<AuctioneerId, AuctioneerPeer>,
    pub pending_proposals: HashMap<TaskId, Proposal>,
    pub decided_log: Vec<TaskDecision>,
}

pub struct Proposal {
    pub task_id: TaskId,
    pub proposed_winner: DroneId,
    pub proposer: AuctioneerId,
    pub votes: HashMap<AuctioneerId, Vote>,
    pub proposal_status: ProposalStatus,
}

pub struct Vote {
    pub auctioneer_id: AuctioneerId,
    pub selected_bid: TaskBid,
    pub justification: String,
    pub weight: f32,  // Location-based weight
}
```

### Consensus Workflow

1. **Collect bids:** Each auctioneer collects bids from drones (3-second window)
2. **Compute preference:** Each auctioneer computes their preferred winner
3. **Propose:** Broadcast proposal to peer auctioneers
4. **Vote:** Collect votes with location-based weights (3-second window)
5. **Decide:** Compute weighted totals, select winner with highest weight
6. **Log:** Record decision in decided_log

**Timeout Handling:**
- If no quorum reached within timeout, retry with new view number
- If persistent failure, escalate to ground control or return to base

## Failure Recovery

### Failure Detection

**Health Monitoring:**
- Continuous health checks every 10 seconds
- Detect timeout, no progress, communication loss
- Track retry count for disconnected drones

**Disconnect Handling:**
1. Drone disconnected: 3 retries to reconnect
2. After 3 failures: trigger graceful degradation
3. If still disconnected after 30 seconds: task splitting

### Task Splitting

**Spatial Subdivision:**
- Coarse tasks (500m+ zones) → Medium chunks (64m³, octree-aligned)
- Medium tasks → Fine chunks (10m³ or smaller)
- Fine tasks → Reassign as-is

**Partial Completion Recovery:**
1. Extract surveyed regions from drone's last checkpoint
2. Mask completed regions from subtasks
3. Create subtasks for unsurveyed regions only
4. Reauction subtasks to remaining drones

**Example:**
- Original task: Survey zone (0,0,0) radius 500m, granularity Coarse
- Drone completes 60% before failure
- Split into 4 medium subtasks, masking completed 60%
- 3 subtasks remain (covering 40% of original zone)
- Remaining drones bid on 3 subtasks

## Recharge Infrastructure

### Charging Station Model

```rust
pub struct ChargingStation {
    pub id: StationId,
    pub position: Vec3,
    pub charging_surfaces: Vec<ChargingSurface>,
    pub capacity: usize,           // Max drones charging simultaneously
    pub current_usage: usize,
    pub availability: StationAvailability,
}

pub struct ChargingSurface {
    pub id: SurfaceId,
    pub position: Vec3,
    pub normal: Vec3,              // Surface orientation for landing
    pub dimensions: (f32, f32),    // Width, length
    pub solar_efficiency: f32,     // Based on sun angle
    pub is_occupied: bool,
}
```

### Recharge Task Allocation

**Triggering:**
- Drone battery < 20%: Critical priority, immediate recharge
- Drone battery < 40%: Low priority, schedule when convenient

**Station Selection:**
1. Filter available stations (not occupied, not offline)
2. Compute distance from drone to each station
3. Select nearest station with available charging surface
4. Optimize for solar efficiency (prefer surfaces with better sun angle)

**Landing Sequence:**
1. Navigate to charging station position
2. Execute terrain-aware landing approach (10 waypoints, 5m spacing)
3. Verify terrain safety at each waypoint
4. Land on charging surface
5. Monitor recharge progress (report every 10 seconds)
6. At 95% battery: take off and resume operation

### Terrain Awareness

**Safety Checks:**
- Surface slope < 15 degrees (safe for landing)
- Surface flatness: minimum 2m × 2m level area
- Obstacle clearance: no obstacles within 1m of landing zone
- Octree-based terrain model for collision avoidance

## Human Oversight Interface

### Dashboard State Model

```rust
pub struct DashboardState {
    pub swarm_status: SwarmStatus,
    pub mission_state: MissionState,
    pub active_tasks: HashMap<TaskId, TaskStatus>,
    pub drone_states: HashMap<DroneId, DroneTelemetry>,
    pub charging_stations: HashMap<StationId, StationStatus>,
    pub alerts: Vec<Alert>,
    pub control_mode: ControlMode,
}

pub enum ControlMode {
    Autonomous,           // Full swarm autonomy
    SemiAuto,             // Human adjusts parameters
    ManualOverride,       // Direct task assignment
    Teleop,              // Full manual control
}
```

### Control Interface

**Mission Management:**
- `create_mission(spec)` - Create new mission
- `start_mission(id)` - Begin mission execution
- `pause_mission(id)` - Pause all tasks
- `resume_mission(id)` - Resume paused mission
- `abort_mission(id)` - Emergency abort

**Mission Parameter Adjustment:**
- `adjust_coverage_target(id, target)` - Change coverage threshold
- `extend_time_budget(id, extra)` - Add more time
- `add_no_fly_zone(zone)` - Restrict airspace
- `redirect_swarm(id, new_zone)` - Change target area

**Task Intervention:**
- `assign_task(drone_id, task_id)` - Manually assign task
- `reassign_task(task_id, new_drone_id)` - Change task assignment
- `cancel_task(task_id)` - Cancel task
- `create_custom_task(spec)` - Create custom task

**Direct Drone Control (Manual Override / Teleop):**
- `command_drone(drone_id, command)` - Send direct command
- `set_drone_mode(drone_id, mode)` - Change drone mode
- `emergency_stop(drone_id)` - Immediate stop
- `return_to_base(drone_id)` - Return to home base

**System Control:**
- `pause_auction_system()` - Pause all auctions
- `resume_auction_system()` - Resume auctions
- `switch_auctioneer(new_auctioneer)` - Change primary auctioneer

### Visualization Updates

**Real-Time Display:**
- Drone positions (6-10 dots on 3D map)
- Task boundaries (highlighted zones)
- Surveyed regions (green overlay)
- Charging station status (color-coded: green=available, red=full, yellow=offline)
- Communication links (lines between connected drones)
- Auction events (scrolling log: announced, bidding, assigned, completed)

**Alerts:**
- Drone low battery (<20%)
- Drone communication loss
- Task failure or timeout
- Charging station offline
- Consensus failure

## Communication Model

### Layered Fallback Strategy

```rust
async fn communicate_with_fallback(message: Message) -> Result<(), SwarmError> {
    // Layer 1: Try swarm communication
    match try_swarm_communication(&message).await {
        Ok(()) => return Ok(()),
        Err(SwarmError::NetworkError(_)) => {},
        Err(e) => return Err(e),
    }

    // Layer 2: Try ground control
    match try_ground_control_communication(&message).await {
        Ok(()) => return Ok(()),
        Err(SwarmError::NetworkError(_)) => {},
        Err(e) => return Err(e),
    }

    // Layer 3: Initiate return to base
    if communication_retries() >= 3 {
        initiate_return_to_base().await?;
    }

    Err(SwarmError::NetworkError("All communication failed".to_string()))
}
```

### Communication Requirements

**Bid Submission:**
- Asynchronous, within 3-second window
- No guaranteed delivery, best-effort
- Late bids ignored

**Consensus Voting:**
- Requires quorum (majority of auctioneers)
- Weighted votes with justification
- Timeout handling with retries

**Task Assignment:**
- Guaranteed delivery to winner
- Acknowledgment required
- Retry on failure

**Progress Reporting:**
- Periodic (every 10 seconds during execution)
- Checkpoint at 50%, 75%, 90% completion
- Immediate on failure

## Integration with Phase 2

### Reused Phase 2 Components

1. **SwarmTopology** - Peer discovery and health monitoring
   - Used for auctioneer peer discovery
   - Used for drone health checks
   - Integrated with failure detection

2. **FormationController** - Collision avoidance
   - Used during task execution navigation
   - Prevents collisions between drones on different tasks
   - Integrated with flight planning

3. **CollaborativeMapper** - Landmark observations
   - Stores survey results
   - Gossip protocol for data sharing
   - Integrated with mission progress tracking

4. **SpatiotemporalOctree** - 4D spatial indexing
   - Stores surveyed regions
   - Supports spatial queries for task splitting
   - Temporal dimension for mission history

### Integration Example

```rust
pub async fn execute_task_with_phase2_support(
    &mut self,
    task: &Task,
    drone_id: &DroneId,
) -> Result<(), SwarmError> {
    // 1. Update swarm topology (health monitoring)
    self.swarm_topology.check_heartbeats();

    // 2. Get formation setpoint for collision avoidance
    let my_pos = get_drone_position(drone_id).await?;
    let peers = self.swarm_topology.get_active_peers();
    let peer_positions = get_peer_positions(&peers).await?;
    let setpoint = self.formation_controller.compute_setpoint(
        drone_id,
        my_pos,
        &peer_positions,
    );

    // 3. Navigate to task zone with collision avoidance
    navigate_with_formation(&setpoint, &task.zone).await?;

    // 4. Execute task (survey or recharge)
    match &task.task_type {
        TaskType::Survey { resolution } => {
            let landmarks = execute_survey(&task.zone, *resolution).await?;
            for landmark in landmarks {
                self.collaborative_mapper.observe_landmark(landmark).await;
                self.spatiotemporal_octree.insert_4d(
                    landmark.position,
                    landmark,
                    get_current_timestamp(),
                );
            }
        },
        TaskType::Recharge { .. } => {
            execute_recharge_task(task).await?;
        },
    }

    Ok(())
}
```

## Architecture Decisions

### Decision 1: Ground Control + Redundant Auctioneers (A+D)

**Rationale:** Ground control provides resource-rich centralization for simple cases, redundant drone auctioneers provide resilience when ground control fails

**Trade-offs:**
- More complex than pure centralized
- Simpler than pure distributed
- Good balance for operational use

**Why not pure distributed:** Higher latency, more complex coordination, harder for human oversight

**Why not pure centralized:** Single point of failure, not suitable for lunar operations with intermittent connectivity

### Decision 2: Multi-Attribute Bids (C)

**Rationale:** Rich bid information enables optimal allocation considering battery, time, confidence, and opportunity cost

**Trade-offs:** More communication overhead than simple bids, but enables much smarter decisions

**Why not simple bids:** Would lead to suboptimal allocation (e.g., sending low-battery drone to far-away task)

### Decision 3: Location-Weighted Voting with Justification

**Rationale:** Drones closer to events have better situational awareness, their votes should count more

**Trade-offs:** More complex than simple majority, but prevents poor decisions from distant, unaware drones

**Why not random voting:** Would lead to inconsistent, unpredictable allocations

### Decision 4: Adaptive Task Granularity (D)

**Rationale:** Coarse tasks for initial allocation minimize overhead, fine subdivision enables efficient load balancing

**Trade-offs:** More complex than fixed granularity, but adapts to mission conditions

**Why not fixed granularity:** Either too coarse (poor load balancing) or too fine (high overhead)

### Decision 5: Graceful Degradation + Task Splitting (B+D)

**Rationale:** Waiting 30 seconds prevents thrashing from transient failures, task splitting recovers work

**Trade-offs:** Slower recovery than immediate rebid, but more robust

**Why not immediate rebid:** Would cause thrashing if drone temporarily loses communication

### Decision 6: Wireless Charging Pads with Terrain Awareness (C)

**Rationale:** Aligns with lunar mapping vision, drones can land anywhere with charging pads

**Trade-offs:** More complex navigation (terrain awareness), but enables autonomous operation

**Why not single station:** Single point of failure, not suitable for large-area mapping

### Decision 7: Hybrid Mission Decomposition (C)

**Rationale:** Human defines phases (high-level control), drones handle intra-phase allocation (autonomy)

**Trade-offs:** More complex than fully centralized or fully distributed, but balances control and autonomy

**Why not fully distributed:** Harder for human oversight, harder to reason about mission goals

### Decision 8: Tolerant Timing (B) - 1-5 seconds per auction

**Rationale:** Fast enough for dynamic environments, achievable without extensive optimization

**Trade-offs:** Not suitable for highly dynamic (millisecond) environments, but appropriate for survey missions

**Why not hard real-time:** Would require extensive testing and formal verification, not justified for use case

### Decision 9: Layered Communication Fallback

**Rationale:** Swarm → Ground Control → Return to Base provides resilience at each layer

**Trade-offs:** More complex than single communication path, but critical for safety

**Why not single path:** Would lose drones on communication failure

## Implementation Challenges

### Challenge 1: Consensus in Asynchronous Network

**Problem:** Drones may have inconsistent views due to message delays

**Solution:** Use consensus with view stamps, handle split-brain scenarios with quorum requirements

**Testing:** Simulate network partitions and message reordering

### Challenge 2: Partial Completion State Tracking

**Problem:** When drone fails mid-task, need to know what portion was completed

**Solution:** Periodic checkpointing during task execution, store surveyed regions in octree

**Testing:** Simulate failures at different completion percentages (10%, 50%, 90%)

### Challenge 3: Charging Station Contention

**Problem:** Multiple drones may need recharge simultaneously, insufficient stations

**Solution:** Queue management at stations, prioritize critical battery levels, consider task urgency

**Testing:** Simulate 6 drones with 2 charging stations

### Challenge 4: Terrain-Aware Landing

**Problem:** Drones must detect safe landing surfaces on uneven terrain

**Solution:** Use existing octree for terrain data, evaluate surface normal and slope, require minimum flat area

**Testing:** Test with various terrain profiles (flat, sloped, rocky)

### Challenge 5: Communication Range Limitations

**Problem:** Drones may fly out of range, especially in large survey areas

**Solution:** Message relaying through intermediate drones, store-and-forward for delayed delivery

**Testing:** Test with drones at varying distances, simulate signal obstruction

### Challenge 6: Utility Function Tuning

**Problem:** Weight factors (0.3, 0.3, 0.25, 0.15) may not be optimal for all missions

**Solution:** Make weights tunable per mission, provide presets for common mission types

**Testing:** Test various weight combinations, measure mission completion quality

### Challenge 7: Task Granularity Boundaries

**Problem:** Coarse → medium → fine subdivision may create awkward boundaries

**Solution:** Use octree-aligned boundaries (powers of 2), ensure no gaps or overlaps

**Testing:** Verify complete coverage with no gaps after splitting

## Testing Strategy

### Unit Tests (per module)

**Utility Function Tests:**
- Test utility score computation with various bid profiles
- Verify location-weighted voting calculations
- Edge cases: zero battery, infinite time, zero confidence

**Consensus Algorithm Tests:**
- Test majority voting scenarios
- Test location-weighted voting with proximity
- Test consensus failure scenarios (split votes, timeouts)
- Test leader rotation logic

**Task Splitting Tests:**
- Test coarse → medium subdivision
- Test medium → fine subdivision
- Test partial completion state handling
- Verify subtasks cover original region without gaps

### Integration Tests (6 tests)

1. **End-to-End Mission Execution**
   - Create mission, define phases, allocate tasks, complete mission
   - Verify coverage tracking and landmark discovery
   - Test all completion criteria (coverage, time, discovery rate)

2. **Auction Workflow Test**
   - Announce task, collect bids, select winner, assign task
   - Verify utility-based selection
   - Test with 6-10 drones bidding simultaneously

3. **Failure Recovery Test**
   - Simulate drone failure mid-task
   - Verify 30-second graceful degradation
   - Verify task splitting and reauction
   - Verify partial completion state recovery

4. **Recharge Integration Test**
   - Drone battery low, request recharge task
   - Verify charging station selection
   - Verify terrain-aware landing sequence
   - Verify recharge to 95% and resume

5. **Consensus Redundancy Test**
   - Simulate ground control failure
   - Verify redundant auctioneers take over
   - Verify consensus voting with location weights
   - Verify decision log consistency

6. **Human Oversight Test**
   - Test mission parameter adjustment mid-flight
   - Test manual task assignment
   - Test direct drone control (teleop mode)
   - Test emergency stop functionality

### Benchmarks (6 benchmarks)

1. **Auction Latency** - Target: <3 seconds for 6-10 drones
   - Vary swarm size: 1, 3, 6, 10 drones

2. **Consensus Throughput** - Target: 1-2 decisions/second
   - Test with varying network latencies

3. **Task Splitting Performance** - Target: <5 seconds
   - Test coarse → medium, medium → fine splits

4. **Bid Computation** - Target: <100ms per bid
   - Test varying task complexities

5. **Mission Planning** - Measure decomposition time
   - Test with varying mission sizes (small, medium, large)

6. **Communication Overhead** - Target: <1MB/minute per drone
   - Test with varying swarm sizes

## File Structure

```
crates/
├── geographdb_task_distribution/
│   ├── src/
│   │   ├── lib.rs
│   │   ├── auctioneer.rs
│   │   ├── consensus.rs
│   │   ├── bidding.rs
│   │   ├── utility.rs
│   │   └── tasks.rs
│   └── tests/
│       └── integration_tests.rs
├── geographdb_mission_orchestration/
│   ├── src/
│   │   ├── lib.rs
│   │   ├── mission.rs
│   │   ├── phases.rs
│   │   ├── decomposition.rs
│   │   └── completion.rs
│   └── tests/
│       └── integration_tests.rs
├── geographdb_resource_coordination/
│   ├── src/
│   │   ├── lib.rs
│   │   ├── coordinator.rs
│   │   ├── battery.rs
│   │   ├── bandwidth.rs
│   │   └── recharge.rs
│   └── tests/
│       └── integration_tests.rs
└── geographdb_oversight_interface/
    ├── src/
    │   ├── lib.rs
    │   ├── dashboard.rs
    │   ├── control.rs
    │   ├── visualization.rs
    │   └── events.rs
    └── tests/
        └── integration_tests.rs
```

## Dependencies

**Crate Dependencies:**
- `tokio` - Async runtime
- `serde` - Serialization for auction messages
- `priority-queue` - Task queue management

**Existing Crate Dependencies:**
- `geographdb_swarm` - Phase 2 swarm coordination
- `memoria_spatial_core` - Spatial types (octree, Morton encoding)
- `geographdb_prototype` - GeoMetriDB storage layer

## Performance Requirements

**Auction Latency:** <3 seconds per task allocation (6-10 drones)
**Consensus Throughput:** 1-2 decisions/second with redundant auctioneers
**Bid Computation:** <100ms per drone
**Task Splitting:** <5 seconds from failure to reauction
**Communication Overhead:** <1MB/minute per drone

## Safety Requirements

**3-Retry Rule:** Drones attempt 3 reconnections before fallback
**30-Second Timeout:** Graceful degradation period before task splitting
**Battery Thresholds:**
- <20%: Critical, immediate recharge
- <40%: Low priority, schedule when convenient
- 95%: Recharge complete, resume operation

**Terrain Safety:**
- Surface slope <15 degrees
- Minimum 2m × 2m flat area
- No obstacles within 1m

## Future Enhancements

**Beyond Phase 3:**
1. Machine learning for utility weight optimization
2. Predictive task allocation (anticipate recharge needs)
3. Dynamic charging station deployment
4. Multi-swarm coordination
5. Advanced consensus (full Paxos/Raft)
6. GPU-accelerated optimization for >100 drones
7. Real-time terrain mapping updates

## Success Criteria

**Functional:**
- 6-10 drones can execute survey missions with autonomous task allocation
- Drones can autonomously recharge on wireless charging pads
- System can handle drone failures with task splitting
- Human operator can monitor and control missions via dashboard
- Redundant auctioneers can maintain operation when ground control fails

**Non-Functional:**
- Auction latency <3 seconds
- Consensus throughput 1-2 decisions/second
- Communication overhead <1MB/minute per drone
- 6 integration tests passing
- 6 benchmarks meeting performance targets

**Integration:**
- Seamless integration with Phase 2 components
- Leverages existing collaborative mapping and formation control
- Uses spatiotemporal octree for spatial queries

---

**Spec Status:** Design Complete, Ready for Implementation Plan

**Next Step:** Invoke writing-plans skill to create detailed implementation plan
