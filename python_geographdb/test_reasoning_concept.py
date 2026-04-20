#!/usr/bin/env python3
"""Test reasoning concepts with GeoGraphDB."""
import sys
import os
import tempfile
import shutil
import time
import hashlib
import json

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from geographdb import GeoGraphDB

def topic_hash(text, tags=None):
    """Generate Z coordinate from topic."""
    content = text.lower() + "|" + ",".join(sorted(tags or []))
    hash_val = hashlib.sha256(content.encode()).digest()
    val = int.from_bytes(hash_val[:4], "little") / (2**32)
    return val * 100 - 50

def test_reasoning_concept():
    print("="*60)
    print("Reasoning Concept Test (using GeoGraphDB directly)")
    print("="*60)
    
    db_path = tempfile.mkdtemp()
    print(f"\nDatabase: {db_path}")
    
    try:
        db = GeoGraphDB.open(db_path)
        print("✓ Opened database")
        
        # Insert hypotheses as 3D nodes
        print("\nInserting hypotheses...")
        
        # h1: Bug is in auth.py (high confidence, auth topic)
        x1, y1, z1 = 0.8, time.time() / 1e9, topic_hash("auth bug", ["auth"])
        n1 = db.insert_node(x1, y1, z1)
        print(f"  h1: 'Bug in auth.py' at ({x1:.2f}, {y1:.2f}, {z1:.2f}) -> node {n1}")
        
        # h2: Race condition (medium confidence, auth topic)
        x2, y2, z2 = 0.6, time.time() / 1e9, topic_hash("race condition", ["auth", "race"])
        n2 = db.insert_node(x2, y2, z2)
        print(f"  h2: 'Race condition' at ({x2:.2f}, {y2:.2f}, {z2:.2f}) -> node {n2}")
        
        # h3: Redis timeout (low confidence, different topic)
        x3, y3, z3 = 0.3, time.time() / 1e9, topic_hash("redis cache", ["redis", "cache"])
        n3 = db.insert_node(x3, y3, z3)
        print(f"  h3: 'Redis timeout' at ({x3:.2f}, {y3:.2f}, {z3:.2f}) -> node {n3}")
        
        # Link h1 -> h2 (implies)
        db.insert_edge(n1, n2, weight=0.7)
        print(f"\n✓ Created edge: h1 ({n1}) -> h2 ({n2})")
        
        # Test: Find hypotheses with similar confidence to h2 (~0.6)
        print("\nQuery: Find hypotheses with confidence ~0.6 (tolerance 0.2)")
        matches = []
        for node in db.query_sphere(0.6, y2, 0, radius=0.2):
            matches.append((node.id, node.x))
        print(f"  Found {len(matches)} nodes near confidence 0.6:")
        for nid, conf in matches:
            print(f"    Node {nid}: confidence={conf:.2f}")
        
        # Test: k-hop from h1
        print("\nQuery: k-hop traversal from h1 (2 hops)")
        nodes = db.k_hop_traversal(n1, max_hops=2)
        print(f"  Found {len(nodes)} nodes within 2 hops:")
        for n in nodes:
            print(f"    Node {n.id} at hop {n.hop_distance}, pos=({n.x:.2f}, {n.y:.2f}, {n.z:.2f})")
        
        # Test: Community detection
        print("\nQuery: Detect communities")
        # Add one more node to make communities more interesting
        n4 = db.insert_node(0.7, time.time() / 1e9, topic_hash("oauth flow", ["auth"]))
        db.insert_edge(n2, n4, weight=0.5)
        print(f"  Added h4 (node {n4}) and linked h2 -> h4")
        
        comms = db.detect_communities()
        print(f"  Found {len(comms)} communities:")
        for i, comm in enumerate(comms):
            print(f"    Community {i}: nodes {comm}")
        
        db.close()
        
        print("\n" + "="*60)
        print("REASONING CONCEPT TEST PASSED! ✓")
        print("="*60)
        print("\nWhat this enables:")
        print("  • 'Find hypotheses with similar confidence'")
        print("  • 'What led me to this conclusion?' (k-hop traversal)")
        print("  • 'What clusters exist in my thinking?' (communities)")
        return True
        
    except Exception as e:
        print(f"\n✗ Test failed: {e}")
        import traceback
        traceback.print_exc()
        return False
    finally:
        shutil.rmtree(db_path, ignore_errors=True)

if __name__ == "__main__":
    success = test_reasoning_concept()
    sys.exit(0 if success else 1)
