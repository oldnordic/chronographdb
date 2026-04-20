#!/usr/bin/env python3
"""
Test edge traversal in isolation with truly fresh storage.
"""
import os
import sys
import tempfile
import shutil
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from geographdb import GeoGraphDB

# Use a unique timestamp-based path
timestamp = int(time.time() * 1000)
db_path = f"/tmp/geographdb_edge_test_{timestamp}"
os.makedirs(db_path, exist_ok=False)

print(f"Database path: {db_path}")
print(f"Directory exists before open: {os.path.exists(db_path)}")

try:
    db = GeoGraphDB.open(db_path)
    
    # Create a chain: A -> B -> C
    print("\nCreating nodes...")
    node_a = db.insert_node(0.0, 0.0, 0.0)
    node_b = db.insert_node(1.0, 0.0, 0.0)
    node_c = db.insert_node(2.0, 0.0, 0.0)
    print(f"  Node A: id={node_a}")
    print(f"  Node B: id={node_b}")
    print(f"  Node C: id={node_c}")
    print(f"  Total nodes: {db.node_count}")
    
    # Create edges
    print("\nCreating edges...")
    db.insert_edge(node_a, node_b, weight=1.0)
    print(f"  Created edge: {node_a} -> {node_b}")
    db.insert_edge(node_b, node_c, weight=0.8)
    print(f"  Created edge: {node_b} -> {node_c}")
    print(f"  Total edges: {db.edge_count}")
    
    # Test get_outgoing_edges
    print("\nTesting get_outgoing_edges...")
    edges_a = db.get_outgoing_edges(node_a)
    print(f"  Node A outgoing edges: {len(edges_a)}")
    for e in edges_a:
        print(f"    -> Node {e.dst_id} (weight: {e.weight})")
    assert len(edges_a) == 1, f"Expected 1 edge, got {len(edges_a)}"
    assert edges_a[0].dst_id == node_b, "Should point to B"
    
    edges_b = db.get_outgoing_edges(node_b)
    print(f"  Node B outgoing edges: {len(edges_b)}")
    for e in edges_b:
        print(f"    -> Node {e.dst_id} (weight: {e.weight})")
    assert len(edges_b) == 1, f"Expected 1 edge, got {len(edges_b)}"
    assert edges_b[0].dst_id == node_c, "Should point to C"
    
    edges_c = db.get_outgoing_edges(node_c)
    print(f"  Node C outgoing edges: {len(edges_c)}")
    assert len(edges_c) == 0, "Should have no outgoing edges"
    
    db.close()
    print("\n✓ ALL TESTS PASSED!")
    
finally:
    shutil.rmtree(db_path, ignore_errors=True)
