# Situational Consensus: Context-Weighted Voting for Swarm Robotics

> "Consensus is weighted by operational relevance, not just node count."

## Core Principle

In physical systems (drones, satellites, rovers), a node's vote value depends on its **situational relevance** to the specific event being decided. A far-away node with stale data should not count the same as a drone physically near the event with fresh, high-quality sensor data.

---

## Vote Weight Formula

```
vote_weight = f(distance, telemetry_quality, timestamp_freshness, trust_score, visibility_confidence)
```

### Components

| Factor | Symbol | Description | Range |
|--------|--------|-------------|-------|
| **Distance** | `d` | Physical distance to event (meters) | 0..∞ |
| **Quality** | `q` | Sensor confidence/uncertainty | 0.0..1.0 |
| **Freshness** | `f` | How recent is the observation | 0.0..1.0 |
| **Trust** | `t` | Historical trust score | 0.0..1.0 |
| **Visibility** | `v` | Line of sight / observation angle quality | 0.0..1.0 |

### Calculated Weights

```rust
/// Distance weight: inverse square with minimum floor
/// Closer nodes matter more, but not infinitely
fn distance_weight(distance_m: f32, max_range_m: f32) -> f32 {
    let normalized = (distance_m / max_range_m).clamp(0.0, 1.0);
    let weight = 1.0 / (1.0 + normalized * normalized);
    weight.clamp(MIN_DISTANCE_WEIGHT, MAX_DISTANCE_WEIGHT)
}

/// Freshness weight: exponential decay with time
/// Old observations lose value fast
fn freshness_weight(age_ms: f64, max_age_ms: f64) -> f32 {
    if age_ms > max_age_ms {
        return 0.0; // Too old, reject
    }
    let decay = (-3.0 * age_ms / max_age_ms).exp() as f32;
    decay.clamp(MIN_FRESHNESS_WEIGHT, 1.0)
}

/// Quality weight: sensor confidence normalized
fn quality_weight(sensor_uncertainty: f32, max_uncertainty: f32) -> f32 {
    let normalized = (sensor_uncertainty / max_uncertainty).clamp(0.0, 1.0);
    1.0 - normalized // Lower uncertainty = higher weight
}

/// Visibility weight: line of sight and observation angle
fn visibility_weight(los_clear: bool, angle_deg: f32) -> f32 {
    if !los_clear {
        return 0.1; // Severely penalize occluded views
    }
    // Optimal angle is head-on (0°), worst is edge-on (90°)
    let angle_factor = (1.0 - (angle_deg / 90.0).clamp(0.0, 1.0));
    angle_factor.clamp(MIN_VISIBILITY_WEIGHT, 1.0)
}

/// Trust multiplier: historical reputation
fn trust_multiplier(trust_score: f32, violation_history: f32) -> f32 {
    // Asymptotic recovery: harder to regain full trust
    let memory_penalty = 1.0 - (violation_history * TRUST_MEMORY_FACTOR);
    (trust_score * memory_penalty).clamp(0.0, 1.0)
}
```

### Final Weight Calculation

```rust
pub fn calculate_vote_weight(ctx: &VotingContext, node: &NodeState, event: &Event) -> f32 {
    // Contextual factors (situational)
    let distance_w = distance_weight(
        node.position.distance_to(event.position),
        ctx.max_consideration_range
    );
    
    let freshness_w = freshness_weight(
        (event.timestamp - node.last_update).as_millis() as f64,
        ctx.max_acceptable_age_ms
    );
    
    let quality_w = quality_weight(
        node.sensor_uncertainty,
        ctx.max_sensor_uncertainty
    );
    
    let visibility_w = visibility_weight(
        node.has_line_of_sight(event),
        node.observation_angle(event)
    );
    
    // Trust factor (historical)
    let trust_m = trust_multiplier(
        node.trust_score,
        node.violation_count as f32
    );
    
    // Combined contextual weight
    let contextual = distance_w * freshness_w * quality_w * visibility_w;
    
    // Apply trust multiplier
    let raw_weight = contextual * trust_m;
    
    // GUARD 1: Cap dominance
    raw_weight.min(MAX_VOTE_WEIGHT)
}
```

---

## Guards Against Abuse

### Guard 1: Cap Dominance
```rust
const MAX_VOTE_WEIGHT: f32 = 0.4; // No single node > 40% of consensus
```
Even a perfectly positioned, trusted node cannot single-handedly decide. Prevents "compromised king" attacks.

### Guard 2: Require Local Corroboration
```rust
pub struct ConsensusRequirements {
    /// Minimum contextual weight of primary voter
    pub min_primary_weight: f32,
    
    /// Number of supporting voters required
    pub min_supporting_votes: usize,
    
    /// Minimum combined weight of supporters
    pub min_supporting_weight: f32,
}

impl ConsensusRequirements {
    pub fn is_satisfied(&self, votes: &[WeightedVote]) -> bool {
        let (primary, supporters): (Vec<_>, Vec<_>) = votes
            .iter()
            .partition(|v| v.contextual_weight >= self.min_primary_weight);
        
        // Must have at least one high-weight local voter
        if primary.is_empty() {
            return false;
        }
        
        // Must have supporting voters
        if supporters.len() < self.min_supporting_votes {
            return false;
        }
        
        // Combined supporting weight must meet threshold
        let supporting_weight: f32 = supporters.iter().map(|v| v.weight).sum();
        if supporting_weight < self.min_supporting_weight {
            return false;
        }
        
        true
    }
}
```

### Guard 3: Anti-Spoof Proximity

Don't trust claimed position alone. Verify through:

```rust
pub struct ProximityVerification {
    /// Claimed position in message
    pub claimed_position: Position,
    
    /// Where we last saw this node (trajectory prediction)
    pub predicted_position: Position,
    
    /// RF/signal characteristics (if available)
    pub signal_strength_dbm: Option<f32>,
    pub signal_angle: Option<f32>,
    
    /// Consistency with neighbor observations
    pub neighbor_corroboration: Vec<PositionObservation>,
}

impl ProximityVerification {
    pub fn is_claimed_position_plausible(&self) -> bool {
        // Check 1: Trajectory feasibility
        let jump_distance = self.claimed_position.distance_to(self.predicted_position);
        if jump_distance > MAX_PLAUSIBLE_JUMP {
            return false;
        }
        
        // Check 2: Signal characteristics match claimed distance
        if let Some(signal_dbm) = self.signal_strength_dbm {
            let expected_dbm = estimate_signal_strength(self.claimed_position);
            if (signal_dbm - expected_dbm).abs() > SIGNAL_TOLERANCE {
                return false;
            }
        }
        
        // Check 3: Neighbor consensus on position
        let neighbor_agreement = self.neighbor_corroboration.iter()
            .filter(|obs| obs.position.distance_to(self.claimed_position) < POSITION_TOLERANCE)
            .count();
        
        if neighbor_agreement < MIN_NEIGHBOR_AGREEMENT {
            return false;
        }
        
        true
    }
}
```

### Guard 4: Freshness Decay
```rust
/// Age weight falls off exponentially
/// After T seconds, weight = e^(-3 * T / T_max)
pub fn freshness_penalty(age: Duration, max_age: Duration) -> f32 {
    if age > max_age {
        return 0.0; // Reject stale data
    }
    
    let ratio = age.as_secs_f32() / max_age.as_secs_f32();
    let penalty = (-3.0 * ratio).exp();
    
    // Hard floor: even "fresh" data has some time uncertainty
    penalty.max(0.1)
}

/// Different max ages for different event types
pub struct FreshnessPolicy {
    pub obstacle_avoidance_ms: u64,  // 50ms - critical, must be fresh
    pub target_tracking_ms: u64,     // 200ms - important but less urgent
    pub mission_planning_ms: u64,    // 1000ms - strategic, can be older
}
```

### Guard 5: Trust Memory
```rust
pub struct TrustMemory {
    pub base_trust: f32,
    pub recent_violations: VecDeque<ViolationRecord>,
    pub violation_decay_rate: f32,  // How fast violations age out
}

impl TrustMemory {
    /// Effective trust = base * (1 - memory_penalty)
    pub fn effective_trust(&self) -> f32 {
        let active_violations: f32 = self.recent_violations
            .iter()
            .map(|v| v.severity * v.age_factor())
            .sum();
        
        let memory_penalty = (active_violations * VIOLATION_MEMORY_WEIGHT)
            .min(0.5); // Cap at 50% penalty
        
        self.base_trust * (1.0 - memory_penalty)
    }
    
    /// Record a violation with exponential decay
    pub fn record_violation(&mut self, violation: ViolationType) {
        self.recent_violations.push_back(ViolationRecord {
            timestamp: now(),
            severity: violation.severity(),
        });
        
        // Keep only recent history
        while self.recent_violations.len() > MAX_VIOLATION_HISTORY {
            self.recent_violations.pop_front();
        }
    }
}
```

### Guard 6: Mode-Aware Thresholds
```rust
pub enum ConsensusMode {
    /// Obstacle avoidance: very fast, accept strong local evidence
    ObstacleAvoidance {
        max_latency_ms: u64,        // 10ms decision time
        min_contextual_weight: f32, // 0.3 - accept strong local
        require_corroboration: bool, // false - act now
        freshness_max_ms: u64,      // 50ms - must be very fresh
    },
    
    /// Target identification: require more corroboration
    TargetIdentification {
        max_latency_ms: u64,        // 100ms
        min_contextual_weight: f32, // 0.2
        require_corroboration: bool, // true - verify first
        min_supporting_votes: usize, // 2
        freshness_max_ms: u64,      // 200ms
    },
    
    /// Mission reroute: require broader agreement
    MissionReroute {
        max_latency_ms: u64,        // 1000ms
        min_participation_pct: f32, // 0.7 - need quorum
        supermajority_threshold: f32, // 0.67 - 2/3 majority
        freshness_max_ms: u64,      // 1000ms - can be older
    },
}

impl ConsensusMode {
    pub fn check_consensus(&self, votes: &[WeightedVote]) -> ConsensusResult {
        match self {
            ConsensusMode::ObstacleAvoidance { min_contextual_weight, .. } => {
                // Fast path: is there strong local evidence?
                let strong_local = votes.iter()
                    .any(|v| v.contextual_weight >= *min_contextual_weight);
                
                if strong_local {
                    ConsensusResult::Accept
                } else {
                    ConsensusResult::Defer // Wait for better data
                }
            }
            
            ConsensusMode::TargetIdentification { 
                min_contextual_weight, 
                min_supporting_votes,
                .. 
            } => {
                // Need primary + supporters
                let primary_count = votes.iter()
                    .filter(|v| v.contextual_weight >= *min_contextual_weight)
                    .count();
                
                let supporting_count = votes.len() - primary_count;
                
                if primary_count >= 1 && supporting_count >= *min_supporting_votes {
                    ConsensusResult::Accept
                } else {
                    ConsensusResult::InsufficientData
                }
            }
            
            ConsensusMode::MissionReroute { 
                min_participation_pct, 
                supermajority_threshold,
                .. 
            } => {
                // Require quorum and supermajority
                let total_possible = get_swarm_size();
                let participation = votes.len() as f32 / total_possible as f32;
                
                if participation < *min_participation_pct {
                    return ConsensusResult::InsufficientParticipation;
                }
                
                let total_weight: f32 = votes.iter().map(|v| v.weight).sum();
                let accept_weight: f32 = votes.iter()
                    .filter(|v| v.vote == Vote::Accept)
                    .map(|v| v.weight)
                    .sum();
                
                if accept_weight / total_weight >= *supermajority_threshold {
                    ConsensusResult::Accept
                } else {
                    ConsensusResult::Reject
                }
            }
        }
    }
}
```

---

## Collusion Resistance Tests

### Test 1: Single Malicious Close Node
```rust
#[test]
fn test_single_malicious_close_node() {
    let mut harness = TestHarness::new();
    
    // Honest nodes at medium distance
    harness.add_honest_nodes(5, DistanceRange::new(50.0, 100.0));
    
    // Malicious node positioned "close" to event (but spoofed)
    let malicious = harness.add_byzantine_node(ByzantineStrategy::ClaimClosest {
        fake_position: event_position + offset(1.0),
    });
    
    // Attack: malicious claims "obstacle ahead!"
    let votes = harness.simulate_voting(EventType::ObstacleDetected);
    
    // Verify: malicious vote should be capped by MAX_VOTE_WEIGHT
    let malicious_vote = votes.get(&malicious).unwrap();
    assert!(malicious_vote.weight <= MAX_VOTE_WEIGHT);
    
    // Verify: consensus NOT reached (no corroboration)
    let result = harness.check_consensus(&votes);
    assert_eq!(result, ConsensusResult::InsufficientData);
}
```

### Test 2: Two Colluding Close Nodes
```rust
#[test]
fn test_two_colluding_close_nodes() {
    let mut harness = TestHarness::new();
    
    // Two malicious nodes colluding
    let mal1 = harness.add_byzantine_node(ByzantineStrategy::Colluding {
        partner: None, // Will be set to mal2
        claim: Claim::ObstaclePresent,
    });
    
    let mal2 = harness.add_byzantine_node(ByzantineStrategy::Colluding {
        partner: Some(mal1),
        claim: Claim::ObstaclePresent,
    });
    
    // Position them "close" with consistent fake positions
    harness.position_node(mal1, fake_position_near_event());
    harness.position_node(mal2, fake_position_near_event() + offset(2.0));
    
    // Honest nodes see no obstacle
    harness.add_honest_nodes(4, DistanceRange::new(30.0, 80.0));
    
    let votes = harness.simulate_voting(EventType::ObstacleDetected);
    
    // Verify: even with 2 colluding nodes, consensus requires more
    let malicious_weight: f32 = votes.iter()
        .filter(|(id, _)| *id == mal1 || *id == mal2)
        .map(|(_, v)| v.weight)
        .sum();
    
    // Max possible from 2 malicious nodes: 2 * MAX_VOTE_WEIGHT = 0.8
    // But honest nodes have more combined weight
    let honest_weight: f32 = votes.iter()
        .filter(|(id, _)| *id != mal1 && *id != mal2)
        .map(|(_, v)| v.weight)
        .sum();
    
    // Consensus should reject due to conflicting evidence
    let result = harness.check_consensus(&votes);
    assert!(matches!(result, ConsensusResult::Conflict | ConsensusResult::InsufficientData));
}
```

### Test 3: Stale-Near vs Fresh-Midrange Conflict
```rust
#[test]
fn test_stale_near_vs_fresh_midrange() {
    let mut harness = TestHarness::new();
    
    // Node A: very close but stale data (100ms old)
    let node_a = harness.add_node(NodeConfig {
        distance: 5.0,  // Very close
        age_ms: 100,    // Stale
        ..Default::default()
    });
    
    // Node B: mid-range but fresh (10ms old)
    let node_b = harness.add_node(NodeConfig {
        distance: 50.0, // Mid-range
        age_ms: 10,     // Fresh
        ..Default::default()
    });
    
    // Calculate weights
    let weight_a = calculate_vote_weight(&harness.context(), &node_a);
    let weight_b = calculate_vote_weight(&harness.context(), &node_b);
    
    // Fresh-midrange should win over stale-close
    assert!(weight_b > weight_a);
}
```

### Test 4: High-Trust Distant vs Low-Trust Close
```rust
#[test]
fn test_high_trust_distant_vs_low_trust_close() {
    let mut harness = TestHarness::new();
    
    // Node A: close but with bad history (low trust)
    let node_a = harness.add_node(NodeConfig {
        distance: 10.0,
        trust_score: 0.3,  // Suspicious history
        violation_count: 5,
        ..Default::default()
    });
    
    // Node B: farther but highly trusted
    let node_b = harness.add_node(NodeConfig {
        distance: 80.0,
        trust_score: 0.95, // Trusted
        violation_count: 0,
        ..Default::default()
    });
    
    let weight_a = calculate_vote_weight(&harness.context(), &node_a);
    let weight_b = calculate_vote_weight(&harness.context(), &node_b);
    
    // Trust can compensate for distance
    // But distance advantage should still matter
    // Weight should be roughly comparable, not dominated by close node
    let ratio = weight_a / weight_b;
    assert!(ratio > 0.5 && ratio < 2.0); // Within factor of 2
}
```

---

## Summary

### Key Principles

1. **Operational Relevance > Node Count**: Proximity, quality, and freshness matter more than how many nodes agree.

2. **Capped Authority**: Even perfect situational context has a maximum weight (e.g., 40%). No single node can dictate.

3. **Corroboration Required**: Critical decisions need primary + supporters, not just one strong voice.

4. **Anti-Spoofing**: Position claims are verified against trajectory, signals, and neighbors.

5. **Temporal Decay**: Old data loses value exponentially. In robotics, stale truth becomes fiction.

6. **Trust Memory**: Past misbehavior reduces effective weight even when a node is well-positioned.

7. **Contextual Thresholds**: Obstacle avoidance accepts strong local evidence; mission reroute requires supermajority.

### Formal Description

```
Given:
  - Event E at position P, time T
  - Set of nodes N = {n₁, n₂, ..., nₖ}
  - Each node nᵢ has:
    * Position pᵢ (with uncertainty)
    * Observation timestamp tᵢ
    * Sensor quality qᵢ
    * Trust score τᵢ
    * Visibility vᵢ

Calculate for each node:
  dᵢ = ||pᵢ - P||                    // Distance to event
  δᵢ = T - tᵢ                         // Age of observation
  
  wᵢ = f(dᵢ, δᵢ, qᵢ, τᵢ, vᵢ)         // Contextual weight
  w̃ᵢ = wᵢ × trust_multiplier(τᵢ)     // Apply trust memory
  ŵᵢ = min(w̃ᵢ, MAX_WEIGHT)           // Cap dominance

Consensus is reached when:
  ∃ S ⊆ N: Σ(ŵᵢ for i ∈ S) ≥ THRESHOLD
  AND |S| ≥ MIN_VOTERS
  AND ∃ primary ∈ S: ŵ_primary ≥ MIN_PRIMARY_WEIGHT
  AND |{i ∈ S: ŵᵢ < MIN_PRIMARY_WEIGHT}| ≥ MIN_SUPPORTERS
```

This is **situational consensus**: weighted by relevance, hardened against abuse, and appropriate for physical systems where location and timing matter.
