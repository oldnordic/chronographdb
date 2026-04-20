# The 4D Vision: Space-Time as a Unified Dimension

## The Core Concept

Traditional databases treat space and time separately:
- **Space (3D)**: x, y, z coordinates
- **Time**: A separate index or column

**GeoMetriDB 4D** treats them as a unified continuum:
- **4D Coordinate**: (x, y, z, t)
- **4D Distance**: Spatiotemporal proximity
- **4D Queries**: "What was near here 5 minutes ago?"

## The "Progression vs Regression" Framework

### Forward Progression (Normal Time)
```
T+0:   Drone at (0, 0, 10, now)
T+1s:  Drone at (1, 0, 10, now+1s)  → INSERT new position
T+2s:  Drone at (2, 0, 10, now+2s)  → INSERT new position
```
**Query**: "Where will I be in 10 seconds?" → Predictive pathfinding

### Backward Regression (Time Travel)
```
T+0:   Query: "What was at (50, 50, 10) 5 minutes ago?"
       → Temporal slice lookup
       → Return: Historical node state
```
**Query**: "What did this area look like yesterday?" → Forensic analysis

### The 4D Octree

Current (3D): 
- Subdivide space by x, y, z
- Query: "What's in this bounding box?"

Proposed (4D):
- Subdivide space-time by x, y, z, t
- Query: "What happened in this spatiotemporal volume?"

```
4D Octree Node:
┌─────────────────────────────────────┐
│  Spatial Bounds: (x1,y1,z1)-(x2,y2,z2) │
│  Temporal Bounds: [t1, t2)             │
│                                      │
│  Children (8 spatial × 2 temporal):   │
│  - Past-Upper-Left-Near               │
│  - Past-Upper-Left-Far                │
│  - Past-Upper-Right-Near              │
│  ...                                  │
│  - Future-Lower-Right-Far             │
└─────────────────────────────────────┘
```

## The "Time Cone" Query

Inspired by Einstein's light cone:

```
        Future Cone
           /\
          /  \
         /    \
        / HERE \
       /   &    \
      /   NOW    \
     /            \
    /______________\  Past Cone
```

**4D Query**: "What events can affect me now?"
- Must be in past cone (causally connected)
- Must be within spatial proximity
- Must be within temporal window

## Applications of 4D Thinking

### 1. Drone Collision Avoidance
```
4D Query: "Will any object's worldline intersect mine?"
- Check future cone for collision candidates
- Predictive, not reactive
- Causal safety guarantee
```

### 2. Swarm Consensus
```
4D Query: "What did the swarm agree on at T-5s?"
- Temporal regression to consensus point
- Spatial localization to relevant agents
- Unified 4D query instead of separate space+time
```

### 3. Forensic Analysis
```
4D Query: "Show me everything that happened in this region yesterday"
- Temporal slice: yesterday
- Spatial slice: region of interest
- Single 4D range query
```

### 4. Predictive Caching
```
4D Query: "What will I need in the next 30 seconds?"
- Forward progression along planned trajectory
- Pre-load spatial chunks in future cone
- Zero-latency navigation
```

## Implementation Path

### Phase 1: Temporal Slices (Current)
- LSTS (Log-Structured Temporal Storage)
- Separate temporal index
- Query: Space first, then time filter

### Phase 2: Unified 4D Index
- Extend Octree with temporal dimension
- 16 children per node (8 spatial × 2 temporal)
- Query: Unified spatiotemporal range

### Phase 3: Causal 4D
- Light-cone indexing
- Causality-aware queries
- "What can affect me?" vs "What's nearby?"

## The 4D Distance Metric

Current (3D Euclidean):
```
d = √(Δx² + Δy² + Δz²)
```

Proposed (4D Spatiotemporal):
```
d₄ = √(Δx² + Δy² + Δz² + (c·Δt)²)

Where c = "speed of relevance"
- High c: Time matters less (infrastructure)
- Low c: Time matters more (fast-moving objects)
```

## Research Questions

1. **Temporal Granularity**: How fine-grained should the time dimension be?
   - Milliseconds for drones?
   - Seconds for vehicles?
   - Minutes for infrastructure?

2. **Entropy Direction**: Time has an arrow (past → future)
   - Optimize for forward queries (prediction)
   - Allow backward queries (forensics)
   - Different indexing strategies?

3. **Causality vs Correlation**: 
   - "Near in 4D" ≠ "Causally connected"
   - Should we index causality separately?

4. **Storage Explosion**:
   - Every node state at every timestamp?
   - Delta encoding between temporal versions?
   - Compression strategies?

## The Grand Vision

**GeoMetriDB as a "Space-Time Database"**

Not just:
- "A graph database with spatial indexing"

But:
- "A 4D database where space and time are peers"
- "Query the universe as a 4D manifold"
- "Navigate the light cone"

## Related Work

- **R-trees with Time**: Mostly 2D+time, not true 4D
- **Bitemporal Databases**: Transaction time vs valid time (not spatial)
- **Spatiotemporal DBs**: Usually separate indices
- **GeoMetriDB 4D**: Unified 4D indexing (novel?)

## Next Steps

- [ ] Literature review on 4D indexing
- [ ] Prototype 16-child octree
- [ ] Benchmark temporal queries
- [ ] Explore "causal indexing" concept

---

*"Time is the fourth dimension, but most databases treat it as a second-class citizen. What if space and time were true peers?"*
