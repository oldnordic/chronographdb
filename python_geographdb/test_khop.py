#!/usr/bin/env python3
"""Test k-hop traversal in isolation."""
import os
import sys
import time
import shutil

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from geographdb import GeoGraphDB

db_path = f"/tmp/geographdb_khop_{int(time.time()*1000)}"
os.makedirs(db_path, exist_ok=False)

print(f"Database path: {db_path}")

try:
    db = GeoGraphDB.open(db_path)
    
    print("\nCreating node chain: A -> B -> C -> D")
    node_a = db.insert_node(0.0, 0.0, 0.0)
    node_b = db.insert_node(1.0, 0.0, 0.0)
    node_c = db.insert_node(2.0, 0.0, 0.0)
    node_d = db.insert_node(3.0, 0.0, 0.0)
    print(f"  Node A: id={node_a}")
    print(f"  Node B: id={node_b}")
    print(f"  Node C: id={node_c}")
    print(f"  Node D: id={node_d}")
    
    print("\nCreating edges...")
    db.insert_edge(node_a, node_b, weight=1.0)
    db.insert_edge(node_b, node_c, weight=1.0)
    db.insert_edge(node_c, node_d, weight=1.0)
    print(f"  Chain: {node_a} -> {node_b} -> {node_c} -> {node_d}")
    
    print("\nTesting k-hop traversal (2 hops from node A)...")
    nodes = db.k_hop_traversal(node_a, max_hops=2)
    print(f"  Found {len(nodes)} nodes within 2 hops")
    
    for n in nodes:
        print(f"    Node {n.id} at hop {n.hop_distance}, pos=({n.x:.1f}, {n.y:.1f}, {n.z:.1f})")
    
    # Verify
    hop_distances = {n.id: n.hop_distance for n in nodes}
    assert hop_distances.get(node_a) == 0, "A should be at hop 0"
    assert hop_distances.get(node_b) == 1, "B should be at hop 1"
    assert hop_distances.get(node_c) == 2, "C should be at hop 2"
    # D is at hop 3, so should NOT be included (max_hops=2)
    assert node_d not in hop_distances, "D should not be found (hop 3 > max_hops=2)"
    
    print("\n  ✓ Hop distances verified!")
    
    db.close()
    print("\n✓ K-HOP TRAVERSAL TEST PASSED!")
    
finally:
    shutil.rmtree(db_path, ignore_errors=True)
