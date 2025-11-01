# GeoGraphDB: Core Algorithms

This document outlines five novel algorithms designed specifically for a 3D-native graph database. These algorithms leverage geometric properties to achieve superior performance and enable new types of queries.

---

### ALG-1 — G3-A*: Geometric–Graph A* with Online Multi-Objective Cost

**Goal:** Find the shortest path that respects both semantic graph costs and 3D geometry (e.g., stay near a region, avoid certain chunks).

**Cost Function:** For an edge `e=(u,v)`, the cost is a weighted sum of semantic, geometric, and contextual factors:
`C(e) = λ₁ * w_edge(e) + λ₂ * ||p(u) - p(v)||² + λ₃ * φ_chunk(e)`

- `w_edge(e)`: The semantic weight of the edge.
- `||p(u) - p(v)||²`: The squared Euclidean distance between the 3D positions of nodes `u` and `v`.
- `φ_chunk(e)`: A penalty or cost associated with traversing a specific chunk/voxel.

**Heuristic:** The A* heuristic `h(x)` is the Euclidean distance to the target, scaled by a factor `α ≤ 1` to ensure admissibility.
`h(x) = α * ||p(x) - p(t)||²`

**Online Learning:** The weights `λ` can be updated online using an Exponentiated Gradient method, allowing the cost function to adapt to workload patterns.

**Complexity:** `O((V+E)logV)` with a binary heap.

**Why it's powerful:** The definition of the "best path" becomes dynamic, balancing traditional edge semantics with real-world 3D motion. The system learns and adapts to what "best" means for a given application.

---

### ALG-2 — VFBFS: Voxel-Frontier BFS with Morton Ordering

**Goal:** Improve the cache performance of a standard Breadth-First Search (BFS) by maximizing spatial locality.

**Method:** The BFS frontier (the set of nodes to visit next) is bucketed by the voxel each node belongs to. These buckets are then processed in **Morton order** (a Z-order curve), which ensures that nodes that are close together in 3D space are processed sequentially.

**Guarantee:** This preserves the level-by-level optimality of a classic BFS, as the reordering only happens within a single level of the search.

**Complexity:** `O(V+E)`. While the asymptotic complexity is the same as BFS, the constant factor improvements from cache locality are significant in practice.

**Why it's powerful:** It keeps the CPU cache "hot" by ensuring memory access patterns follow a spatially coherent path, dramatically reducing cache misses.

---

### ALG-3 — OAKN: Octree-Accelerated k-Hop-Within-Radius

**Goal:** Efficiently answer queries like: "Find all nodes up to `k` hops away from a starting node `s`, but only within a spherical radius `R`."

**Method:** This algorithm uses the Octree to massively prune the search space. Before traversing an edge, it checks the Octree cells involved. If a cell is entirely outside the query sphere, all nodes and edges within that cell are ignored.

**Pruning Math:** An Octree cell with diagonal `d` and center distance `D` from the query center can be pruned if `D - d/2 > R`.

**Complexity:** `O(n_cells * log(n) + m_kept)`, where `n_cells` is the number of intersected cells and `m_kept` is the number of edges within those cells.

**Why it's powerful:** Neighborhood queries, which are fundamental to many graph algorithms, become exceptionally fast by eliminating large, irrelevant sections of the graph based on simple geometric checks.

---

### ALG-4 — D3-kNN: Dynamic 3D k-NN Maintenance

**Goal:** Maintain an approximate k-Nearest-Neighbor (k-NN) graph as nodes are inserted, deleted, or updated in the main graph.

**Method:** Instead of recomputing the entire k-NN graph on every change, this algorithm maintains a sparse, incremental Delaunay triangulation or a Bounding Volume Hierarchy (BVH). The k-NN graph is derived from local cells in this structure, and updates use lazy revalidation.

**Complexity:** Expected update time is `O(log n)` (amortized) for well-behaved data distributions. Query time is `O(log n + k)`.

**Why it's powerful:** A high-quality, up-to-date k-NN graph is an invaluable asset for seeding traversals, performing clustering, and enabling nearest-hub routing, without the cost of full recalculation.

---

### ALG-5 — SSRS-3D: Spatial-Submodular Representative Set for Graph Summarization

**Goal:** Select a small, representative subset of nodes `S` from the full graph `V` that minimizes information loss, considering both graph topology and spatial distribution.

**Objective Function:** A submodular function `F(S)` is defined to balance graph coverage and spatial coverage:
`F(S) = Σ_{v∈V} max_{s∈S} (β * κ_graph(v,s) + (1-β) * e^(-||p(v)-p(s)||²/σ²))`

- `κ_graph(v,s)`: A measure of graph-based similarity or connectivity between `v` and `s`.
- The exponential term measures spatial proximity.

**Method:** A simple greedy algorithm provides a `(1 - 1/e)` approximation guarantee, which is a very strong theoretical result.

**Why it's powerful:** It provides a theoretically sound way to create fast, high-quality graph summaries, which are essential for map-reduce style analytics, building cache hierarchies, and selecting anchors for visualization.
