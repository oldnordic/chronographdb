# Layered Byzantine Fault Tolerance Hardening

> Defense in depth for GeoGraphDB space-probe mode and swarm robotics

## Overview

Instead of chasing one "magic" BFT algorithm, we harden the system in **seven defensive layers**. Each layer catches attacks that slip through the previous one. The design prioritizes **determinism**, **bounded resources**, and **graceful degradation** for embedded/space environments.

---

## Layer 1: Tighten Identity and Trust

### 1.1 Per-Node Cryptographic Identity
```rust
pub struct NodeIdentity {
    node_id: Uuid,                    // Unique identifier
    public_key: Ed25519PublicKey,     // 32 bytes
    role: NodeRole,                   // DRONE, BASE_STATION, SATELLITE
    issued_at: Timestamp,
    expires_at: Timestamp,
}
```

### 1.2 Signed State Updates
Every telemetry update carries:
- **Payload**: Position, velocity, timestamp
- **Signature**: Ed25519 over payload hash
- **Sequence**: Monotonic counter (u64)
- **Nonce**: Per-session unique value

```rust
pub struct SignedTelemetry {
    pub node_id: Uuid,
    pub sequence: u64,              // Monotonic counter
    pub timestamp: Timestamp,
    pub payload: TelemetryPayload,
    pub signature: [u8; 64],        // Ed25519 signature
}
```

### 1.3 Replay Protection
```rust
pub struct ReplayWindow {
    node_id: Uuid,
    last_sequence: u64,             // Last accepted sequence
    window: BitVec<1024>,           // Recent sequence window
    max_future_skew: Duration,      // Reject messages "from the future"
}
```

**Rules:**
- Reject if `sequence <= last_sequence - WINDOW_SIZE`
- Reject if `sequence > last_sequence + MAX_FUTURE_SKEW`
- Track seen sequences in bit window
- Window slides forward on valid messages

---

## Layer 2: Bound Bad Behavior Early

### 2.1 Physical Constraints (Kinematic Bounds)
```rust
pub struct KinematicBounds {
    pub max_velocity: f32,          // m/s (e.g., 30 m/s for drone)
    pub max_acceleration: f32,      // m/s²
    pub max_turn_rate: f32,         // rad/s
    pub max_climb_rate: f32,        // m/s
}

impl KinematicBounds {
    pub fn is_plausible(&self, prev: &State, current: &State, dt: Duration) -> bool {
        let velocity = (current.position - prev.position).magnitude() / dt.as_secs_f32();
        if velocity > self.max_velocity {
            return false; // IMPOSSIBLE: Exceeds physical limit
        }
        
        let accel = (current.velocity - prev.velocity).magnitude() / dt.as_secs_f32();
        if accel > self.max_acceleration {
            return false; // IMPOSSIBLE: Exceeds thrust capability
        }
        
        true
    }
}
```

### 2.2 Spatial Plausibility Checks
```rust
pub struct SpatialValidator {
    pub max_position_jump: f32,     // Max meters between updates
    pub max_altitude: f32,          // Ceiling for operational area
    pub min_altitude: f32,          // Floor (ground, sea level)
    pub geofence: Option<Geofence>, // Operational boundary
}
```

### 2.3 Timestamp Drift Bounds
```rust
pub struct ClockValidator {
    pub max_drift_ms: i64,          // Max local vs remote clock difference
    pub ntp_sync_threshold: Duration,
}

impl ClockValidator {
    pub fn is_timestamp_valid(&self, remote_ts: Timestamp, received_at: Timestamp) -> bool {
        let drift = (received_at - remote_ts).abs();
        drift < self.max_drift_ms
    }
}
```

### 2.4 Neighbor Consistency
```rust
pub struct NeighborConsistencyCheck {
    /// If my neighbor claims position P, but I see them at P',
    /// flag if |P - P'| > TOLERANCE
    pub visibility_tolerance: f32,  // meters
    
    /// Minimum number of agreeing witnesses for position claim
    pub min_corroboration: usize,
}
```

---

## Layer 3: Weighted Trust, Not Binary Trust

### 3.1 Reputation System
```rust
pub struct ReputationEntry {
    pub node_id: Uuid,
    pub trust_score: f32,           // 0.0 (untrusted) to 1.0 (fully trusted)
    pub confidence: f32,            // Statistical confidence in score
    pub last_update: Timestamp,
    
    // Violation counters
    pub kinematic_violations: u32,
    pub timestamp_violations: u32,
    pub signature_failures: u32,
    pub consistency_violations: u32,
    pub total_messages: u64,
}
```

### 3.2 Trust Decay and Recovery
```rust
pub struct TrustDecayConfig {
    pub decay_rate: f32,            // Trust lost per violation
    pub recovery_rate: f32,         // Trust gained per valid message
    pub quarantine_threshold: f32,  // Below this = quarantined
    pub ban_threshold: f32,         // Below this = banned
    
    /// Asymptotic recovery: harder to regain full trust after violations
    pub violation_memory: f32,      // Decay factor for violation history
}
```

### 3.3 Trust Weighted Voting
```rust
pub fn weighted_vote(votes: &[(Uuid, Vote, f32)]) -> ConsensusResult {
    let total_trust: f32 = votes.iter().map(|(_, _, t)| t).sum();
    let weighted_sum: f32 = votes.iter()
        .map(|(_, vote, trust)| vote.to_f32() * trust)
        .sum();
    
    let threshold = total_trust * 0.67; // 2/3 majority
    
    if weighted_sum > threshold {
        ConsensusResult::Accept
    } else if weighted_sum < -threshold {
        ConsensusResult::Reject
    } else {
        ConsensusResult::Undecided
    }
}
```

---

## Layer 4: Harden Consensus for Embedded Swarms

### 4.1 Fast Local Control + Slow Trust Update
```rust
pub enum ControlMode {
    /// Local sensor fusion, no consensus delay
    FastLocal {
        max_latency_us: u64,
    },
    
    /// Consensus on critical decisions
    SlowConsensus {
        min_corroboration: usize,
        timeout_ms: u64,
    },
}
```

**Rule**: Flight control never blocks on consensus. Use last-known-good trust scores for local decisions.

### 4.2 K-of-N Corroboration
```rust
pub struct CorroborationRequirement {
    /// For obstacle detection: need 3-of-5 drones to agree
    pub obstacle_k: usize,
    pub obstacle_n: usize,
    
    /// For target tracking: need 2-of-3
    pub target_k: usize,
    pub target_n: usize,
    
    /// For position anomaly: need 4-of-6
    pub position_k: usize,
    pub position_n: usize,
}
```

### 4.3 Leaderless Recovery
```rust
pub enum RecoveryMode {
    /// Normal operation with elected leader
    LeaderBased { leader: Uuid },
    
    /// Leader is suspect, use gossip + reputation
    Leaderless {
        min_trust_for_participation: f32,
        gossip_rounds: usize,
    },
    
    /// Network partitioned, operate on local consensus
    Partitioned {
        partition_id: Uuid,
        known_neighbors: Vec<Uuid>,
    },
}
```

---

## Layer 5: Deterministic Timing

### 5.1 Fixed-Size Message Formats
```rust
#[repr(C, packed)]
pub struct FixedTelemetryPacket {
    pub header: [u8; 8],            // Magic + version
    pub node_id: [u8; 16],          // UUID
    pub sequence: u64,              // Monotonic counter
    pub timestamp_ns: i64,          // Unix timestamp nanoseconds
    pub position: [f32; 3],         // x, y, z
    pub velocity: [f32; 3],         // vx, vy, vz
    pub signature: [u8; 64],        // Ed25519
} // Total: 128 bytes (cache line friendly)
```

### 5.2 Bounded Queues / Ring Buffers
```rust
pub struct BoundedMessageQueue<const N: usize> {
    buffer: [FixedTelemetryPacket; N],
    head: AtomicUsize,
    tail: AtomicUsize,
}

impl<const N: usize> BoundedMessageQueue<N> {
    pub fn try_push(&self, msg: FixedTelemetryPacket) -> Result<(), QueueFull> {
        // Lock-free, wait-free for single producer
        // O(1) bounded time
    }
}
```

### 5.3 No Heap Allocation in Hot Path
```rust
// GOOD: Stack allocated, deterministic
pub fn process_packet(&mut self, packet: &FixedTelemetryPacket) -> Result<(), Error> {
    let mut state = self.state_buffer.get_mut()?; // Pre-allocated
    *state = packet.into();
    Ok(())
}

// BAD: Heap allocation, non-deterministic
pub fn process_packet_bad(&self, packet: &FixedTelemetryPacket) -> Result<(), Error> {
    let state = Box::new(packet.into()); // ALLOCATES - nondeterministic time
    self.states.push(state);
    Ok(())
}
```

### 5.4 WCET Budgets
```rust
pub struct VerificationBudget {
    pub signature_verify_us: u64,   // Ed25519 verify: ~50µs on 200MHz
    pub kinematic_check_us: u64,    // ~5µs
    pub replay_check_us: u64,       // ~2µs
    pub total_budget_us: u64,       // Must complete within this
}

pub fn verify_with_budget(
    packet: &FixedTelemetryPacket,
    budget: &VerificationBudget,
) -> Result<VerificationResult, BudgetExceeded> {
    let start = timestamp_us();
    
    // Each check monitors remaining budget
    let sig_result = verify_signature(packet, budget.remaining(start))?;
    let kin_result = check_kinematic(packet, budget.remaining(start))?;
    let replay_result = check_replay(packet, budget.remaining(start))?;
    
    Ok(VerificationResult {
        signature: sig_result,
        kinematic: kin_result,
        replay: replay_result,
    })
}
```

---

## Layer 6: Improved Recovery

### 6.1 State Snapshots + Rollback Window
```rust
pub struct CheckpointManager<const N: usize> {
    /// Circular buffer of recent states
    snapshots: [StateSnapshot; N],
    
    /// Current snapshot index
    current: AtomicUsize,
    
    /// How far back we can roll
    rollback_window: Duration,
}

impl<const N: usize> CheckpointManager<N> {
    pub fn create_snapshot(&self, state: &SystemState) {
        let idx = self.current.fetch_add(1, Relaxed) % N;
        self.snapshots[idx] = StateSnapshot {
            timestamp: now(),
            state: state.clone(),
            hash: state.hash(),
        };
    }
    
    pub fn rollback_to(&self, timestamp: Timestamp) -> Option<StateSnapshot> {
        // Find closest snapshot before timestamp
        // Restore from there
    }
}
```

### 6.2 Trusted Neighbor Re-sync
```rust
pub struct ResyncProtocol {
    pub trusted_neighbors: Vec<Uuid>, // High-reputation nodes
    pub sync_items: Vec<SyncItem>,    // What we need to sync
}

impl ResyncProtocol {
    pub fn request_sync(&self) -> ResyncResult {
        // Query 3 trusted neighbors for their view
        // Take majority vote on conflicting data
        // Apply only verified updates
    }
}
```

### 6.3 Graceful Degradation
```rust
pub enum SystemMode {
    /// Full operation, all nodes trusted
    Normal,
    
    /// One or more nodes quarantined
    Degraded {
        quarantined: Vec<Uuid>,
        reduced_capacity: f32,      // % of normal
    },
    
    /// Multiple partitions, limited coordination
    Partitioned {
        partition_count: usize,
        inter_partition_links: Vec<(Uuid, Uuid)>,
    },
    
    /// Only local sensors, no network trust
    Survival,
}
```

---

## Layer 7: Attack Testing

### 7.1 Attack Test Matrix

| Attack Type | Injection Method | Expected Defense |
|-------------|------------------|------------------|
| Message Spoofing | Forge sender identity | Signature verification rejects |
| Replay Attack | Resend old valid message | Sequence number + window rejects |
| Delay Storm | Buffer and release late | Timestamp drift detection |
| Drop Attack | Blackhole traffic | Missing sequence detection |
| Clock Skew | False timestamps | NTP sync + drift bounds |
| Collusion | 2+ malicious nodes agree | Requires >f colluders for 3f+1 |
| Sensor Spoof | Fake sensor data | Kinematic bounds catch |
| Comm Spoof | MITM on messages | Signature + replay protection |
| Sybil | Multiple fake identities | Identity registration required |
| Eclipse | Isolate node from honest | Neighbor consistency detects |

### 7.2 Byzantine Audit Harness
```rust
pub struct ByzantineTestHarness {
    pub honest_nodes: Vec<SimulatedNode>,
    pub byzantine_nodes: Vec<ByzantineActor>,
    pub network: SimulatedNetwork,
    pub metrics: AttackMetrics,
}

impl ByzantineTestHarness {
    pub fn inject_attack(&mut self, attack: AttackType, target: Uuid) {
        match attack {
            AttackType::MessageSpoof { fake_sender } => {
                // Forge packets from fake_sender
            }
            AttackType::Replay { original_sequence } => {
                // Re-send message with old sequence
            }
            AttackType::ClockSkew { offset_ms } => {
                // Manipulate timestamps
            }
            // ... more attacks
        }
    }
    
    pub fn measure_resilience(&self) -> ResilienceMetrics {
        // Detection rate, recovery rate, false positive rate
    }
}
```

---

## Implementation Roadmap

### Phase 1: Foundation (Week 1-2)
- [x] Sequence numbers and replay window
- [ ] Ed25519 signature integration
- [ ] Fixed-size message format
- [ ] Bounded ring buffer queue

### Phase 2: Validation (Week 3-4)
- [ ] Kinematic bounds checking
- [ ] Timestamp drift detection
- [ ] Neighbor consistency checks
- [ ] WCET budgeting

### Phase 3: Trust (Week 5-6)
- [ ] Reputation system
- [ ] Weighted voting
- [ ] Quarantine mechanism
- [ ] Trust decay/recovery

### Phase 4: Consensus (Week 7-8)
- [ ] K-of-N corroboration
- [ ] Fast/slow path separation
- [ ] Leaderless recovery
- [ ] Graceful degradation

### Phase 5: Hardening (Week 9-10)
- [ ] State snapshots
- [ ] Rollback mechanism
- [ ] Re-sync protocol
- [ ] Full attack test suite

---

## References

1. Castro & Liskov - Practical Byzantine Fault Tolerance (1999)
2. Veronese et al. - Efficient Byzantine Fault Tolerance (2011)
3. Driscoll et al. - Byzantine Fault Tolerance for Spacecraft (2003)
4. Rodrigues et al. - ASAP: Fast Consensus for Embedded Systems (2022)
