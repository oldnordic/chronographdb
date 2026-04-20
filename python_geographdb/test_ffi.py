#!/usr/bin/env python3
"""
Test script for GeoGraphDB FFI bindings.

This demonstrates the core functionality:
- Database creation/opening
- Node insertion with 3D coordinates
- Edge creation
- Spatial queries (sphere, box)
- Temporal queries
"""

import os
import sys
import tempfile
import shutil

# Add parent directory to path for development
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from geographdb import GeoGraphDB, Node


def test_basic_operations():
    """Test basic database operations."""
    print("=" * 60)
    print("Test 1: Basic Operations")
    print("=" * 60)
    
    # Create temporary directory for database
    db_path = tempfile.mkdtemp(prefix="geographdb_test_")
    print(f"Database path: {db_path}")
    
    try:
        # Open database
        print("\nOpening database...")
        db = GeoGraphDB.open(db_path)
        print(f"✓ Opened: {db}")
        
        # Insert nodes
        print("\nInserting nodes...")
        nodes = []
        positions = [
            (0.0, 0.0, 0.0),    # Origin
            (3.0, 4.0, 0.0),    # 5 units from origin
            (6.0, 8.0, 0.0),    # 10 units from origin
            (10.0, 10.0, 10.0), # Far away
            (1.0, 1.0, 1.0),    # Close to origin
        ]
        
        for x, y, z in positions:
            node_id = db.insert_node(x, y, z)
            nodes.append((node_id, x, y, z))
            print(f"  Node {node_id}: ({x}, {y}, {z})")
        
        print(f"✓ Inserted {len(nodes)} nodes")
        print(f"  Total nodes in DB: {db.node_count}")
        
        # Insert edges
        print("\nInserting edges...")
        db.insert_edge(nodes[0][0], nodes[1][0], weight=1.0)
        db.insert_edge(nodes[1][0], nodes[2][0], weight=1.0)
        db.insert_edge(nodes[0][0], nodes[4][0], weight=0.5)
        print(f"✓ Inserted 3 edges")
        print(f"  Total edges in DB: {db.edge_count}")
        
        # Get stats
        print("\nDatabase stats:")
        print(db.stats())
        
        db.close()
        print("\n✓ Database closed successfully")
        
    finally:
        # Cleanup
        shutil.rmtree(db_path, ignore_errors=True)


def test_spatial_queries():
    """Test spatial query functionality."""
    print("\n" + "=" * 60)
    print("Test 2: Spatial Queries")
    print("=" * 60)
    
    db_path = tempfile.mkdtemp(prefix="geographdb_spatial_")
    
    try:
        db = GeoGraphDB.open(db_path)
        
        # Create a grid of nodes
        print("\nCreating 3D grid of nodes...")
        node_positions = {}
        for x in range(0, 20, 5):
            for y in range(0, 20, 5):
                for z in range(0, 20, 5):
                    node_id = db.insert_node(float(x), float(y), float(z))
                    node_positions[node_id] = (x, y, z)
        
        print(f"✓ Created {len(node_positions)} nodes")
        
        # Test sphere query
        print("\nSphere query: center=(10, 10, 10), radius=15")
        nearby = db.query_sphere(10.0, 10.0, 10.0, 15.0)
        print(f"  Found {len(nearby)} nodes:")
        for node in nearby[:5]:  # Show first 5
            print(f"    Node {node.id}: ({node.x}, {node.y}, {node.z})")
        if len(nearby) > 5:
            print(f"    ... and {len(nearby) - 5} more")
        
        # Test box query
        print("\nBox query: min=(5, 5, 5), max=(15, 15, 15)")
        in_box = db.query_box(5.0, 5.0, 5.0, 15.0, 15.0, 15.0)
        print(f"  Found {len(in_box)} nodes")
        
        # Verify distances
        print("\nVerifying distances from origin:")
        origin_nodes = db.query_sphere(0.0, 0.0, 0.0, 10.0)
        print(f"  Nodes within 10 units of origin: {len(origin_nodes)}")
        for node in origin_nodes:
            dist = (node.x**2 + node.y**2 + node.z**2)**0.5
            print(f"    Node {node.id}: distance={dist:.2f}")
        
        db.close()
        print("\n✓ Spatial queries completed")
        
    finally:
        shutil.rmtree(db_path, ignore_errors=True)


def test_temporal_queries():
    """Test temporal query functionality."""
    print("\n" + "=" * 60)
    print("Test 3: Temporal Queries")
    print("=" * 60)
    
    db_path = tempfile.mkdtemp(prefix="geographdb_temporal_")
    
    try:
        db = GeoGraphDB.open(db_path)
        
        # Insert nodes with temporal validity
        print("\nInserting temporal nodes...")
        
        # Node exists from time 0 to 100
        node1 = db.insert_node_at_time(0.0, 0.0, 0.0, 0, 100)
        print(f"  Node {node1}: valid [0, 100)")
        
        # Node exists from time 50 to 150
        node2 = db.insert_node_at_time(10.0, 10.0, 10.0, 50, 150)
        print(f"  Node {node2}: valid [50, 150)")
        
        # Node exists from time 100 to 200
        node3 = db.insert_node_at_time(20.0, 20.0, 20.0, 100, 200)
        print(f"  Node {node3}: valid [100, 200)")
        
        # Query temporal window
        print("\nQuerying temporal window [25, 75)...")
        active = db.query_temporal(25, 75)
        print(f"  Found {len(active)} active nodes")
        for node in active:
            print(f"    Node {node.id}")
        
        # Query "where was node at time T"
        print(f"\nQuerying position of node {node2} at time 75...")
        pos = db.where_was_at(node2, 75)
        if pos:
            print(f"  Position at time 75: ({pos[0]}, {pos[1]}, {pos[2]})")
        else:
            print("  Node not active at time 75")
        
        print(f"\nQuerying position of node {node2} at time 25...")
        pos = db.where_was_at(node2, 25)
        if pos:
            print(f"  Position at time 25: ({pos[0]}, {pos[1]}, {pos[2]})")
        else:
            print("  Node not active at time 25 (expected - validity starts at 50)")
        
        db.close()
        print("\n✓ Temporal queries completed")
        
    finally:
        shutil.rmtree(db_path, ignore_errors=True)


def test_performance():
    """Quick performance test."""
    print("\n" + "=" * 60)
    print("Test 4: Performance")
    print("=" * 60)
    
    import time
    
    db_path = tempfile.mkdtemp(prefix="geographdb_perf_")
    
    try:
        db = GeoGraphDB.open(db_path)
        
        # Insert many nodes
        n_nodes = 1000
        print(f"\nInserting {n_nodes} nodes...")
        start = time.time()
        
        import random
        random.seed(42)
        for i in range(n_nodes):
            x = random.uniform(-100, 100)
            y = random.uniform(-100, 100)
            z = random.uniform(-100, 100)
            db.insert_node(x, y, z)
        
        insert_time = time.time() - start
        print(f"  Insert time: {insert_time:.2f}s ({n_nodes/insert_time:.0f} nodes/sec)")
        
        # Query performance
        print("\nRunning spatial queries...")
        start = time.time()
        n_queries = 100
        for _ in range(n_queries):
            x = random.uniform(-50, 50)
            y = random.uniform(-50, 50)
            z = random.uniform(-50, 50)
            results = db.query_sphere(x, y, z, 20.0)
        
        query_time = time.time() - start
        print(f"  Query time: {query_time:.2f}s for {n_queries} queries")
        print(f"  Average: {query_time/n_queries*1000:.2f}ms per query")
        
        db.close()
        print("\n✓ Performance test completed")
        
    finally:
        shutil.rmtree(db_path, ignore_errors=True)


def test_edge_traversal():
    """Test edge traversal functionality (k-hop)."""
    print("\n" + "=" * 60)
    print("Test 5: Edge Traversal (k-hop)")
    print("=" * 60)
    
    # Use truly unique path to avoid persistent data issues
    import time
    db_path = f"/tmp/geographdb_traversal_{int(time.time()*1000)}"
    os.makedirs(db_path, exist_ok=False)
    
    try:
        db = GeoGraphDB.open(db_path)
        
        # Create a chain: A -> B -> C
        print("\nCreating node chain: A -> B -> C")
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
        print(f"  Created: A ({node_a}) -> B ({node_b})")
        db.insert_edge(node_b, node_c, weight=0.8)
        print(f"  Created: B ({node_b}) -> C ({node_c})")
        print(f"  Total edges: {db.edge_count}")
        
        # Test outgoing edges from node A
        print("\nTesting get_outgoing_edges from node A...")
        edges = db.get_outgoing_edges(node_a)
        print(f"  ✓ Node A has {len(edges)} outgoing edge(s)")
        assert len(edges) == 1, f"Expected 1 edge, got {len(edges)}"
        assert edges[0].dst_id == node_b, f"Edge should go to node B ({node_b})"
        print(f"    -> Node B ({edges[0].dst_id}), weight={edges[0].weight}")
        
        # Test outgoing edges from node B
        print("\nTesting get_outgoing_edges from node B...")
        edges = db.get_outgoing_edges(node_b)
        print(f"  ✓ Node B has {len(edges)} outgoing edge(s)")
        assert len(edges) == 1, f"Expected 1 edge, got {len(edges)}"
        assert edges[0].dst_id == node_c, f"Edge should go to node C ({node_c})"
        print(f"    -> Node C ({edges[0].dst_id}), weight={edges[0].weight}")
        
        # Test outgoing edges from node C (should have none)
        print("\nTesting get_outgoing_edges from node C (should be empty)...")
        edges = db.get_outgoing_edges(node_c)
        print(f"  ✓ Node C has {len(edges)} outgoing edge(s)")
        assert len(edges) == 0, "Node C should have no outgoing edges"
        
        # Test k-hop traversal
        print("\nTesting k_hop_traversal (2 hops from node A)...")
        try:
            nodes_with_dist = db.k_hop_traversal(node_a, max_hops=2)
            print(f"  ✓ Found {len(nodes_with_dist)} nodes within 2 hops")
            
            # Verify hop distances
            hop_counts = {}
            for n in nodes_with_dist:
                hop_counts[n.hop_distance] = hop_counts.get(n.hop_distance, 0) + 1
                print(f"    Node {n.id} at hop {n.hop_distance}, pos=({n.x:.1f}, {n.y:.1f}, {n.z:.1f})")
            
            # Should find: node A (0 hops), node B (1 hop), node C (2 hops)
            assert 0 in hop_counts, "Should find seed node (0 hops)"
            assert hop_counts.get(1, 0) >= 1, "Should find node at 1 hop"
            assert hop_counts.get(2, 0) >= 1, "Should find node at 2 hops"
            
            print(f"    ✓ Hop distribution: {hop_counts}")
        except Exception as e:
            print(f"  ✗ k_hop_traversal failed: {e}")
            raise
        
        db.close()
        print("\n✓ Edge traversal test completed")
        
    finally:
        shutil.rmtree(db_path, ignore_errors=True)


def main():
    """Run all tests."""
    print("\n" + "=" * 60)
    print("GeoGraphDB FFI Python Bindings - Test Suite")
    print("=" * 60)
    
    try:
        test_basic_operations()
        test_spatial_queries()
        test_temporal_queries()
        test_performance()
        test_edge_traversal()
        
        print("\n" + "=" * 60)
        print("All tests passed! ✓")
        print("=" * 60)
        
    except Exception as e:
        print(f"\n✗ Test failed: {e}")
        import traceback
        traceback.print_exc()
        sys.exit(1)


if __name__ == "__main__":
    main()
