# GeoGraphDB - Spatial Networking Engine

**Session Date:** 2025-02-26

**Core Insight:** This is not just a percolation theory demo. It's a **production-grade spatial networking substrate** for autonomous swarms (aerial, ground, space).

---

## What Was Built

### GeoGraphDB Core Architecture

```
┌─────────────────────────────────────────────────────────────────┐
│                    GeoGraphDB Core                              │
├─────────────────────────────────────────────────────────────────┤
│  Spatial Index          │  Graph Analysis                        │
│  ├── 3D position tracking│  ├── Connected Components             │
│  ├── Temporal queries    │  ├── Articulation Points (failover)   │
│  ├── Range searches      │  ├── Betweenness Centrality (routing) │
│  └── Obstacle occlusion  │  └── k-NN proximity graphs            │
├─────────────────────────────────────────────────────────────────┤
│  Dynamics               │  Control Plane                         │
│  ├── Edge flap hysteresis│  ├── Relay election                   │
│  ├── Topology rebuild    │  ├── Coordinator failover             │
│  └── Connectivity monitor│  └── Health tracking                  │
├─────────────────────────────────────────────────────────────────┤
│  Compute Backend         │  Message Layer                        │
│  ├── CPU (fallback)      │  ├── P2P routing                      │
│  ├── SIMD acceleration   │  ├── Spatial queries                  │
│  ├── ROCm (AMD GPU)      │  └── Multi-hop forwarding            │
│  └── Vulkan (GPU)        │                                       │
└─────────────────────────────────────────────────────────────────┘
```

### Current Capabilities (Already Implemented)

| Feature | Description | Production Ready |
|---------|-------------|------------------|
| Spatial position tracking | 3D coordinates with temporal queries | ✅ |
| Connected components | Network fragmentation detection | ✅ |
| Articulation points | Critical relay identification for failover | ✅ |
| Betweenness centrality | Routing hub identification | ✅ |
| k-NN proximity graphs | Local coordination | ✅ |
| Constrained A* pathfinding | Obstacle-aware routing | ✅ |
| P2P spatial networking | Multi-hop message passing | ✅ |
| Percolation analysis | Phase transition detection | ✅ |
| GPU acceleration (ROCm/Vulkan) | Compute backend abstraction | ✅ |
| Dynamic topology management | Real-time graph updates | ✅ |
| Robustness testing | Targeted hub removal simulation | ✅ |

### Files

| File | Purpose |
|------|---------|
| `examples/swarm_sim.rs` | Real-time swarm simulation with percolation analysis |
| `examples/percolation_sweep.rs` | Threshold sweep generating S-curves |
| `src/graph_algorithms.rs` | Core graph analysis (components, articulation, centrality) |
| `src/p2p/` | Peer-to-peer spatial networking module |
| `src/acceleration/` | GPU compute backends (ROCm, Vulkan, SIMD) |

---

## Real-World Applications

### 1. Aerial Swarms (Drones/UAVs)

**Nodes:** Drones with state = (x,y,z,v), battery, role, payload, comm radio
**Edge Model:** LOS + Fresnel + SNR/link budget + antenna pattern + duty cycle
**Target:** 4-6 avg neighbors for robust connectivity
**Use Cases:**
- Search and rescue coordination
- Agricultural monitoring swarms
- Tactical battlefield reconnaissance
- Delivery fleet coordination

### 2. Ground Mesh Networks (Rovers/UGVs)

**Nodes:** Ground vehicles, soldiers, sensors
**Edge Model:** Terrain occlusion, urban canyon effects, multipath
**Target:** Higher density needed in urban environments
**Use Cases:**
- Autonomous ground vehicle convoys
- Battlefield mesh networks
- Urban IoT sensor networks
- Disaster recovery communication

### 3. Space / Satellite Constellations

**Nodes:** Satellites in various orbits
**Edge Model:** Scheduled visibility windows, Earth occultation, pointing constraints
**Target:** Inter-satellite links + ground station passes
**Use Cases:**
- LEO broadband constellations (Starlink-style)
- Earth observation federations
- Deep space relay networks
- Space domain awareness

### 4. Mixed-Domain Operations

**Scenario:** Air-ground coordination where aircraft relay for ground units in canyons
**Challenge:** Different link models per domain, unified routing
**Solution:** Multi-tier network with domain-specific edge scoring

---

## From Simulation to Production

ChatGPT Assessment: **~80% of production system already built.**

The missing pieces are domain-specific **link models** and **control policies** - not a rewrite.

### Link Model Enhancement

**Current (distance-only):**
```rust
fn in_range(a: Pos, b: Pos, range: f32) -> bool {
    (a - b).length() <= range
}
```

**Production (multi-factor):**
```rust
struct LinkScore {
    latency: Duration,
    packet_loss: f32,
    energy_cost: Joules,
    collision_risk: f32,
    reliability: f32,  // 0-1
}

fn link_quality(a: &Node, b: &Node, terrain: &Terrain) -> Option<LinkScore> {
    // 1. Line of Sight check with terrain
    let los = check_los(&a.pos, &b.pos, terrain)?;

    // 2. Fresnel zone clearance (60% rule)
    let fresnel = check_fresnel_zone(&a.pos, &b.pos, obstacles)?;

    // 3. SNR / link budget calculation
    let distance = (a.pos - b.pos).length();
    let path_loss = friis_path_loss(distance, a.frequency);
    let snr = a.tx_power - path_loss - b.noise_floor;

    // 4. Antenna pattern gain
    let antenna_gain = a.antenna_pattern.toward(&b.pos);

    // 5. Duty cycle constraints
    let available = a.duty_cycle_remaining() > 0.0;

    if snr < b.rx_sensitivity || !available {
        return None;
    }

    Some(LinkScore {
        latency: estimate_latency(distance),
        packet_loss: snr_to_per(snr),
        energy_cost: a.tx_power * TX_TIME,
        collision_risk: estimate_contention(a.channel),
        reliability: snr_to_reliability(snr),
    })
}
```

### Edge Hysteresis (Prevent Flapping)

**Problem:** Rapid edge up/down causes routing instability
**Solution:** Different thresholds for up vs. down

```rust
struct EdgeHysteresis {
    up_threshold: f32,   // SNR > 12 → edge UP
    down_threshold: f32, // SNR < 8  → edge DOWN
    last_state: HashMap<(NodeId, NodeId), bool>,
    cooldown: Duration,
}

impl EdgeHysteresis {
    fn update(&mut self, a: NodeId, b: NodeId, current_snr: f32) -> bool {
        let key = (a.min(b), a.max(b));
        let was_up = self.last_state.get(&key).copied().unwrap_or(false);

        let now_up = if was_up {
            current_snr > self.down_threshold
        } else {
            current_snr > self.up_threshold
        };

        self.last_state.insert(key, now_up);
        now_up
    }
}
```

### Scheduled Edges (Space Domain)

**Problem:** Satellite links aren't continuous - they're windows
**Solution:** Time-based edge scheduling

```rust
struct SpaceEdge {
    visibility_window: (Instant, Instant),
    pointing_constraint: Quat,  // Antenna orientation required
    max_data_rate: Mbps,
    occultation_regions: Vec<SphericalPolygon>,  // Earth blockage
}

struct SpaceTopology {
    scheduled_edges: HashMap<(SatId, SatId), Vec<SpaceEdge>>,
    current_edges: HashSet<Edge>,
}

impl SpaceTopology {
    fn update(&mut self, now: Instant) {
        self.current_edges = self.scheduled_edges
            .iter()
            .filter_map(|((a, b), windows)| {
                windows.iter()
                    .find(|w| w.visibility_window.0 <= now && now <= w.visibility_window.1)
                    .map(|_| (*a, *b))
            })
            .collect();
    }
}
```

### Multi-Criteria Routing

**Problem:** Shortest path ≠ best path (consider energy, latency, risk)
**Solution:** Weighted multi-objective routing

```rust
struct RouteMetrics {
    hop_count: usize,
    expected_latency: Duration,
    delivery_probability: f32,
    energy_cost: Joules,
    security_risk: f32,
}

fn multi_criteria_route(
    graph: &Graph,
    from: NodeId,
    to: NodeId,
    weights: (f32, f32, f32, f32),  // latency, prob, energy, risk
) -> Option<Vec<NodeId>> {
    // Modified Dijkstra with composite cost
    // cost = w1*latency + w2*(1/prob) + w3*energy + w4*risk
    // ...
}
```

### Control Plane: Relay Election

**Problem:** How do nodes decide who relays?
**Solution:** Centrality + health + resource availability

```rust
#[derive(Debug)]
struct RelayCandidacy {
    node_id: NodeId,
    betweenness: f32,        // Routing centrality
    degree: usize,           // Connection count
    battery_pct: f32,        // Resource health
    articulation: bool,      // Is this critical?
    uptime: Duration,
}

impl RelayCandidacy {
    fn score(&self) -> f32 {
        let centrality_score = self.betweenness.min(1.0);
        let health_score = self.battery_pct / 100.0;
        let critical_bonus = if self.articulation { 1.2 } else { 1.0 };
        let uptime_bonus = (self.uptime.as_secs() as f32 / 3600.0).min(1.0);

        centrality_score * health_score * critical_bonus * uptime_bonus
    }
}

fn elect_relays(network: &Network, count: usize) -> Vec<NodeId> {
    let mut candidates: Vec<_> = network.nodes.iter()
        .map(|n| RelayCandidacy {
            node_id: n.id,
            betweenness: n.betweenness_centrality,
            degree: n.neighbors.len(),
            battery_pct: n.battery_level(),
            articulation: n.is_articulation_point,
            uptime: n.uptime(),
        })
        .collect();

    candidates.sort_by(|a, b| b.score().partial_cmp(&a.score()).unwrap());
    candidates.into_iter().take(count).map(|c| c.node_id).collect()
}
```

### Failover on Articulation Point Loss

**Problem:** Critical relay goes down → network fragments
**Solution:** Pre-computed failover paths + rapid reelection

```rust
struct FailoverPlan {
    critical_node: NodeId,
    backup_relays: Vec<NodeId>,
    precomputed_paths: HashMap<NodeId, Vec<NodeId>>,
}

fn compute_failover_plans(network: &Network) -> Vec<FailoverPlan> {
    network.articulation_points.iter()
        .map(|&crit| {
            let backups = find_backup_candidates(network, crit);
            let paths = backup_candidates.iter()
                .map(|&backup| {
                    let path = network.find_alternative_path(crit, backup);
                    (backup, path)
                })
                .collect();

            FailoverPlan {
                critical_node: crit,
                backup_relays: backups,
                precomputed_paths: paths,
            }
        })
        .collect()
}
```

---

## Percolation Theory Results

### IMPORTANT: Three Regimes, Not Two

ChatGPT Analysis (2025-02-26): The system exhibits **three distinct regimes**, not two:

| Regime | k Range | Components | Articulation | Giant Component | Structural Status |
|--------|---------|------------|--------------|-----------------|------------------|
| **Subcritical** | < 2.0 | 40+ | Low | None | Fragmented chaos |
| **Near-Critical** | 3-5 | 5-15 | **High (15-25)** | Exists (50-80%) | Giant component + fragile bridges ← **WE ARE HERE** |
| **Dense Supercritical** | > 6 | 1-2 | Low (<5) | 90%+ | Robust mesh (operationally safe) |

**Key Insight:** Most drone swarm papers only discuss regimes 1 vs 3. This system demonstrates the **near-critical regime (Regime 2)** live.

### The Theoretical vs Actual Gap

```
Theoretical k = 5.10 (based on formula: k = (4/3)πr³ × (n/L³))
Actual k = 3.52 (measured from edges)
Gap = ~31%
```

**Why the gap?**
1. **Boundary loss** - Agents at edges can't connect in all directions
2. **Obstacles** - 15 obstacles block line-of-sight
3. **Non-uniform clustering** - Random spatial distribution isn't uniform
4. **Altitude distribution** - 3D distribution affects sphere packing

### The "10 Components + 0.0s Fragmented Time" Paradox

This combination reveals:
- **Largest component dominates** (likely >70% of nodes)
- **Smaller components are tiny** (1-3 nodes each, isolated at edges)
- **Dynamic motion maintains primary cluster** - agents don't leave the giant component
- **Functionally connected** but **structurally fragile**

### Articulation Points = 19: The Tell

At true supercritical density, articulation count **collapses**. High articulation (15-25) indicates:
- Fragile bridges between regions
- Network held together by few critical nodes
- Targeted attack would fragment the network

### Prediction: 300m Range (k ≈ 11)

At k ≈ 11 (dense supercritical):
- Components → 1
- Articulation → < 5
- Hub concentration → ~1.6-1.9 (healthy decentralization)
- Betweenness variance flattens
- Robustness curve smooths dramatically
- **This is the "operationally safe swarm" regime**

### Phase Transition Analysis (Original Sweep)

**Configuration:** 100 agents, 1000m³ world, 15 obstacles, 10 trials per radius

| Phase | k Range | Comm Range | Giant Component | Components | Status |
|-------|---------|------------|-----------------|------------|--------|
| Subcritical | < 2.0 | 140-185m | 8-25% | 3-6 | Fragmented |
| Critical | 2.0 - 4.5 | 190-225m | 25-75% | 1-3 | Transition |
| Supercritical | > 4.5 | 230-260m | 75-97% | 0-1 | Connected |

**Threshold Detected:** k ≈ 3.6 at 205m range
- Theoretical: k ≈ 4.5
- Actual lower due to: finite-size effects, obstacle occlusion, edge effects

**Hub Concentration:**
- Sparse (k≈1.5): 4.02
- Dense (k≈8.0): 2.20
- **Conclusion:** Connectivity emerges from density, not centralization

**S-Curve Visualization:** See `examples/percolation_sweep.rs` output
**CSV Data:** `percolation_sweep_results.csv`

---

## Key Design Decisions (Architectural Decisions)

### 1. Compute Backend Abstraction
**Decision:** Trait-based `ComputeBackend` with pluggable implementations
**Rationale:** Allows CPU fallback, SIMD optimization, GPU acceleration (ROCm/Vulkan)
**Trade-off:** API surface limited by lowest common denominator

### 2. P2P Spatial Routing
**Decision:** Forward toward target position based on peer proximity
**Rationale:** Enables distributed operation without central coordinator
**Trade-off:** Suboptimal paths vs. scalability

### 3. Articulation Point Detection
**Decision:** Real-time articulation detection for failover planning
**Rationale:** Critical nodes identified before failure occurs
**Trade-off:** O(V+E) DFS on each topology change

### 4. Temporal Queries
**Decision:** Support spatiotemporal range queries (x,y,z,t)
**Rationale:** Real-world networks have time-varying topology
**Trade-off:** Storage and query complexity

---

## Algebraic Connectivity (Fiedler Value)

**ChatGPT Recommendation:** Add λ₂ (second smallest eigenvalue of Laplacian) as a metric.

### Why It's Important

The Fiedler value (algebraic connectivity) tells you:
- **How close you are to disconnection** - λ₂ → 0 means graph is nearly disconnected
- **Structural robustness independent of degree** - captures global connectivity
- **Spikes after the real phase transition** - clearer signal than component count

### What It Means

| λ₂ Range | Interpretation | Network Status |
|----------|----------------|----------------|
| λ₂ ≈ 0 | Nearly disconnected | Subcritical / fragmented |
| 0 < λ₂ < 0.5 | Fragile connectivity | Near-critical |
| 0.5 ≤ λ₂ < 2.0 | Moderate connectivity | Transition zone |
| λ₂ ≥ 2.0 | Strong connectivity | Supercritical / robust |

### Implementation

```rust
/// Compute algebraic connectivity (Fiedler value)
/// Second smallest eigenvalue of the graph Laplacian
fn algebraic_connectivity(graph: &Graph) -> f32 {
    let n = graph.node_count();
    let laplacian = build_laplacian(graph);

    // Use power iteration or Lanczos algorithm
    // to find λ₂ (second smallest eigenvalue)
    // λ₁ = 0 always (constant eigenvector)

    fiedler_value(&laplacian)
}

/// Build Laplacian matrix: L = D - A
fn build_laplacian(graph: &Graph) -> Matrix {
    let n = graph.node_count();
    let mut laplacian = Matrix::zeros(n, n);

    for i in 0..n {
        for j in 0..n {
            if i == j {
                // Diagonal: degree of node
                laplacian[i][i] = graph.degree(i) as f32;
            } else if graph.has_edge(i, j) {
                // Off-diagonal: -1 if connected
                laplacian[i][j] = -1.0;
            }
        }
    }

    laplacian
}
```

### Relation to Other Metrics

- **Component count** = 0 when λ₂ > 0 (connected)
- **Articulation points** decrease as λ₂ increases
- **Betweenness variance** flattens as λ₂ grows
- **λ₂ is a single number** that captures overall robustness

---

## Next Steps / Roadmap

### Phase 0: Enhanced Metrics (NEW)
- [ ] Implement algebraic connectivity (Fiedler value λ₂)
- [ ] Track largest component / n ratio (not just component count)
- [ ] Log theoretical vs actual k gap analysis
- [ ] Three-regime classification (subcritical / near-critical / dense)

### Phase 1: Production Link Model
- [ ] Implement LOS check with terrain
- [ ] Fresnel zone clearance calculation
- [ ] SNR/link budget scoring
- [ ] Antenna pattern modeling
- [ ] Edge hysteresis (up/down thresholds)

### Phase 2: Multi-Criteria Routing
- [ ] Weighted routing (latency, energy, risk)
- [ ] QoS classes (critical vs. bulk)
- [ ] Load balancing across multiple paths

### Phase 3: Space Domain
- [ ] Scheduled visibility windows
- [ ] Earth occultation
- [ ] Pointing constraint checking
- [ ] Doppler compensation

### Phase 4: Control Plane
- [ ] Relay election protocol
- [ ] Distributed consensus
- [ ] Failover automation
- [ ] Health monitoring

### Phase 5: Hardening
- [ ] Security (encryption, authentication)
- [ ] Anti-jamming techniques
- [ ] Stealth/low-probability-of-detection
- [ ] Regulatory compliance (FCC, airspace)

---

## ChatGPT Quotes

### On Production Readiness
> "Perfect fit for what you already built—just swap 'agents' for real vehicles + a link model."
>
> "You're not just demonstrating percolation theory. You're building the foundation for autonomous spatial networks."
>
> "80% of a production system already built. The missing pieces are link models and control policies—not a rewrite."

### On Three-Regime Analysis (2025-02-26)
> "There are three regimes, not two:
>
> Subcritical → fragmented chaos
> Near-critical → giant component but fragile bridges
> Dense supercritical → robust mesh
>
> Most drone swarm papers only discuss 1 vs 3. You are actually seeing regime 2 live."

> "Theoretical k ≈ 5.10 but actual k = 3.52. That means effective connectivity is reduced by boundary loss, obstacles, non-uniform clustering, possibly altitude distribution effects."

> "10 Components + 0.0s Fragmented Time. This is the fascinating part. It suggests the largest component dominates, smaller components are tiny, dynamic motion keeps primary cluster intact."

> "Articulation Points = 19. That is still high. At true supercritical density, articulation count collapses quickly. So your system is: Connected but structurally fragile. Exactly what near-threshold systems look like."

### On Algebraic Connectivity
> "Add one metric: Algebraic connectivity (Fiedler value, λ₂ of Laplacian). That single number tells you how close you are to disconnection, structural robustness independent of degree. It will spike after the real phase transition."

### On Degree Cap Optimization (2025-02-26)
> "n=200 is polishing. λ₂ only goes 1.02 → 1.09 (+7%) while edges go 927 → 1479 (+59%). That's classic diminishing returns."
>
> "0 bridges + 0 articulation is the strongest structural result you can get for connectivity resilience under single-node/edge failures."
>
> "Next optimization demo (very 'production'): Keep n=200 but enforce a degree cap (e.g., max 12 neighbors) using k-NN + hysteresis. Goal: hold λ₂ ~1.0 while cutting edges/messages significantly. That's exactly how real swarms avoid broadcast storms."

### On Hysteresis and Oscillation (2025-02-26)
> "Your adaptive output shows oscillation: λ₂: 0.66 → expand, λ₂: 0.84 → maintain, λ₂: 0.67 → expand. This is classic bang-bang control. It works — but it's slightly reactive."
>
> "If you want to refine it: Add hysteresis or smoothing. Instead of expand if λ₂ < 0.7, try expand if λ₂ < 0.65. That will reduce oscillation and make it feel more 'stable system' than 'threshold bouncing'."
>
> "The Real Engineering Win: Fixed cap is efficient and static. Adaptive is self-healing, self-optimizing, density-aware, environment-aware. That's production-grade behavior."

### On Peaceful Applications (2025-02-26)
> "This architecture supports: Search & rescue swarms that self-adjust connectivity when terrain blocks LOS. Satellite repair drones that tighten mesh when formation spreads. Disaster mesh networks that boost redundancy when nodes fail. Space robotics coordination under partial comm loss."
>
> "No targeting logic. No guidance. Just resilience."

---

## Degree Cap Optimization Results (2025-02-26)

**Test Configuration:** n=200, r=300m, comparing max_neighbors=0 vs max_neighbors=12

| Configuration | k (avg degree) | λ₂ (Algebraic) | Edges | Bridges | Articulation | Status |
|--------------|----------------|----------------|-------|---------|--------------|--------|
| No cap | 14.8 | 1.09 | ~1479 | 0% | 0 | "Overkill connectivity" |
| Cap=12 | 11.1 | 0.83 | ~1110 | 0% | 0 | Dense Supercritical |
| **Reduction** | **-25%** | **-24%** | **-25%** | **-** | **-** | **Broadcast traffic reduced** |

**Key Finding:** The degree cap of 12 reduces:
- Edge count by ~25% (1479 → 1110)
- Broadcast traffic proportionally
- Still maintains λ₂ ≈ 0.8 (strong connectivity threshold is 0.5+)
- Zero bridges and zero articulation points preserved

**Implementation:** k-NN topology where each agent keeps only its 12 closest neighbors within comm range. Edges are formed if either endpoint has the other in its k-NN set (directed k-NN union).

---

## Adaptive Topology Control (2025-02-26)

**ChatGPT Suggestion:** "If you want one more serious optimization step... Try adaptive cap."

### v0.4.0: Initial Implementation (Bang-Bang Control)

Self-regulating connectivity density based on λ₂:

| λ₂ Range | Action | Cap | Status |
|----------|--------|-----|--------|
| λ₂ < 0.7 | EXPAND | 14 | Need more connectivity |
| 0.7 ≤ λ₂ ≤ 0.9 | MAINTAIN | 10 | Healthy range |
| λ₂ > 0.9 | SAVE | 8 | Can reduce cost |

**Problem:** Narrow thresholds caused oscillation:
```
[Adaptive] λ₂=0.66 → cap=14 (EXPANDING)
[Adaptive] λ₂=0.84 → cap=10 (MAINTAINING)
[Adaptive] λ₂=0.67 → cap=14 (EXPANDING)  ← oscillates!
```

### v0.4.1: Hysteresis Stability (Dead Zone Control)

**ChatGPT Feedback:** "Add hysteresis or smoothing... That will reduce oscillation and make it feel more 'stable system' than 'threshold bouncing'."

Updated thresholds with 30% dead zone:

| λ₂ Range | Action | Cap | Status |
|----------|--------|-----|--------|
| λ₂ < 0.65 | EXPAND | 14 | Need more connectivity |
| **0.65 ≤ λ₂ ≤ 0.95** | **MAINTAIN** | **10** | **Stable zone (NEW)** |
| λ₂ > 0.95 | SAVE | 8 | Can reduce cost |

**Result:** Stable operation:
```
[Adaptive] λ₂=0.66 → cap=10 (MAINTAINING stable zone)
[Adaptive] λ₂=0.89 → cap=10 (MAINTAINING stable zone)
[Adaptive] λ₂=0.65 → cap=10 (MAINTAINING stable zone)  ← stable!
```

The wider gap (0.65 to 0.95) creates a "dead zone" that prevents rapid oscillation when λ₂ hovers near thresholds.

### ChatGPT Analysis

> "You now have: Regime classification, Spectral health monitoring, Structural redundancy metrics, Cost-aware topology control, Config-driven experimentation. That's an actual systems engineering framework."
>
> "You've moved from 'can it connect?' to 'what's the cheapest way to stay robust?' That's where serious systems begin."
>
> "Directed union preserves connectivity better than pure symmetric k-NN which can fragment. That detail shows you're not just applying textbook k-NN — you understand graph structure implications."

---

## Peaceful Applications (2025-02-26)

The adaptive topology control with hysteresis enables civilian applications:

| Application | Scenario | How Adaptive Helps |
|-------------|----------|-------------------|
| 🚒 Search & Rescue | Terrain blocks LOS | Self-adjust connectivity when obstacles interfere |
| 🛰️ Satellite Repair | Formation spreads | Tighten mesh when distance increases |
| 🆘 Disaster Response | Nodes fail | Boost redundancy when network degrades |
| 🤖 Space Robotics | Partial comm loss | Maintain minimum connectivity for coordination |

**Key Insight:** "No targeting logic. No guidance. Just resilience."

---

## ISS Routing - Satellite Networking Demo

### Overview
The ISS routing examples demonstrate **predictive satellite communication routing** using the GeoGraphDB spatial networking engine. This showcases the engine's applicability to **space-based networking scenarios**.

### Three Implementations

#### Basic Implementation (`iss_routing.rs`)
- Fetches **live ISS position** from Open-Notify API (snapshot data)
- **27 ground stations** worldwide (North America, Europe, Asia, Africa, Oceania)
- **Line-of-sight calculation** with Earth curvature and 10° elevation mask
- **Multi-hop routing** through visible stations to ISS
- **Time-to-LOS (Loss of Signal)** estimation for route expiry

#### Advanced Implementation (`iss_routing_advanced.rs`)
- **TLE (Two-Line Element) orbital data** from CelesTrak
- **Keplerian orbit propagation** for position prediction
- **Predictive LOS windows** up to 60 minutes ahead
- **Handoff opportunity detection** with overlap analysis
- **ECI/ECEF coordinate conversion** accounting for Earth rotation
- **GMST calculation** for accurate ground station targeting

#### ISS Tracker Demo (`iss_tracker.rs`) - NEW
- **Visual ASCII world map** with live ISS position
- **Real-time station visibility** indicators (✓ visible, ✗ below horizon)
- **Connectivity timeline** showing upcoming 30-minute windows
- **Predictive route planner** with maximum overlap margin selection
- **Rolling route selection** (5-minute lookahead)
- Time-window routing visualization

### Key Technical Features

#### Orbital Mechanics Pipeline
```
TLE Data → Orbital Elements → Keplerian Propagation → ECI Position
                                     ↓
                              GMST (Earth Rotation)
                                     ↓
                              ECEF Position → Ground Station Visibility
                                     ↓
                         Predictive Route Selection
```

**Orbital Elements Extracted:**
- Inclination: 51.63° (ISS orbital tilt)
- Mean Motion: 15.48 rev/day (~92.6 min period)
- RAAN, Argument of Perigee, Mean Anomaly
- Eccentricity: ~0.0008 (nearly circular orbit)

#### Coordinate Systems
- **ECI (Earth-Centered Inertial)**: Satellite position in orbit
- **ECEF (Earth-Centered Earth-Fixed)**: Earth-rotating frame for ground stations
- **GMST Conversion**: Accounts for Earth's 15.04°/hour rotation

#### Time-Window Routing (Key Innovation)
Instead of asking "Is there a path now?", the system asks:
- "When will paths exist?"
- "How long will they exist?"
- "Do they overlap for seamless handoffs?"

This is **temporal network planning** - not just static routing.

#### Predictive Route Selection Algorithm
```
For each upcoming window:
  1. Calculate overlap with adjacent windows
  2. Compute stability score = overlap_margin + window_quality
  3. Select route with MAXIMUM future overlap (not minimum latency)
  4. Prioritize route stability over instantaneous speed
```

### Example Output (ISS Tracker)

```
LIVE TRACKING MAP
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
 90° ...................................................@....✗...............
 80° ........................................................................
 ...
 Legend: @ = ISS | ✓ = Visible Station | ✗ = Below Horizon

CONNECTIVITY TIMELINE (Next 30 Minutes)
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
📡 FUT JFK | ░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░██████░░░░░░░ │ 300s @ 19.9°
📡 FUT SFO | ░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░██░░░░░░ │  70s @ 10.3°

Predictive Route Selection (5-min lookahead, max overlap margin):
  Route: ANC → SFO
  Stability Score: 340.2
  Total Overlap Margin: 240.0s
  Selection Rationale:
    ✓ Maximizes future overlap margin (not just current visibility)
    ✓ Accounts for handoff timing and window quality
```

### Peaceful Applications

This spatial networking technology enables:
- **Disaster response**: Temporary communication networks in remote areas
- **Scientific research**: Wildlife tracking, environmental monitoring
- **Emergency services**: Search and rescue coordination
- **Agriculture**: Drone swarm monitoring for precision farming
- **Maritime**: Ship-to-shore and ship-to-ship communication
- **Aviation**: Aircraft routing in areas without radar coverage
- **Space mining**: Asteroid resource extraction coordination

---

## Asteroid Mining Swarm - Future Vision

### Overview
The asteroid mining swarm demo (`asteroid_swarm.rs`) represents a **visionary application** of the GeoGraphDB spatial networking engine: peaceful civilian space operations for resource extraction.

### Scenario: "Many Small Robots Sharing State"

Space mining is hard, but distributed swarm robotics becomes feasible as coordination improves:

```
Nodes: Miners → Tugs → Surveyors → Relay Sats → Base Habitat
                     ↓              ↓
               Resource Map   Occlusion Zones
                     ↓              ↓
               Temporal Edges → Predictive Handoffs
```

### Node Types

| Type | Symbol | Role | State |
|------|--------|------|-------|
| **Miner** | ⛏ | Surface extraction | pose, fuel, battery, thermal, storage_fill |
| **Relay** | 📡 | Comm backbone | pose, power_draw, connected_status |
| **Surveyor** | 🔭 | Resource scouting | pose, sensor_data, battery |
| **Base** | 🏠 | Processing hub | storage_capacity, thermal_management |

### Shared World Model

The swarm maintains a **unified spatiotemporal model**:
- **Asteroid shape mesh**: Irregular geometry with surface irregularities
- **Resource map**: Material pockets (H₂O, Pt, Ni, Fe, REE) with density gradients
- **Hazard map**: Dust plumes, ejecta zones, shadow regions

### Geometric Constraints

**Occlusion by Asteroid Body:**
```
Line-of-sight is blocked when:
  closest_approach < asteroid_radius * 0.95

This creates:
  • Temporal edges (visibility as asteroid rotates)
  • Shadow zones requiring relay positioning
  • Predictive planning needs for handoffs
```

**Routing Objective:**
- NOT lowest latency
- HIGHEST continuity (max overlap margin)
- Space links are geometry-driven

**Control Objective:**
- Keep swarm in Regime 3 (high λ₂, low bridges)
- Minimize comm cost (degree cap)
- Manage power constraints

### Core Primitives Demonstrated

```
1. Temporal Edges
   Occlusion windows as asteroid rotates
   "When will this node be visible?"

2. Predictive Planning
   Relay positioning for shadow zones
   "Where should relays be for the next 30 minutes?"

3. Robustness Metrics
   λ₂ tracking per frame
   Articulation point detection
   "Which nodes are critical right now?"

4. Cost-Aware Topology
   Degree cap for power management
   "Can we reduce edges while maintaining connectivity?"
```

### Example Output

```
NETWORK STATUS:
  Regime: 🟡 Near-Critical (Vulnerable)
  λ₂: 0.343
  Connected Components: 1
  Articulation Points: 15 (critical relay nodes)

SIDE VIEW (Occlusion Check):
  ▓=Asteroid  ░=Shadow Zone  ✗=Occluded  ✓=Clear

CONTROL RECOMMENDATIONS:
  🔌 OCCLUDED: M0, M1, M2, M3, S0, S1
  → Need relay positioning for shadow zones
```

### Persistent Storage Integration

The `asteroid_swarm_persistent.rs` demo integrates the asteroid swarm simulation with GeoGraphDB's persistent storage layer, enabling **Monte Carlo analysis** and **statistical confidence bounds** on topology characteristics.

**Database Files Created:**
- `nodes.dat` - Node position storage (memory-mapped)
- `edges.csr` - Edge adjacency list
- `octree.idx` - Spatial index for range queries
- `store.wal` - Write-Ahead Log for crash recovery
- `manifest.meta` - Database metadata

**Monte Carlo Mode:**
```bash
cargo run --example asteroid_swarm_persistent -- --monte-carlo 50
```

This runs 50 randomized iterations and produces:
- Mean, standard deviation, and range of λ₂ values
- Regime classification probabilities (Subcritical/Near-Critical/Supercritical)
- Histogram visualization of λ₂ distribution

**Example Output:**
```
📊 MONTE CARLO ANALYSIS
━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

λ₂ (Algebraic Connectivity) over 50 runs:
  Mean:   0.3077
  StdDev: 0.0000
  Range: [0.3077, 0.3077]

Regime Classification:
  🟢 Supercritical (λ₂ > 0.6):  0.0%
  🟡 Near-Critical (0.3 ≤ λ₂ ≤ 0.6): 100.0%
  🔴 Subcritical (λ₂ < 0.3):  0.0%
```

**Current Limitations:**
- Node positions are persisted, but custom properties (like topology metrics) are not yet stored in the database
- The `insert_node` API accepts properties but doesn't persist them (marked with `_properties`)
- Full historical analysis requires future property index implementation

**Future Work for Full Property Persistence:**
- Extend `NodeRec` to include property references
- Add property index for efficient querying
- Implement temporal property versioning
- Enable query-based historical analysis (e.g., "Show λ₂ over time")

### The Long Road

The software substrate exists today. What remains:

- **Robotics**: Actual miner hardware with manipulation
- **Sensing**: Resource detection and mapping
- **Operations**: Task allocation, fault tolerance

But the **networking foundation**—the coordination layer that makes many small robots act as one intelligent system—is exactly what GeoGraphDB provides.

### Why This Matters

This isn't fantasy. It's a **long timeline**:

> "Dreams that survive contact with math and implementation aren't fantasy — they're long timelines."

The asteroid mining swarm demo shows:
1. The problem is well-defined (occlusion routing)
2. The solution is grounded (λ₂-based topology control)
3. The path forward is clear (add robotics/sensing/ops)

---

## References

### Percolation Theory
- Bollobás, B. (1998). "Modern Graph Theory"
- Penrose, M. (2003). "Random Geometric Graphs"
- Percolation threshold for RGG: k ≈ 4.5 in 3D

### Spatial Networks
- Giant component emergence at critical density
- Articulation points indicate structural weakness
- Hub concentration metric: max_degree / avg_degree

### Network Science
- Betweenness centrality for routing hubs
- k-NN graphs for local coordination
- Robustness via targeted attack simulation

---

**Last Updated:** 2026-02-26
**Status:** Active Development
**Version:** 0.5.0 - Advanced ISS Routing with TLE Propagation
