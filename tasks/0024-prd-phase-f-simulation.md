# PRD: Phase F - Simulation & Prediction

## PRD ID: 0024
## Parent PRD: 0018 (4D Spacetime Upgrade)
## Phase: F (Simulation)
## Timeline: Weeks 11-12
## Dependencies: Phase E (0023) Complete

## Introduction/Overview

Phase F implements temporal inference and simulation capabilities, enabling the system to fill temporal gaps, predict future states, and run what-if scenarios. This phase completes the 4D spacetime upgrade with predictive and counterfactual analysis tools.

## Goals

1. Implement TIS (Temporal Inference Stitching) for gap filling
2. Implement Δ-SIM (Delta Simulation Engine) for what-if analysis
3. Support multiple inference methods (linear, Kalman, GP)
4. Enable future state prediction
5. Provide simulation isolation and rollback

## Functional Requirements

### FR-F1: Temporal Inference Stitching (TIS)

#### FR-F1.1: Inference Methods
```rust
enum InferenceMethod {
    Linear,                    // Linear interpolation
    Affine,                    // Affine transformation
    Kalman { Q: Matrix, R: Matrix },  // Kalman filter
    UKF,                       // Unscented Kalman Filter
    GP { kernel: RBFKernel },  // Gaussian Process
}

struct RBFKernel {
    length_scale: f64,
    variance: f64,
}
```

#### FR-F1.2: Prediction API
```rust
fn predict(
    node_id: NodeId,
    t_query: i64,
    method: InferenceMethod,
    constraints: Vec<Constraint>,
) -> Result<InferredState>

struct InferredState {
    pose: (f64, f64, f64),
    confidence: f32,
    error_bounds: (f64, f64, f64),
}

enum Constraint {
    Wall { plane: Plane },
    SpeedCap { max_speed: f64 },
    ForbiddenRegion { bounds: Bounds },
}
```

#### FR-F1.3: Interpolation
- MUST use historical samples: [t₀, t₁, ..., tₙ]
- MUST compute state at t_query where tᵢ < t_query < tᵢ₊₁
- MUST enforce constraints during interpolation
- MUST return error bounds/confidence

#### FR-F1.4: Extrapolation
- MUST predict future state at t_query > tₙ
- MUST use dynamics model if available
- MUST provide confidence decay with prediction horizon
- MUST enforce physical constraints

### FR-F2: Delta Simulation Engine (Δ-SIM)

#### FR-F2.1: Simulation Setup
```rust
struct SimulationConfig {
    from: (i64, BranchId),     // Starting point
    deltas: Vec<DeltaEvent>,   // Proposed changes
    horizon: i64,              // Simulation duration
    ruleset: RuleSet,          // Dynamics rules
    dt: i64,                   // Time step
}

struct DeltaEvent {
    t: i64,
    node: NodeId,
    change: NodeDelta,
}

enum NodeDelta {
    SetPose(f64, f64, f64),
    SetAttr(String, Json),
    AddEdge(NodeId, f32),
    RemoveEdge(NodeId),
}
```

#### FR-F2.2: Simulation Workflow
```rust
fn simulate(
    config: SimulationConfig,
) -> Result<SimulationReport>

struct SimulationReport {
    sim_branch: BranchId,
    outcomes: Vec<Outcome>,
    metrics: SimMetrics,
}

struct Outcome {
    t: i64,
    state: Snapshot,
    deviations: Vec<Deviation>,
}
```

**Workflow**:
1. Fork branch: `b_sim = fork(from {t0, B})`
2. Apply delta events at specified times
3. Evolve state using rules/dynamics
4. Collect outcomes at intervals
5. Optionally promote or discard

#### FR-F2.3: Dynamics Rules
```rust
type DynamicsRule = Box<dyn Fn(&Node, f64) -> NodeDelta>;

struct RuleSet {
    rules: Vec<DynamicsRule>,
    interval: i64,  // Rule application frequency
}
```
- MUST support physics-based rules (gravity, friction, etc.)
- MUST support learned models
- MUST support domain-specific constraints

#### FR-F2.4: Isolation & Rollback
- MUST ensure no writes leak to source branch
- MUST support `discard(b_sim)` to rollback
- MUST support `promote(b_sim → B)` to commit changes

### FR-F3: What-If Analysis

#### FR-F3.1: Scenario Comparison
```rust
fn compare_scenarios(
    baseline: BranchId,
    alternatives: Vec<BranchId>,
    metrics: Vec<MetricFn>,
) -> Result<ComparisonReport>

type MetricFn = Box<dyn Fn(&Snapshot) -> f64>;

struct ComparisonReport {
    baseline_metrics: Vec<f64>,
    alternative_metrics: Vec<Vec<f64>>,
    statistical_tests: Vec<TestResult>,
}
```

#### FR-F3.2: Impact Analysis
- MUST compare final states across branches
- MUST identify divergence points
- MUST quantify impact of delta events

### FR-F4: Performance & Optimization

#### FR-F4.1: Incremental Simulation
- MUST cache intermediate states
- MUST support resume from checkpoint
- MUST avoid recomputing unchanged subtrees

#### FR-F4.2: Parallel Simulation
- MUST support running multiple scenarios in parallel
- MUST use thread pool for independent branches
- MUST aggregate results

## Non-Functional Requirements

- Linear interpolation: <10μs per query
- Kalman/UKF: <100μs per step
- GP inference: <1ms per query (with 100 training points)
- Simulation: <10s for 1000-step evolution
- Fork overhead: <500ms
- Memory: O(horizon * |nodes|) per simulation

## Acceptance Criteria

- [ ] TIS interpolation error ≤ ε on synthetic trajectories
- [ ] TIS respects all constraint types
- [ ] Δ-SIM isolation: no leaks to source branch
- [ ] Δ-SIM produces deterministic results (same inputs → same outputs)
- [ ] What-if comparisons identify key differences
- [ ] Multiple inference methods work correctly
- [ ] Simulation can be promoted back to main branch
- [ ] Performance targets met
- [ ] Integration tests cover end-to-end workflows
- [ ] Zero quality violations

## Dependencies

- Phase D: Fork/promote for simulation branches
- Phase B: G4-A*, HBFS for analyzing simulation results
- Phase A: TEB for simulation history
- External: Linear algebra library (nalgebra)
- Optional: ML library for GP (smartcore, linfa)

## Testing Strategy

### Unit Tests
- Linear/affine interpolation accuracy
- Kalman filter convergence
- GP posterior computation
- Constraint enforcement
- Dynamics rule application

### Integration Tests
- End-to-end: setup → simulate → analyze
- Multi-scenario comparison
- Promote simulation back to main
- Error bounds validation

### Property Tests
- Interpolation between samples returns exact values at sample points
- Extrapolation uncertainty increases with horizon
- Simulation determinism (same seed → same result)
- Constraint satisfaction (no points outside allowed region)

### Benchmarks
- Interpolation latency (all methods)
- Simulation throughput (steps/sec)
- Scalability (nodes vs performance)
- Memory usage (horizon vs RAM)

## Open Questions

1. Which GP kernel should be default? (RBF, Matern, etc.)
2. Should we support stochastic simulations (Monte Carlo)?
3. How to handle simulation divergence (chaos)?
4. What is the maximum practical simulation horizon?
5. Should we support distributed simulation across nodes?

## Use Cases

### Use Case 1: Gap Filling
- Sensor data has missing samples at [t₁, t₂, ..., tₖ]
- Use TIS to interpolate missing poses
- Verify constraints satisfied throughout

### Use Case 2: Future Prediction
- Current time: t_now
- Predict state at t_future = t_now + Δt
- Use for motion planning or resource allocation

### Use Case 3: Counterfactual Analysis
- "What if we had taken action A at time t?"
- Fork branch, apply delta, simulate
- Compare outcomes vs actual history

### Use Case 4: Scenario Planning
- Run N simulations with different parameters
- Identify robust strategies (good in most scenarios)
- Quantify risk (variance across scenarios)

---

**Document Status**: Draft
**Created**: 2025-11-06
**Depends On**: PRD-0023
**Completes**: 4D Spacetime Upgrade (PRD-0018)
