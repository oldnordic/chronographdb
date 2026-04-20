#!/usr/bin/env python3
"""Test all edge/traversal features."""
import os
import sys
import time
import shutil

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from geographdb import GeoGraphDB

db_path = f"/tmp/geographdb_all_edge_{int(time.time()*1000)}"
os.makedirs(db_path, exist_ok=False)

print("="*60)
print("Complete Edge/Traversal Test Suite")
print("="*60)
print(f"\nDatabase path: {db_path}")

try:
    db = GeoGraphDB.open(db_path)
    
    # Test 1: Basic edge operations
    print("\n[Test 1] Basic Edge Operations")
    print("-" * 40)
    node_a = db.insert_node(0.0, 0.0, 0.0)
    node_b = db.insert_node(1.0, 0.0, 0.0)
    node_c = db.insert_node(2.0, 0.0, 0.0)
    node_d = db.insert_node(3.0, 0.0, 0.0)
    print(f"  Created nodes: A={node_a}, B={node_b}, C={node_c}, D={node_d}")
    
    db.insert_edge(node_a, node_b, weight=1.0)
    db.insert_edge(node_b, node_c, weight=0.8)
    db.insert_edge(node_c, node_d, weight=0.5)
    print(f"  Created edges: A->B (1.0), B->C (0.8), C->D (0.5)")
    print(f"  ✓ Edge count: {db.edge_count}")
    
    # Test 2: get_outgoing_edges
    print("\n[Test 2] Get Outgoing Edges")
    print("-" * 40)
    edges_a = db.get_outgoing_edges(node_a)
    edges_b = db.get_outgoing_edges(node_b)
    edges_d = db.get_outgoing_edges(node_d)
    
    print(f"  Node A: {len(edges_a)} edge(s) -> {[e.dst_id for e in edges_a]}")
    print(f"  Node B: {len(edges_b)} edge(s) -> {[e.dst_id for e in edges_b]}")
    print(f"  Node D: {len(edges_d)} edge(s)")
    
    assert len(edges_a) == 1 and edges_a[0].dst_id == node_b
    assert len(edges_b) == 1 and edges_b[0].dst_id == node_c
    assert len(edges_d) == 0
    print("  ✓ All assertions passed")
    
    # Test 3: k-hop traversal (1 hop)
    print("\n[Test 3] K-Hop Traversal (1 hop from A)")
    print("-" * 40)
    nodes_1hop = db.k_hop_traversal(node_a, max_hops=1)
    print(f"  Found {len(nodes_1hop)} nodes within 1 hop:")
    for n in nodes_1hop:
        print(f"    Node {n.id} at hop {n.hop_distance}")
    
    assert len(nodes_1hop) == 2  # A (0 hops) + B (1 hop)
    print("  ✓ Correct hop count")
    
    # Test 4: k-hop traversal (2 hops)
    print("\n[Test 4] K-Hop Traversal (2 hops from A)")
    print("-" * 40)
    nodes_2hop = db.k_hop_traversal(node_a, max_hops=2)
    print(f"  Found {len(nodes_2hop)} nodes within 2 hops:")
    for n in nodes_2hop:
        print(f"    Node {n.id} at hop {n.hop_distance}")
    
    assert len(nodes_2hop) == 3  # A + B + C
    print("  ✓ Correct hop count")
    
    # Test 5: k-hop traversal (3 hops)
    print("\n[Test 5] K-Hop Traversal (3 hops from A)")
    print("-" * 40)
    nodes_3hop = db.k_hop_traversal(node_a, max_hops=3)
    print(f"  Found {len(nodes_3hop)} nodes within 3 hops:")
    for n in nodes_3hop:
        print(f"    Node {n.id} at hop {n.hop_distance}")
    
    assert len(nodes_3hop) == 4  # A + B + C + D
    print("  ✓ Correct hop count")
    
    # Test 6: Verify node positions are returned
    print("\n[Test 6] Verify Node Positions in K-Hop Results")
    print("-" * 40)
    for n in nodes_3hop:
        expected_x = float(n.id - 1)  # A=0, B=1, C=2, D=3
        print(f"  Node {n.id}: pos=({n.x:.1f}, {n.y:.1f}, {n.z:.1f})")
        assert abs(n.x - expected_x) < 0.01, f"Expected x={expected_x}, got {n.x}"
    print("  ✓ All positions correct")
    
    db.close()
    
    print("\n" + "="*60)
    print("ALL EDGE/TRAVERSAL TESTS PASSED! ✓")
    print("="*60)
    
finally:
    shutil.rmtree(db_path, ignore_errors=True)
