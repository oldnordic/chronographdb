// GeoGraphDB Minimal Rust Prototype - R-Tree, VFBFS, OAKN, and k-NN

use glam::Vec3;
use morton_encoding::morton_encode;
use priority_queue::PriorityQueue;
use rstar::{Point, RTree};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::cmp::Ordering;
use crate::storage::data_structures::NodeRec;
use crate::storage::data_structures::EdgeRec;

mod storage;

// A wrapper struct for rstar, containing the node's ID and its 3D position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodePoint {
    id: u64,
    x: f32,
    y: f32,
    z: f32,
}

// R-Tree needs to know how to get a 3D point from our struct.
impl Point for NodePoint {
    type Scalar = f32;
    const DIMENSIONS: usize = 3;

    fn generate(mut generator: impl FnMut(usize) -> Self::Scalar) -> Self {
        NodePoint { id: 0, x: generator(0), y: generator(1), z: generator(2) }
    }

    fn nth(&self, index: usize) -> Self::Scalar {
        match index {
            0 => self.x,
            1 => self.y,
            2 => self.z,
            _ => unreachable!(),
        }
    }

    fn nth_mut(&mut self, index: usize) -> &mut Self::Scalar {
        match index {
            0 => &mut self.x,
            1 => &mut self.y,
            2 => &mut self.z,
            _ => unreachable!(),
        }
    }
}





// The Store now holds the R-Tree for spatial indexing.
pub struct Store {
    nodes: Vec<NodeRec>,
    edges: Vec<EdgeRec>,
    rtree: RTree<NodePoint>,
}

// --- OAKN Types ---
pub struct KHopsParams {
    pub seed: u64,
    pub radius: f32,
    pub max_hops: u32,
}

#[derive(Debug)]
pub struct KHopsResult {
    pub nodes: Vec<u64>,
    pub edges_scanned: usize,
}
// --- End OAKN Types ---

pub struct SSRS3DParams {
    pub num_representatives: usize,
    pub beta: f32, // Weight for graph similarity vs spatial proximity
    pub sigma_sq: f32, // Sigma squared for spatial proximity
}

#[derive(Debug)]
pub struct SSRS3DResult {
    pub representatives: Vec<u64>,
}

impl Store {
    #[inline]
    pub fn node_at(&self, idx: usize) -> &NodeRec {
        &self.nodes[idx]
    }

    #[inline]
    pub fn edges_for(&self, n: &NodeRec) -> &[EdgeRec] {
        let start = n.edge_off as usize;
        let end = start + n.edge_len as usize;
        &self.edges[start..end]
    }

    /// Performs a spatial query to find nodes within a given radius.
    pub fn near_query(&self, center: Vec3, radius: f32) -> Vec<u64> {
        let center_point = NodePoint { id: 0, x: center.x, y: center.y, z: center.z };
        self.rtree
            .locate_within_distance(center_point, radius * radius) // rstar uses squared Euclidean distance
            .map(|node_point| node_point.id)
            .collect()
    }

    /// Performs a k-Nearest-Neighbor search.
    pub fn knn_query(&self, node_id: u64, k: usize) -> Vec<u64> {
        let node = self.node_at(node_id as usize);
        let center_point = NodePoint { id: node.id, x: node.x, y: node.y, z: node.z };

        let mut current_radius_sq = 0.1 * 0.1; // Start with a small radius squared
        let max_radius_sq = std::f32::INFINITY; // Max search radius squared

        loop {
            let mut candidates: Vec<NodePoint> = self.rtree
                .locate_within_distance(center_point, current_radius_sq)
                .filter(|p| p.id != node_id) // Exclude the node itself
                .cloned() // Add this line
                .collect();

            if candidates.len() >= k {
                // Sort candidates by distance and take the top k
                candidates.sort_by(|a, b| {
                    let dist_a_sq = l2((a.x, a.y, a.z), (center_point.x, center_point.y, center_point.z));
                    let dist_b_sq = l2((b.x, b.y, b.z), (center_point.x, center_point.y, center_point.z));
                    dist_a_sq.partial_cmp(&dist_b_sq).unwrap_or(Ordering::Equal)
                });
                return candidates.into_iter().take(k).map(|p| p.id).collect();
            }

            // If not enough candidates, expand the search radius
            current_radius_sq *= 2.0;

            // Safeguard against infinite loop if k is larger than total nodes or no more nodes are found
            if current_radius_sq > max_radius_sq {
                // If we've reached max radius and still don't have k nodes, return all found
                candidates.sort_by(|a, b| {
                    let dist_a_sq = l2((a.x, a.y, a.z), (center_point.x, center_point.y, center_point.z));
                    let dist_b_sq = l2((b.x, b.y, b.z), (center_point.x, center_point.y, center_point.z));
                    dist_a_sq.partial_cmp(&dist_b_sq).unwrap_or(Ordering::Equal)
                });
                return candidates.into_iter().map(|p| p.id).collect();
            }
        }
    }

    pub fn ssrs_3d(&self, params: SSRS3DParams) -> SSRS3DResult {
        let mut selected_representatives: HashSet<u64> = HashSet::new();
        let all_nodes: Vec<u64> = self.nodes.iter().map(|n| n.id).collect();

        let node_positions: BTreeMap<u64, (f32, f32, f32)> = self.nodes.iter()
            .map(|n| (n.id, (n.x, n.y, n.z)))
            .collect();

        for _i in 0..params.num_representatives {
            let mut best_node: Option<u64> = None;
            let mut max_score: f32 = f32::NEG_INFINITY;

            for &candidate_node_id in &all_nodes {
                if selected_representatives.contains(&candidate_node_id) {
                    continue;
                }

                let mut current_representatives = selected_representatives.clone();
                current_representatives.insert(candidate_node_id);

                let mut current_total_score = 0.0;
                for &v_id in &all_nodes {
                    let v_pos = node_positions[&v_id];
                    let mut max_term_score = f32::NEG_INFINITY;

                    for &s_id in &current_representatives {
                        let s_pos = node_positions[&s_id];

                        // Simplified kappa_graph: 1.0 if v == s, 0.0 otherwise
                        // For a real implementation, this would involve graph distance/similarity
                        let kappa_graph = if v_id == s_id { 1.0 } else { 0.0 };

                        let dist_sq = l2(v_pos, s_pos);
                        let spatial_proximity = (-dist_sq / params.sigma_sq).exp();

                        let term_score = params.beta * kappa_graph + (1.0 - params.beta) * spatial_proximity;
                        if term_score > max_term_score {
                            max_term_score = term_score;
                        }
                    }
                    current_total_score += max_term_score;
                }

                if current_total_score > max_score {
                    max_score = current_total_score;
                    best_node = Some(candidate_node_id);
                }
            }

            if let Some(node) = best_node {
                selected_representatives.insert(node);
            } else {
                // Should not happen if num_representatives <= all_nodes.len()
                break;
            }
        }

        SSRS3DResult { representatives: selected_representatives.into_iter().collect() }
    }

    /// OAKN: Octree-Accelerated k-Hop Neighborhood (using an R-Tree in this prototype).
    pub fn oank_k_hops(&self, params: KHopsParams) -> KHopsResult {
        let seed_node = self.node_at(params.seed as usize);
        let center_point = NodePoint { id: params.seed, x: seed_node.x, y: seed_node.y, z: seed_node.z };

        // 1. Pre-filter candidates using the R-Tree. This is the core optimization.
        let candidates: HashSet<u64> = self.rtree
            .locate_within_distance(center_point, params.radius * params.radius)
            .map(|p| p.id)
            .collect();

        let mut result_nodes = Vec::new();
        let mut visited = HashSet::new();
        let mut frontier = VecDeque::new();
        let mut edges_scanned = 0;

        if candidates.contains(&params.seed) {
            frontier.push_back((params.seed, 0)); // (node_id, hop)
            visited.insert(params.seed);
        }

        while let Some((current_id, hop)) = frontier.pop_front() {
            if hop > params.max_hops {
                continue;
            }
            result_nodes.push(current_id);

            let current_node = self.node_at(current_id as usize);
            for edge in self.edges_for(current_node) {
                edges_scanned += 1;
                // Pruning happens here: only consider neighbors that are in the candidate set.
                if !visited.contains(&edge.dst) && candidates.contains(&edge.dst) {
                    visited.insert(edge.dst);
                    frontier.push_back((edge.dst, hop + 1));
                }
            }
        }

        KHopsResult { nodes: result_nodes, edges_scanned }
    }
}

/// Discretizes a 3D point and calculates its Morton code.
fn get_morton_code(p: (f32, f32, f32), world_size: f32, grid_resolution: u32) -> u64 {
    let grid_f = grid_resolution as f32;
    let ix = (p.0 / world_size * grid_f).floor() as u32;
    let iy = (p.1 / world_size * grid_f).floor() as u32;
    let iz = (p.2 / world_size * grid_f).floor() as u32;
    morton_encode([ix, iy, iz]).try_into().unwrap()
}

/// VFBFS: Voxel-Frontier BFS with Morton Ordering.
pub fn vfbfs(store: &Store, start_idx: usize) -> Vec<u64> {
    let mut visited_order = Vec::new();
    let mut visited = HashSet::new();
    let mut frontier = VecDeque::new();

    frontier.push_back(start_idx as u64);
    visited.insert(start_idx as u64);

    while !frontier.is_empty() {
        let mut morton_buckets = BTreeMap::new();
        for node_id in &frontier {
            let node = store.node_at(*node_id as usize);
            let morton = get_morton_code((node.x, node.y, node.z), 8.0, 8);
            morton_buckets.entry(morton).or_insert_with(Vec::new).push(*node_id);
        }

        let mut next_frontier = VecDeque::new();
        for (_morton, bucket) in morton_buckets {
            for node_id in bucket {
                visited_order.push(node_id);
                let node = store.node_at(node_id as usize);
                for edge in store.edges_for(node) {
                    if !visited.contains(&edge.dst) {
                        visited.insert(edge.dst);
                        next_frontier.push_back(edge.dst);
                    }
                }
            }
        }
        frontier = next_frontier;
    }

    visited_order
}


#[inline]
fn l2(a: (f32, f32, f32), b: (f32, f32, f32)) -> f32 {
    (a.0 - b.0).powi(2) + (a.1 - b.1).powi(2) + (a.2 - b.2).powi(2)
}

#[derive(Clone, Copy, Debug)]
pub struct Lambda {
    pub edge: f32,
    pub geo: f32,
}

pub fn g3_a_star(store: &Store, start_idx: usize, goal_idx: usize, lam: Lambda, alpha: f32) -> Option<Vec<u64>> {
    let sn = store.node_at(start_idx);
    let tn = store.node_at(goal_idx);
    let target_pos = (tn.x, tn.y, tn.z);

    let mut pq = PriorityQueue::<u64, OrderedF32>::new();
    let mut g_costs = fxhash::FxHashMap::<u64, f32>::default();
    let mut parent_map = fxhash::FxHashMap::<u64, u64>::default();

    g_costs.insert(sn.id, 0.0);
    let h0 = alpha * l2((sn.x, sn.y, sn.z), target_pos).sqrt();
    pq.push(sn.id, OrderedF32(-(0.0 + h0)));

    while let Some((u_id, _priority)) = pq.pop() {
        if u_id == tn.id {
            let mut path = vec![u_id];
            let mut current = u_id;
            while let Some(&p) = parent_map.get(&current) {
                path.push(p);
                current = p;
            }
            path.reverse();
            return Some(path);
        }

        let u_idx = u_id as usize;
        let u = store.node_at(u_idx);
        let u_pos = (u.x, u.y, u.z);
        let u_g_cost = g_costs[&u_id];

        for edge in store.edges_for(u) {
            let v_idx = edge.dst as usize;
            let v = store.node_at(v_idx);
            let v_pos = (v.x, v.y, v.z);

            let geo_cost = l2(u_pos, v_pos).sqrt();
            let cost = lam.edge * edge.w + lam.geo * geo_cost;

            let alternative_g_cost = u_g_cost + cost;
            let v_g_cost = g_costs.get(&v.id).cloned().unwrap_or(f32::INFINITY);

            if alternative_g_cost < v_g_cost {
                g_costs.insert(v.id, alternative_g_cost);
                parent_map.insert(v.id, u_id);
                let h = alpha * l2(v_pos, target_pos).sqrt();
                pq.push(v.id, OrderedF32(-(alternative_g_cost + h)));
            }
        }
    }

    None
}

#[derive(Clone, Copy, Debug)]
struct OrderedF32(f32);
impl PartialEq for OrderedF32 { fn eq(&self, o: &Self) -> bool { self.0.total_cmp(&o.0) == Ordering::Equal } }
impl Eq for OrderedF32 {}
impl PartialOrd for OrderedF32 { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { self.0.total_cmp(&o.0).into() } }
impl Ord for OrderedF32 { fn cmp(&self, o: &Self) -> Ordering { self.0.total_cmp(&o.0) } }

fn build_store() -> anyhow::Result<Store> {
    let mut nodes = Vec::<NodeRec>::new();
    let mut edges = Vec::<EdgeRec>::new();
    let mut adj: BTreeMap<u64, Vec<EdgeRec>> = BTreeMap::new();

    let positions = [
        (0.0, 0.0, 0.0), // 0
        (0.0, 1.0, 0.0), // 1
        (0.0, 2.0, 0.0), // 2
        (1.0, 2.0, 0.0), // 3
        (2.0, 2.0, 0.0), // 4
        (2.0, 1.0, 0.0), // 5
        (2.0, 0.0, 0.0), // 6
        (10.0, 10.0, 10.0), // 7 (distant node)
    ];

    for i in 0..=7 {
        let mut node_edges = Vec::new();
        if i < 6 { node_edges.push(EdgeRec { dst: (i + 1) as u64, w: 1.0, _padding: 0 }); }
        if i == 0 { node_edges.push(EdgeRec { dst: 6, w: 10.0, _padding: 0 }); }
        // Add edge to distant node 7
        if i == 3 { node_edges.push(EdgeRec { dst: 7, w: 1.0, _padding: 0 }); }
        adj.insert(i as u64, node_edges);
    }

    let mut edge_offset = 0;
    let mut rtree_points = Vec::new();
    for i in 0..=7 {
        let node_edges = adj.get(&(i as u64)).unwrap_or(&Vec::new()).clone();
        let node = NodeRec {
            id: i as u64,
            x: positions[i].0, y: positions[i].1, z: positions[i].2,
            edge_off: edge_offset,
            edge_len: node_edges.len() as u32,
            _padding: 0,
        };
        nodes.push(node);
        rtree_points.push(NodePoint { id: node.id, x: node.x, y: node.y, z: node.z });
        edge_offset += node_edges.len() as u32;
        edges.extend(node_edges);
    }

    let rtree = RTree::bulk_load(rtree_points);

    Ok(Store { nodes, edges, rtree })
}

fn main() -> anyhow::Result<()> {
    println!("---
GeoGraphDB Prototype (R-Tree, VFBFS, OAKN, k-NN, SSRS-3D Benchmarks)
---");

    let start_time = std::time::Instant::now();
    let store = build_store()?;
    let build_duration = start_time.elapsed();
    println!("
[1] In-memory store built successfully in {:?}.", build_duration);

    let start_node = 0;
    let goal_node = 6;
    println!("
[2] Running G3-A* pathfinding from node {} to {}", start_node, goal_node);

    println!("
  Scenario A: Prioritizing semantic cost");
    let start_time_g3a_semantic = std::time::Instant::now();
    let path_semantic = g3_a_star(&store, start_node, goal_node, Lambda { edge: 1.0, geo: 0.1 }, 1.0);
    let duration_g3a_semantic = start_time_g3a_semantic.elapsed();
    if let Some(path) = path_semantic {
        println!("    Path found: {:?} in {:?}", path, duration_g3a_semantic);
    } else { println!("    No path found in {:?}", duration_g3a_semantic); }

    println!("
  Scenario B: Prioritizing geometric cost");
    let start_time_g3a_geometric = std::time::Instant::now();
    let path_geometric = g3_a_star(&store, start_node, goal_node, Lambda { edge: 0.1, geo: 1.0 }, 1.0);
    let duration_g3a_geometric = start_time_g3a_geometric.elapsed();
    if let Some(path) = path_geometric {
        println!("    Path found: {:?} in {:?}", path, duration_g3a_geometric);
    } else { println!("    No path found in {:?}", duration_g3a_geometric); }

    println!("
[3] Running NEAR query (spatial search)");
    let center = Vec3::new(0.0, 1.5, 0.0);
    let radius = 1.0;
    println!("    Finding nodes within radius {} of ({}, {}, {})", radius, center.x, center.y, center.z);
    let start_time_near = std::time::Instant::now();
    let mut nearby_nodes = store.near_query(center, radius);
    let duration_near = start_time_near.elapsed();
    nearby_nodes.sort();
    println!("    Nodes found: {:?} in {:?}", nearby_nodes, duration_near);
    println!("    (Should find nodes 1 and 2)");

    println!("
[4] Running VFBFS traversal");
    let start_time_vfbfs = std::time::Instant::now();
    let vfbfs_order = vfbfs(&store, 0);
    let duration_vfbfs = start_time_vfbfs.elapsed();
    println!("    VFBFS traversal order from node 0: {:?} in {:?}", vfbfs_order, duration_vfbfs);
    println!("    (A standard BFS might be [0, 1, 6, 2, 5, 3, 4, 7])");
    println!("    (VFBFS should group nodes by spatial proximity)");

    println!("
[5] Running OAKN k-hop traversal");
    let params_oakn = KHopsParams { seed: 0, radius: 3.0, max_hops: 4 };
    println!("    Finding nodes within {} hops and radius {} of node {}", params_oakn.max_hops, params_oakn.radius, params_oakn.seed);
    let start_time_oakn = std::time::Instant::now();
    let result_oakn = store.oank_k_hops(params_oakn);
    let duration_oakn = start_time_oakn.elapsed();
    println!("    Nodes found: {:?} in {:?}", result_oakn.nodes, duration_oakn);
    println!("    Edges scanned: {}", result_oakn.edges_scanned);
    println!("    (Should NOT include distant node 7)");

    println!("
[6] Running k-NN query");
    let knn_k = 3;
    let knn_seed = 3;
    println!("    Finding {} nearest neighbors of node {}", knn_k, knn_seed);
    let start_time_knn = std::time::Instant::now();
    let knn_nodes = store.knn_query(knn_seed, knn_k);
    let duration_knn = start_time_knn.elapsed();
    println!("    Nodes found: {:?} in {:?}", knn_nodes, duration_knn);
    println!("    (Should be [2, 4, 5] or similar based on distance)");

    println!("
[7] Running SSRS-3D (Spatial-Submodular Representative Set)");
    let ssrs_params = SSRS3DParams { num_representatives: 3, beta: 0.5, sigma_sq: 1.0 };
    println!("    Finding {} representatives with beta={} and sigma_sq={}", ssrs_params.num_representatives, ssrs_params.beta, ssrs_params.sigma_sq);
    let start_time_ssrs = std::time::Instant::now();
    let ssrs_result = store.ssrs_3d(ssrs_params);
    let duration_ssrs = start_time_ssrs.elapsed();
    println!("    Representatives found: {:?} in {:?}", ssrs_result.representatives, duration_ssrs);
    println!("    (Expected to select nodes that are spatially diverse and cover the graph)");

    println!("
--- Prototype execution finished ---");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    

    #[test]
    fn test_knn_query() -> anyhow::Result<()> {
        let store = build_store()?;

        // Node 3 is at (1.0, 2.0, 0.0)
        // Nodes and their distances from Node 3:
        // Node 2: (0.0, 2.0, 0.0) -> dist_sq = 1.0
        // Node 4: (2.0, 2.0, 0.0) -> dist_sq = 1.0
        // Node 5: (2.0, 1.0, 0.0) -> dist_sq = 2.0
        // Node 1: (0.0, 1.0, 0.0) -> dist_sq = 2.0
        // Node 0: (0.0, 0.0, 0.0) -> dist_sq = 5.0
        // Node 6: (2.0, 0.0, 0.0) -> dist_sq = 5.0
        // Node 7: (10.0, 10.0, 10.0) -> dist_sq = (9^2 + 8^2 + 10^2) = 81 + 64 + 100 = 245

        // Test k=1 for node 3
        let knn_k1 = store.knn_query(3, 1);
        // Node 2 and Node 4 are both at distance 1.0. R-tree might return either first.
        // So we check if the result contains either 2 or 4.
        assert_eq!(knn_k1.len(), 1);
        assert!(knn_k1.contains(&2) || knn_k1.contains(&4));

        // Test k=2 for node 3
        let mut knn_k2 = store.knn_query(3, 2);
        knn_k2.sort(); // Sort to ensure consistent order for assertion
        assert_eq!(knn_k2.len(), 2);
        // Should contain 2 and 4
        assert!(knn_k2.contains(&2) && knn_k2.contains(&4));

        // Test k=3 for node 3
        let mut knn_k3 = store.knn_query(3, 3);
        knn_k3.sort();
        assert_eq!(knn_k3.len(), 3);
        // Should contain 2, 4, and either 1 or 5 (both at dist_sq = 2.0)
        assert!(knn_k3.contains(&2) && knn_k3.contains(&4));
        assert!(knn_k3.contains(&1) || knn_k3.contains(&5));

        // Test k=4 for node 3
        let mut knn_k4 = store.knn_query(3, 4);
        knn_k4.sort();
        assert_eq!(knn_k4.len(), 4);
        // Should contain 1, 2, 4, 5
        assert!(knn_k4.contains(&1) && knn_k4.contains(&2) && knn_k4.contains(&4) && knn_k4.contains(&5));

        // Test k=1 for node 0 (0.0, 0.0, 0.0)
        // Node 1: (0.0, 1.0, 0.0) -> dist_sq = 1.0
        // Node 6: (2.0, 0.0, 0.0) -> dist_sq = 4.0
        let knn_k1_node0 = store.knn_query(0, 1);
        assert_eq!(knn_k1_node0.len(), 1);
        assert_eq!(knn_k1_node0[0], 1);

        Ok(())
    }

    #[test]
    fn test_ssrs_3d() -> anyhow::Result<()> {
        let store = build_store()?;

        // Test with 3 representatives, balanced beta, and moderate sigma_sq
        let params = SSRS3DParams { num_representatives: 3, beta: 0.5, sigma_sq: 100.0 };
        let result = store.ssrs_3d(params);
        let representatives = result.representatives;

        assert_eq!(representatives.len(), 3);

        // Node 7 is very distant and should almost certainly be selected
        assert!(representatives.contains(&7));

        // The other two should be spatially diverse from each other and from node 7.
        // Given the small graph, nodes like 0, 4, or 6 are good candidates for diversity.
        // We can't assert exact nodes due to potential ties in score, but we can check for diversity.
        // For example, ensure that not all selected nodes are clustered together.
        // This is a weak assertion for a prototype, but better than nothing.
        let mut non_7_representatives: Vec<u64> = representatives.into_iter().filter(|&id| id != 7).collect();
        non_7_representatives.sort();

        // Check if the remaining two are from the main cluster and are somewhat spread.
        // For instance, if 0 and 4 are selected, that's a good spread.
        // If 0 and 1 are selected, that's not a good spread.
        // This is a heuristic check for the prototype.
        // Given the small graph, a simple check for non-adjacent nodes might suffice.
        // Node 0 is (0,0,0), Node 4 is (2,2,0), Node 6 is (2,0,0)
        // If 0 is selected, then 1 is its neighbor. If 4 is selected, 3 and 5 are its neighbors.
        // A good spread would be something like {0, 4, 7} or {0, 6, 7}.
        // Let's check if the two non-7 nodes are not immediate neighbors in the linear chain.
        // This is a very basic check.
        if non_7_representatives.len() == 2 {
            let n1 = non_7_representatives[0];
            let n2 = non_7_representatives[1];
            // Check if they are not 0 and 1, or 1 and 2, etc.
            // This is a very weak check, but for a prototype, it's a start.
            // A more robust test would involve calculating distances and ensuring they are above a threshold.
            assert!(!((n1 == 0 && n2 == 1) || (n1 == 1 && n2 == 2) || (n1 == 2 && n2 == 3) ||
                       (n1 == 3 && n2 == 4) || (n1 == 4 && n2 == 5) || (n1 == 5 && n2 == 6)));
        }

        Ok(())
    }
}
