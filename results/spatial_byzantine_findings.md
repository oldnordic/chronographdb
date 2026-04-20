# Spatial Byzantine Fault Tolerance - Findings

## Experiment

Tested whether SPATIAL DISTRIBUTION of Byzantine nodes affects consensus, not just count.

## Hypothesis

In a spatially-partitioned swarm:
- **Clustered** Byzantine nodes may have LESS impact (contained to one region)
- **Distributed** Byzantine nodes may have MORE impact (affect all regions)
- Octree structure could create natural fault isolation

## Method

Tested 6 placement strategies with 100 drones, 40-50% Byzantine:
1. **Random** - Uniform random (baseline)
2. **Clustered** - Grouped in one octant
3. **Distributed** - Spread evenly across octants
4. **Edge** - At partition boundaries
5. **Core** - At swarm center
6. **Shell** - In outer shell

## Results

### At 40% Byzantine (below failure boundary)
All strategies: **100% consensus** ✅

### At 50% Byzantine (at failure boundary)
All strategies: **58.3% consensus** ❌

### Varying communication range (100-300m)
No significant difference between strategies.

## Key Finding

**Spatial distribution does NOT affect consensus in flat majority voting.**

The 50% cliff is universal regardless of where Byzantine nodes are positioned.

## Why?

1. **Global majority voting** - Every node's vote counts equally, position doesn't matter
2. **Well-mixed network** - Even with limited comm range, network stays connected enough
3. **Node mobility** - Drones move during simulation, blurring initial distribution

## Implication

To make spatial distribution matter, you need **spatially-aware consensus**:

- **Octree-based quorums**: Each octant votes, then aggregate
- **Spatial weighting**: Nearby nodes have higher weight
- **Hierarchical consensus**: Local consensus first, then global

This proves the original insight: **changing the model** is required for spatial advantages.

## Next Steps

Implement spatially-aware voting:
```
for each octant:
    local_consensus = majority_vote(nodes_in_octant)
global_consensus = majority_vote(local_consensus_per_octant)
```

This would make clustered Byzantine nodes less impactful (they dominate one octant but lose others).

---
*Experiment conducted 2026-02-28*
*GeoGraphDB Spatial Consensus Research*
