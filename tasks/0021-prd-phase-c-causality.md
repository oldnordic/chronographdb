# PRD: Phase C - Causality & Reasoning

## PRD ID: 0021
## Parent PRD: 0018 (4D Spacetime Upgrade)
## Phase: C (Causality)
## Timeline: Weeks 5-6
## Dependencies: Phase B (0020) Complete

## Introduction/Overview

Phase C implements causal reasoning capabilities, allowing the system to understand and query cause-effect relationships between events in the spacetime graph. The Causal Arrow Generator (CAG-1) synthesizes Causal edges from event streams and domain rules, enabling "why?" queries and root cause analysis.

## Goals

1. Implement CAG-1 for automatic causal edge generation
2. Create explain-why API for causal chain discovery
3. Enforce causal DAG invariants (acyclicity)
4. Support configurable causal rules
5. Enable root cause analysis workflows

## Functional Requirements

### FR-C1: Causal Arrow Generator (CAG-1)

#### FR-C1.1: Event Stream Input
```rust
struct CausalEvent {
    actor: String,
    action: String,
    target: NodeId,
    ts: i64,
    context: HashMap<String, String>,
}
```

#### FR-C1.2: Causal Rules
```rust
type CausalRule = Box<dyn Fn(&CausalEvent, &CausalEvent) -> Option<f32>>;

struct CausalRuleSet {
    rules: Vec<CausalRule>,
    window: i64,  // Max time difference for causality
}
```
- MUST support temporal ordering: `ei.ts < ej.ts`
- MUST check compatibility: `compatible(ei, ej)`
- MUST enforce window: `|ei.ts - ej.ts| < window`
- MUST compute causal score from domain rules

#### FR-C1.3: Edge Generation
- MUST create Causal edges when rules match
- MUST assign weight = causal score
- MUST link: `ei.target → ej.target`
- MUST detect and reject cycles

#### FR-C1.4: DAG Enforcement
- MUST use topological sort to detect cycles
- MUST reject edges that create cycles
- MUST maintain acyclicity invariant

### FR-C2: Explain-Why API

#### FR-C2.1: Query Interface
```rust
fn explain_why(
    event: NodeId,
    window: i64,
    max_depth: usize,
) -> Result<CausalChain>

struct CausalChain {
    events: Vec<NodeId>,
    edges: Vec<EdgeId>,
    scores: Vec<f32>,
}
```

#### FR-C2.2: Implementation
- MUST traverse causal edges backwards from event
- MUST respect time window
- MUST rank paths by cumulative causal score
- MUST return top-k causal chains

### FR-C3: Causal Density Metrics
- MUST track: `causal_density = |causal_edges| / |all_edges|`
- MUST compare against expected density from rules
- MUST detect anomalies (too few or too many causal edges)

## Non-Functional Requirements

- Cycle detection: <100ms for 10K edges
- Explain-why: <500ms for typical queries
- Rule evaluation: <10μs per event pair
- Memory: O(V+E) for DAG representation

## Acceptance Criteria

- [ ] CAG-1 generates causal edges from event streams
- [ ] Cycle detection rejects all back-edges
- [ ] Explain-why returns valid causal chains
- [ ] Causal density matches rule expectations
- [ ] Integration with G4-A* and HBFS
- [ ] Zero quality violations

## Dependencies

- Phase B: G4-A*, HBFS for causal path queries
- Phase A: TEB for event log storage
- Edge store with EdgeKind::Causal support

---

**Created**: 2025-11-06
**Next Phase**: Phase D (Branches)
