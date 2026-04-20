# Dual-Octree Spatial Join Design

**Date:** 2026-03-15
**Phase:** Phase 2 - Design

## 1. Current Implementation Analysis

### Files and Functions
- **Trait definition**: `src/engine/spatial/mod.rs:78-192` - `SpatialJoinEngine` trait
- **Naive implementation**: `src/lib.rs:1881-2043` - `impl SpatialJoinEngine for Store`
  - `spatial_join_distance`: Lines 1893-1956 - O(N×M) nested loops
  - `spatial_join_intersect`: Lines 1968-2042 - octree for bbox + O(N×M) loop
- **Octree structure**: `memoria_spatial_core/src/octree.rs`
  - `OctreeNode`: bounds, children, nodes
  - `BoundingBox`: intersects(), contains()
  - Existing query methods: query_sphere(), query_aabb()

### Current Algorithm (Naive)
```rust
// Distance join - O(|source| × |candidate|)
for left in source_entities:
    for right in candidate_entities:
        if distance(left, right) <= max_distance:
            emit_result(left, right)
```

## 2. Dual-Octree Algorithm Design

### Core Concept
Instead of comparing every source entity to every candidate, traverse both octrees simultaneously and prune branches where the bounding boxes cannot satisfy the predicate.

### Data Structures
```rust
/// A set of entities organized by an octree for efficient spatial join
pub struct OctreeIndexedSet {
    octree: &OctreeNode,
    entity_map: HashMap<u64, EntityVersion>,  // id -> entity for leaf lookup
}

/// Dual-octree traversal state
struct TraversalState<'a> {
    node_a: &'a OctreeNode,
    node_b: &'a OctreeNode,
}
```

### Distance Join Algorithm

```rust
fn dual_octree_distance_join(
    node_a: &OctreeNode,  // Source octree node
    node_b: &OctreeNode,  // Candidate octree node
    max_distance: f32,
    results: &mut Vec<SpatialJoinResult>,
) {
    // PRUNE: If bounding boxes are too far apart, skip entire subtrees
    let min_possible_distance = min_distance_between_boxes(&node_a.bounds, &node_b.bounds);
    if min_possible_distance > max_distance {
        return;  // No possible matches in these subtrees
    }

    // Both are leaves: check exact pairs
    if node_a.is_leaf() && node_b.is_leaf() {
        for left in &node_a.nodes {
            for right in &node_b.nodes {
                if left.id == right.id { continue; }  // Skip self
                let dist = distance(left, right);
                if dist <= max_distance {
                    results.push(SpatialJoinResult::with_distance(left, right));
                }
            }
        }
        return;
    }

    // Recurse: traverse children with spatial ordering
    // Strategy: iterate smaller node against larger node's children
    if node_a.is_leaf() || (!node_b.is_leaf() && node_a.nodes.len() < node_b.nodes.len()) {
        // node_a is smaller or both leaves (but we checked both-leaf above)
        // Iterate node_a's entities against node_b's children
        if let Some(children_b) = &node_b.children {
            for child_b in children {
                dual_octree_distance_join(node_a, child_b, max_distance, results);
            }
        }
    } else {
        // node_b is smaller or node_a has children
        if let Some(children_a) = &node_a.children {
            for child_a in children_a {
                dual_octree_distance_join(child_a, node_b, max_distance, results);
            }
        }
    }
}
```

### Min Distance Between Boxes
```rust
fn min_distance_between_boxes(a: &BoundingBox, b: &BoundingBox) -> f32 {
    // For each axis, calculate the gap between boxes (0 if they overlap)
    let dx = if a.max.x < b.min.x {
        b.min.x - a.max.x
    } else if a.min.x > b.max.x {
        a.min.x - b.max.x
    } else {
        0.0
    };

    let dy = if a.max.y < b.min.y {
        b.min.y - a.max.y
    } else if a.min.y > b.max.y {
        a.min.y - b.max.y
    } else {
        0.0
    };

    let dz = if a.max.z < b.min.z {
        b.min.z - a.max.z
    } else if a.min.z > b.max.z {
        a.min.z - b.max.z
    } else {
        0.0
    };

    (dx * dx + dy * dy + dz * dz).sqrt()
}
```

### Intersect Join Algorithm

```rust
fn dual_octree_intersect_join(
    node_a: &OctreeNode,
    node_b: &OctreeNode,
    query_bbox: &BoundingBox,
    results: &mut Vec<SpatialJoinResult>,
) {
    // PRUNE: If neither subtree intersects query_bbox, skip
    if !node_a.bounds.intersects(query_bbox) && !node_b.bounds.intersects(query_bbox) {
        return;
    }

    // PRUNE: If the two subtrees cannot intersect each other, skip
    if !node_a.bounds.intersects(&node_b.bounds) {
        return;
    }

    // Both leaves: check exact pairs
    if node_a.is_leaf() && node_b.is_leaf() {
        for left in &node_a.nodes {
            for right in &node_b.nodes {
                if left.id == right.id { continue; }
                if query_bbox.contains(right.position) || query_bbox.contains(left.position) {
                    results.push(SpatialJoinResult::without_distance(left, right));
                }
            }
        }
        return;
    }

    // Recurse with load balancing
    if node_a.is_leaf() || (!node_b.is_leaf() && estimated_cost(node_a) < estimated_cost(node_b)) {
        if let Some(children_b) = &node_b.children {
            for child_b in children_b {
                dual_octree_intersect_join(node_a, child_b, query_bbox, results);
            }
        }
    } else {
        if let Some(children_a) = &node_a.children {
            for child_a in children_a {
                dual_octree_intersect_join(child_a, node_b, query_bbox, results);
            }
        }
    }
}
```

### Self-Join Handling
For self-join (same set for source and candidate):
1. Use single octree traversal with id ordering to avoid duplicates
2. Only emit pairs where left.id < right.id
3. Alternative: traverse node_a's children against each other at internal nodes

```rust
fn dual_octree_self_join(
    node: &OctreeNode,
    max_distance: f32,
    results: &mut Vec<SpatialJoinResult>,
) {
    // PRUNE: If box is too small for any internal pairs, skip
    let box_size = node.bounds.size().length();
    if box_size < max_distance * 2.0 && node.is_leaf() {
        // Check all pairs within this leaf
        for i in 0..node.nodes.len() {
            for j in (i+1)..node.nodes.len() {
                let left = &node.nodes[i];
                let right = &node.nodes[j];
                let dist = distance(left, right);
                if dist <= max_distance {
                    results.push(SpatialJoinResult::with_distance(left, right));
                }
            }
        }
        return;
    }

    if let Some(children) = &node.children {
        // Join each child with itself
        for child in children.iter() {
            dual_octree_self_join(child, max_distance, results);
        }

        // Join different children with each other
        for i in 0..children.len() {
            for j in (i+1)..children.len() {
                dual_octree_distance_join(&children[i], &children[j], max_distance, results);
            }
        }
    }
}
```

## 3. Integration Design

### New Module Structure
```
src/engine/spatial/
  mod.rs           - Trait definition (existing)
  dual_octree.rs   - Dual-octree traversal implementation
```

### API Extension
```rust
impl SpatialJoinEngine for Store {
    fn spatial_join_distance(&self, ...) -> Result<Vec<SpatialJoinResult>> {
        // Build entity sets with temporal filtering
        // Call dual_octree_distance_join
    }

    fn spatial_join_intersect(&self, ...) -> Result<Vec<SpatialJoinResult>> {
        // Build entity sets
        // Call dual_octree_intersect_join
    }
}
```

### Temporal Filtering Integration
Before dual-octree join:
1. Filter source_ids by timestamp → source_entities
2. Filter candidate_ids by timestamp → candidate_entities
3. Build octrees from filtered entities (or use existing store octree with filtering)

Option A: Use store octree + post-filter
- Query store octree for candidate regions
- Filter results by temporal predicates
- Simpler but may scan more data

Option B: Build temporary octrees from filtered entities
- Higher upfront cost
- More precise pruning
- Better for large datasets

**Decision**: Use Option A for simplicity, optimize later if needed.

## 4. Correctness Guarantees

### No False Negatives
- Bounding box distance is a lower bound on actual point distance
- If min_box_distance > max_distance, no point pair can be within threshold
- Pruning is conservative

### No Duplicate Pairs (A,B) vs (B,A)
- Self-join: only emit when left.id < right.id
- Cross-join: maintain ordering convention (left from source, right from candidate)

### Deterministic Behavior
- Traverse children in fixed order (0-7)
- Process entities in storage order
- Results sorted by left.id then right.id

## 5. Complexity Analysis

| Scenario | Naive | Dual-Octree | Improvement |
|----------|-------|-------------|-------------|
| Uniform random | O(N×M) | O(N log M) | 10-100x |
| Clustered data | O(N×M) | O(N × k) where k = local density | 100-1000x |
| No overlap | O(N×M) | O(log N + log M) | 1000x+ |

## 6. Implementation Plan

1. Add `dual_octree.rs` with traversal functions
2. Add `min_distance_between_boxes()` to BoundingBox
3. Modify `Store::spatial_join_distance()` to use dual-octree
4. Modify `Store::spatial_join_intersect()` to use dual-octree
5. Keep naive implementation for correctness testing
6. Add comprehensive tests
7. Benchmark and verify speedup
