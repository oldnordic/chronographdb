# PRD: Phase D - Multiverse Branch Registry

## PRD ID: 0022
## Parent PRD: 0018 (4D Spacetime Upgrade)
## Phase: D (Branches)
## Timeline: Weeks 7-8
## Dependencies: Phase C (0021) Complete

## Introduction/Overview

Phase D implements the Multiverse Branch Registry (MBR), enabling parallel timeline management. Users can snapshot states, fork alternate timelines, and selectively promote changes back to the main timeline. This enables simulation, testing, and development workflows without affecting production data.

## Goals

1. Implement snapshot/fork/promote operations
2. Support branch lineage tracking and visualization
3. Enable cross-branch queries
4. Provide space-efficient storage via TEB references
5. Support merge conflict resolution

## Functional Requirements

### FR-D1: Snapshot Operations

#### FR-D1.1: Create Snapshot
```rust
fn snapshot(
    name: String,
    at_t: i64,
    branch: BranchId,
) -> Result<SnapshotId>
```
- MUST capture immutable state at time t
- MUST reference TEB segments (no full copy)
- MUST store metadata: `{name, branch, t, epoch}`

#### FR-D1.2: List Snapshots
```rust
fn list_snapshots(branch: Option<BranchId>) -> Vec<SnapshotMetadata>
```

### FR-D2: Fork Operations

#### FR-D2.1: Fork from Snapshot
```rust
fn fork(
    from: SnapshotId,
    new_branch: String,
) -> Result<BranchId>
```
- MUST create new branch with parent relationship
- MUST initialize tip_epoch from snapshot epoch
- MUST enable independent evolution

#### FR-D2.2: Fork from (t, B)
```rust
fn fork_at(
    at_t: i64,
    from_branch: BranchId,
    new_branch: String,
) -> Result<BranchId>
```
- MUST materialize snapshot at t if needed
- MUST establish parent link

### FR-D3: Promote Operations

#### FR-D3.1: Promote with Policy
```rust
enum PromotePolicy {
    Whitelist(Vec<NodeId>),
    Blacklist(Vec<NodeId>),
    Resolver(Box<dyn Fn(Conflict) -> Resolution>),
}

fn promote(
    src_branch: BranchId,
    dst_branch: BranchId,
    window: (i64, i64),
    policy: PromotePolicy,
) -> Result<PromoteReport>
```
- MUST merge changes from src to dst
- MUST respect time window
- MUST apply policy for conflict resolution
- MUST maintain consistency

#### FR-D3.2: Conflict Detection
```rust
enum Conflict {
    SameNodeModified { node_id: NodeId, src_version: Version, dst_version: Version },
    CausalViolation { src_deps: Vec<NodeId>, missing_in_dst: Vec<NodeId> },
}

enum Resolution {
    TakeSrc,
    TakeDst,
    Merge(NodeRec),
    Abort,
}
```

### FR-D4: Lineage Queries

#### FR-D4.1: Branch Ancestry
```rust
fn lineage(branch: BranchId) -> Vec<BranchId>
```
- MUST return path from branch to root
- MUST maintain topological order

#### FR-D4.2: Branch DAG Visualization
```rust
fn branch_dag() -> BranchGraph

struct BranchGraph {
    nodes: Vec<BranchMetadata>,
    edges: Vec<(BranchId, BranchId)>,  // parent → child
}
```

### FR-D5: Cross-Branch Queries

#### FR-D5.1: Query with Branch Context
- All query APIs MUST accept optional `branch` parameter
- DEFAULT: branch = "main"
- MUST enforce visibility based on ancestry

## Non-Functional Requirements

- Fork operation: <500ms
- Promote: <5s for 10K nodes
- Snapshot: <100ms (reference-based, no copy)
- Cross-branch query overhead: <20%

## Acceptance Criteria

- [ ] Snapshot/fork/promote working end-to-end
- [ ] Fork isolation: changes don't leak between branches
- [ ] Promote detects and resolves conflicts correctly
- [ ] Lineage queries return correct ancestry
- [ ] Cross-branch queries respect visibility
- [ ] Space efficiency: snapshots use TEB references
- [ ] Integration tests cover common workflows
- [ ] Zero quality violations

## Dependencies

- Phase C: Causal edges for dependency tracking
- Phase A: TEB for efficient snapshot storage
- TC-MVCC branch metadata

## Testing Strategy

- Fork/promote without conflicts
- Fork/promote with conflicts (all resolution types)
- Cross-branch queries with complex ancestry
- Space usage: verify no full copies
- Concurrent fork/promote operations

---

**Created**: 2025-11-06
**Next Phase**: Phase E (Reasoning)
