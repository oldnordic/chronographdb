#!/usr/bin/env python3
"""Test community detection."""
import os
import sys
import time
import shutil

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from geographdb import GeoGraphDB

db_path = f"/tmp/geographdb_community_{int(time.time()*1000)}"
os.makedirs(db_path, exist_ok=False)

print("="*60)
print("Community Detection Test")
print("="*60)

try:
    db = GeoGraphDB.open(db_path)
    
    # Create two separate communities
    # Community 1: nodes 1-2-3 (fully connected)
    # Community 2: nodes 4-5-6 (fully connected)
    # One bridge edge between communities
    print("\nCreating two communities with a bridge...")
    
    # Community 1 (triangle)
    n1 = db.insert_node(0.0, 0.0, 0.0)
    n2 = db.insert_node(1.0, 0.0, 0.0)
    n3 = db.insert_node(0.5, 1.0, 0.0)
    
    # Community 2 (triangle)
    n4 = db.insert_node(10.0, 0.0, 0.0)
    n5 = db.insert_node(11.0, 0.0, 0.0)
    n6 = db.insert_node(10.5, 1.0, 0.0)
    
    print(f"  Community 1: nodes {n1}, {n2}, {n3}")
    print(f"  Community 2: nodes {n4}, {n5}, {n6}")
    
    # Internal edges (strong connections)
    db.insert_edge(n1, n2, weight=1.0)
    db.insert_edge(n2, n3, weight=1.0)
    db.insert_edge(n3, n1, weight=1.0)
    
    db.insert_edge(n4, n5, weight=1.0)
    db.insert_edge(n5, n6, weight=1.0)
    db.insert_edge(n6, n4, weight=1.0)
    
    # Bridge edge (weak connection)
    db.insert_edge(n3, n4, weight=0.3)
    
    print(f"  Created 7 edges total")
    
    # Test community detection
    print("\nTesting detect_communities()...")
    try:
        communities = db.detect_communities()
        print(f"  ✓ Found {len(communities)} communities")
        
        for i, comm in enumerate(communities):
            print(f"    Community {i}: {len(comm)} nodes - {comm}")
        
        # Should find 2 communities (the bridge edge is weak)
        assert len(communities) >= 2, "Should find at least 2 communities"
        print("  ✓ Community detection works!")
        
    except AttributeError as e:
        print(f"  ✗ detect_communities not implemented: {e}")
        raise
    except Exception as e:
        print(f"  ✗ Community detection failed: {e}")
        raise
    
    db.close()
    
    print("\n" + "="*60)
    print("COMMUNITY DETECTION TEST PASSED! ✓")
    print("="*60)
    
finally:
    shutil.rmtree(db_path, ignore_errors=True)
