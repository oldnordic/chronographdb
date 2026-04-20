#!/usr/bin/env python3
"""Run only the edge traversal test in isolation."""
import os
import sys
import time
import shutil

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from geographdb import GeoGraphDB

db_path = f"/tmp/geographdb_edge_only_{int(time.time()*1000)}"
os.makedirs(db_path, exist_ok=False)

print(f"Database path: {db_path}")

try:
    db = GeoGraphDB.open(db_path)
    
    print("\nCreating node chain: A -> B -> C")
    node_a = db.insert_node(0.0, 0.0, 0.0)
    node_b = db.insert_node(1.0, 0.0, 0.0)
    node_c = db.insert_node(2.0, 0.0, 0.0)
    print(f"  Node A: id={node_a}")
    print(f"  Node B: id={node_b}")
    print(f"  Node C: id={node_c}")
    print(f"  Total nodes: {db.node_count}")
    
    print("\nCreating edges...")
    db.insert_edge(node_a, node_b, weight=1.0)
    print(f"  Created: A ({node_a}) -> B ({node_b})")
    db.insert_edge(node_b, node_c, weight=0.8)
    print(f"  Created: B ({node_b}) -> C ({node_c})")
    print(f"  Total edges: {db.edge_count}")
    
    print("\nTesting get_outgoing_edges...")
    edges_a = db.get_outgoing_edges(node_a)
    print(f"  Node A: {len(edges_a)} edge(s)")
    for e in edges_a:
        print(f"    -> Node {e.dst_id}, weight={e.weight}")
    
    edges_b = db.get_outgoing_edges(node_b)
    print(f"  Node B: {len(edges_b)} edge(s)")
    for e in edges_b:
        print(f"    -> Node {e.dst_id}, weight={e.weight}")
    
    edges_c = db.get_outgoing_edges(node_c)
    print(f"  Node C: {len(edges_c)} edge(s)")
    
    # Verify
    assert len(edges_a) == 1 and edges_a[0].dst_id == node_b
    assert len(edges_b) == 1 and edges_b[0].dst_id == node_c
    assert len(edges_c) == 0
    
    db.close()
    print("\n✓ ALL EDGE TRAVERSAL TESTS PASSED!")
    
finally:
    shutil.rmtree(db_path, ignore_errors=True)
