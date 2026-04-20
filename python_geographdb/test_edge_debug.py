#!/usr/bin/env python3
import os
import sys
import tempfile
import shutil

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from geographdb import GeoGraphDB

db_path = tempfile.mkdtemp(prefix="geographdb_debug_")
print(f"Database path: {db_path}")

try:
    db = GeoGraphDB.open(db_path)
    
    # Insert a single node
    print("Inserting node...")
    node_id = db.insert_node(0.0, 0.0, 0.0)
    print(f"  Node ID: {node_id}")
    print(f"  Node count: {db.node_count}")
    
    # Try to insert edge
    print("Inserting edge (self-loop)...")
    try:
        db.insert_edge(node_id, node_id, weight=1.0)
        print("  Edge inserted successfully")
        print(f"  Edge count: {db.edge_count}")
    except Exception as e:
        print(f"  Error: {e}")
    
    # Get outgoing edges
    print("Getting outgoing edges...")
    try:
        edges = db.get_outgoing_edges(node_id)
        print(f"  Found {len(edges)} edge(s)")
        for e in edges:
            print(f"    {e}")
    except Exception as e:
        print(f"  Error: {e}")
    
    db.close()
    print("\n✓ Test completed")
    
finally:
    shutil.rmtree(db_path, ignore_errors=True)
