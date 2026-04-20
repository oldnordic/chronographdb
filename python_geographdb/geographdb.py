"""
Python bindings for GeoGraphDB via FFI

This module provides a Pythonic interface to the GeoGraphDB 3D graph database.
"""

import ctypes
import os
import sys
from pathlib import Path
from typing import List, Optional, Tuple, Dict
from dataclasses import dataclass

# Find the shared library
def _find_library() -> str:
    """Find the GeoGraphDB shared library."""
    # Check environment variable first
    if "GEOGRAPHDB_LIB" in os.environ:
        return os.environ["GEOGRAPHDB_LIB"]
    
    # Look in common locations
    script_dir = Path(__file__).parent
    possible_paths = [
        # Development paths
        script_dir.parent / "target" / "debug" / "libgeographdb_ffi.so",
        script_dir.parent / "target" / "release" / "libgeographdb_ffi.so",
        # System paths
        "/usr/local/lib/libgeographdb_ffi.so",
        "/usr/lib/libgeographdb_ffi.so",
    ]
    
    for path in possible_paths:
        if path.exists():
            return str(path)
    
    raise RuntimeError(
        "Could not find libgeographdb_ffi.so. "
        "Set GEOGRAPHDB_LIB environment variable to the library path."
    )

# Load the library
_lib = ctypes.CDLL(_find_library())

# Helper to decode C string without triggering automatic memory management
def _decode_c_string(ptr) -> str:
    """Decode a C string pointer to Python string."""
    if not ptr:
        return ""
    # Cast to c_char_p temporarily just for decoding
    char_p = ctypes.cast(ptr, ctypes.c_char_p)
    return char_p.value.decode('utf-8') if char_p.value else ""

# ============================================================================
# C Structure Definitions
# ============================================================================

class GeoNode(ctypes.Structure):
    _fields_ = [
        ("id", ctypes.c_uint64),
        ("x", ctypes.c_float),
        ("y", ctypes.c_float),
        ("z", ctypes.c_float),
    ]

class GeoNodeArray(ctypes.Structure):
    _fields_ = [
        ("nodes", ctypes.POINTER(GeoNode)),
        ("len", ctypes.c_size_t),
    ]

class GeoEdge(ctypes.Structure):
    _fields_ = [
        ("src_id", ctypes.c_uint64),
        ("dst_id", ctypes.c_uint64),
        ("weight", ctypes.c_float),
    ]

class GeoEdgeArray(ctypes.Structure):
    _fields_ = [
        ("edges", ctypes.POINTER(GeoEdge)),
        ("len", ctypes.c_size_t),
    ]

class GeoNodeWithDistance(ctypes.Structure):
    _fields_ = [
        ("id", ctypes.c_uint64),
        ("x", ctypes.c_float),
        ("y", ctypes.c_float),
        ("z", ctypes.c_float),
        ("hop_distance", ctypes.c_uint32),
    ]

class GeoNodeWithDistanceArray(ctypes.Structure):
    _fields_ = [
        ("nodes", ctypes.POINTER(GeoNodeWithDistance)),
        ("len", ctypes.c_size_t),
    ]

# ============================================================================
# Function Signatures
# ============================================================================

# Error handling - use raw pointer to avoid automatic conversion
_lib.geodb_last_error.restype = ctypes.POINTER(ctypes.c_char)
_lib.geodb_free_string.argtypes = [ctypes.POINTER(ctypes.c_char)]

# Database operations
_lib.geodb_open.argtypes = [ctypes.c_char_p]
_lib.geodb_open.restype = ctypes.c_void_p
_lib.geodb_free_db.argtypes = [ctypes.c_void_p]
_lib.geodb_sync.argtypes = [ctypes.c_void_p]
_lib.geodb_sync.restype = ctypes.c_int

# Node operations
_lib.geodb_insert_node.argtypes = [ctypes.c_void_p, ctypes.c_float, ctypes.c_float, ctypes.c_float]
_lib.geodb_insert_node.restype = ctypes.c_uint64
_lib.geodb_node_count.argtypes = [ctypes.c_void_p]
_lib.geodb_node_count.restype = ctypes.c_uint64

# Edge operations
_lib.geodb_insert_edge.argtypes = [ctypes.c_void_p, ctypes.c_uint64, ctypes.c_uint64, ctypes.c_float]
_lib.geodb_insert_edge.restype = ctypes.c_int
_lib.geodb_edge_count.argtypes = [ctypes.c_void_p]
_lib.geodb_edge_count.restype = ctypes.c_uint64

# Spatial queries
_lib.geodb_query_sphere.argtypes = [
    ctypes.c_void_p, ctypes.c_float, ctypes.c_float, ctypes.c_float, ctypes.c_float
]
_lib.geodb_query_sphere.restype = GeoNodeArray
_lib.geodb_query_box.argtypes = [
    ctypes.c_void_p,
    ctypes.c_float, ctypes.c_float, ctypes.c_float,  # min
    ctypes.c_float, ctypes.c_float, ctypes.c_float,  # max
]
_lib.geodb_query_box.restype = GeoNodeArray
_lib.geodb_free_node_array.argtypes = [GeoNodeArray]

# Temporal queries
_lib.geodb_query_temporal.argtypes = [ctypes.c_void_p, ctypes.c_uint64, ctypes.c_uint64]
_lib.geodb_query_temporal.restype = GeoNodeArray
_lib.geodb_insert_node_temporal.argtypes = [
    ctypes.c_void_p, ctypes.c_float, ctypes.c_float, ctypes.c_float,
    ctypes.c_uint64, ctypes.c_uint64
]
_lib.geodb_insert_node_temporal.restype = ctypes.c_uint64
_lib.geodb_where_was_at.argtypes = [
    ctypes.c_void_p, ctypes.c_uint64, ctypes.c_uint64,
    ctypes.POINTER(ctypes.c_float), ctypes.POINTER(ctypes.c_float), ctypes.POINTER(ctypes.c_float)
]
_lib.geodb_where_was_at.restype = ctypes.c_int

# Edge queries (to be implemented in Rust)
_lib.geodb_get_outgoing_edges.argtypes = [ctypes.c_void_p, ctypes.c_uint64]
_lib.geodb_get_outgoing_edges.restype = GeoEdgeArray
_lib.geodb_free_edge_array.argtypes = [GeoEdgeArray]

# K-hop traversal
_lib.geodb_k_hop_traversal.argtypes = [
    ctypes.c_void_p, ctypes.c_uint64, ctypes.c_size_t, ctypes.c_size_t
]
_lib.geodb_k_hop_traversal.restype = GeoNodeWithDistanceArray
_lib.geodb_free_node_distance_array.argtypes = [GeoNodeWithDistanceArray]

# Utility
_lib.geodb_stats.argtypes = [ctypes.c_void_p]
_lib.geodb_stats.restype = ctypes.POINTER(ctypes.c_char)
_lib.geodb_rebuild_octree.argtypes = [ctypes.c_void_p]
_lib.geodb_rebuild_octree.restype = ctypes.c_int

# ============================================================================
# Python Classes
# ============================================================================

@dataclass
class Node:
    """A node in the 3D graph."""
    id: int
    x: float
    y: float
    z: float
    
    def __repr__(self) -> str:
        return f"Node(id={self.id}, pos=({self.x:.2f}, {self.y:.2f}, {self.z:.2f}))"
    
    def distance_to(self, other: 'Node') -> float:
        """Calculate Euclidean distance to another node."""
        return ((self.x - other.x)**2 + (self.y - other.y)**2 + (self.z - other.z)**2)**0.5


@dataclass
class Edge:
    """An edge in the graph."""
    src_id: int
    dst_id: int
    weight: float
    
    def __repr__(self) -> str:
        return f"Edge({self.src_id} -> {self.dst_id}, weight={self.weight:.2f})"


@dataclass
class NodeWithDistance:
    """A node with hop distance from traversal."""
    id: int
    x: float
    y: float
    z: float
    hop_distance: int
    
    def __repr__(self) -> str:
        return f"Node(id={self.id}, pos=({self.x:.2f}, {self.y:.2f}, {self.z:.2f}), hops={self.hop_distance})"


class GeoGraphDB:
    """
    3D-native graph database with spatial and temporal indexing.
    
    This class provides access to GeoGraphDB's features:
    - 3D spatial indexing with octrees
    - Temporal versioning for time-travel queries
    - Fast spatial queries (sphere, bounding box)
    - Graph edge storage
    
    Example:
        >>> db = GeoGraphDB.open("/tmp/mydb")
        >>> node_id = db.insert_node(1.0, 2.0, 3.0)
        >>> nearby = db.query_sphere(0.0, 0.0, 0.0, 10.0)
        >>> db.close()
    """
    
    def __init__(self, handle: ctypes.c_void_p):
        """Initialize with a raw handle (use open() instead)."""
        self._handle = handle
        self._closed = False
    
    @classmethod
    def open(cls, path: str) -> 'GeoGraphDB':
        """
        Open or create a GeoGraphDB database.
        
        Args:
            path: Directory path for database files (created if not exists)
        
        Returns:
            GeoGraphDB instance
        
        Raises:
            RuntimeError: If database cannot be opened
        """
        handle = _lib.geodb_open(path.encode('utf-8'))
        if handle is None:
            error = _lib.geodb_last_error()
            msg = _decode_c_string(error) if error else "Unknown error"
            _lib.geodb_free_string(error)
            raise RuntimeError(f"Failed to open database: {msg}")
        return cls(handle)
    
    def close(self) -> None:
        """Close the database and free resources."""
        if not self._closed and self._handle:
            _lib.geodb_free_db(self._handle)
            self._handle = None
            self._closed = True
    
    def __enter__(self) -> 'GeoGraphDB':
        return self
    
    def __exit__(self, exc_type, exc_val, exc_tb) -> None:
        self.close()
    
    def __del__(self):
        """Destructor ensures resources are freed."""
        self.close()
    
    def _check_open(self) -> None:
        """Check that database is open."""
        if self._closed or not self._handle:
            raise RuntimeError("Database is closed")
    
    def sync(self) -> None:
        """Sync all data to disk."""
        self._check_open()
        result = _lib.geodb_sync(self._handle)
        if result != 0:
            error = _lib.geodb_last_error()
            msg = _decode_c_string(error) if error else "Unknown error"
            _lib.geodb_free_string(error)
            raise RuntimeError(f"Sync failed: {msg}")
    
    # ========================================================================
    # Node Operations
    # ========================================================================
    
    def insert_node(self, x: float, y: float, z: float) -> int:
        """
        Insert a node with 3D coordinates.
        
        Args:
            x, y, z: Spatial coordinates
        
        Returns:
            Node ID
        """
        self._check_open()
        node_id = _lib.geodb_insert_node(self._handle, x, y, z)
        if node_id == 0:
            error = _lib.geodb_last_error()
            msg = _decode_c_string(error) if error else "Unknown error"
            _lib.geodb_free_string(error)
            raise RuntimeError(f"Failed to insert node: {msg}")
        return node_id
    
    @property
    def node_count(self) -> int:
        """Number of nodes in the database."""
        self._check_open()
        return _lib.geodb_node_count(self._handle)
    
    # ========================================================================
    # Edge Operations
    # ========================================================================
    
    def insert_edge(self, src: int, dst: int, weight: float = 1.0) -> None:
        """
        Insert a directed edge between two nodes.
        
        Args:
            src: Source node ID
            dst: Destination node ID
            weight: Edge weight (default 1.0)
        """
        self._check_open()
        result = _lib.geodb_insert_edge(self._handle, src, dst, weight)
        if result != 0:
            error = _lib.geodb_last_error()
            msg = _decode_c_string(error) if error else "Unknown error"
            _lib.geodb_free_string(error)
            raise RuntimeError(f"Failed to insert edge: {msg}")
    
    def get_outgoing_edges(self, node_id: int) -> List[Edge]:
        """
        Get all outgoing edges from a node.
        
        Args:
            node_id: Source node ID
            
        Returns:
            List of Edge objects
        """
        self._check_open()
        arr = _lib.geodb_get_outgoing_edges(self._handle, node_id)
        if arr.edges and arr.len > 0:
            edges = []
            for i in range(arr.len):
                e = arr.edges[i]
                edges.append(Edge(e.src_id, e.dst_id, e.weight))
            _lib.geodb_free_edge_array(arr)
            return edges
        return []
    
    def k_hop_traversal(
        self,
        seed_id: int,
        max_hops: int = 2,
        max_nodes: int = 1000
    ) -> List[NodeWithDistance]:
        """
        Traverse graph k hops from seed node.
        
        Args:
            seed_id: Starting node ID
            max_hops: Maximum number of hops to traverse
            max_nodes: Maximum nodes to return (safety limit)
            
        Returns:
            List of NodeWithDistance objects
        """
        self._check_open()
        arr = _lib.geodb_k_hop_traversal(self._handle, seed_id, max_hops, max_nodes)
        if arr.nodes and arr.len > 0:
            nodes = []
            for i in range(arr.len):
                n = arr.nodes[i]
                nodes.append(NodeWithDistance(n.id, n.x, n.y, n.z, n.hop_distance))
            _lib.geodb_free_node_distance_array(arr)
            return nodes
        return []
    
    def detect_communities(self, resolution: float = 1.0) -> List[List[int]]:
        """
        Detect communities using Louvain algorithm.
        
        Uses NetworkX to run Louvain community detection on the graph.
        
        Args:
            resolution: Resolution parameter for Louvain (higher = more communities)
            
        Returns:
            List of communities, each is a list of node IDs
        """
        self._check_open()
        
        try:
            import networkx as nx
        except ImportError:
            raise RuntimeError("NetworkX required for community detection. Install: pip install networkx")
        
        # Build NetworkX graph from GeoGraphDB edges
        G = nx.DiGraph()
        
        # Add all nodes
        for i in range(1, self.node_count + 1):
            G.add_node(i)
        
        # Add all edges
        for src_id in range(1, self.node_count + 1):
            edges = self.get_outgoing_edges(src_id)
            for edge in edges:
                G.add_edge(edge.src_id, edge.dst_id, weight=edge.weight)
        
        # Run Louvain on undirected version (communities are undirected)
        communities = nx.community.louvain_communities(G.to_undirected(), resolution=resolution)
        
        # Convert to list of lists
        return [list(comm) for comm in communities]
    
    @property
    def edge_count(self) -> int:
        """Number of edges in the database."""
        self._check_open()
        return _lib.geodb_edge_count(self._handle)
    
    # ========================================================================
    # Spatial Queries
    # ========================================================================
    
    def _node_array_to_list(self, arr: GeoNodeArray) -> List[Node]:
        """Convert a GeoNodeArray to a list of Node objects."""
        nodes = []
        if arr.nodes and arr.len > 0:
            for i in range(arr.len):
                node = arr.nodes[i]
                nodes.append(Node(node.id, node.x, node.y, node.z))
        _lib.geodb_free_node_array(arr)
        return nodes
    
    def query_sphere(self, center_x: float, center_y: float, center_z: float, radius: float) -> List[Node]:
        """
        Query nodes within a spherical radius.
        
        Args:
            center_x, center_y, center_z: Center point of query sphere
            radius: Search radius
        
        Returns:
            List of nodes within the sphere
        """
        self._check_open()
        arr = _lib.geodb_query_sphere(self._handle, center_x, center_y, center_z, radius)
        return self._node_array_to_list(arr)
    
    def query_box(self, min_x: float, min_y: float, min_z: float,
                  max_x: float, max_y: float, max_z: float) -> List[Node]:
        """
        Query nodes within an axis-aligned bounding box.
        
        Args:
            min_x, min_y, min_z: Minimum corner of box
            max_x, max_y, max_z: Maximum corner of box
        
        Returns:
            List of nodes within the box
        """
        self._check_open()
        arr = _lib.geodb_query_box(self._handle, min_x, min_y, min_z, max_x, max_y, max_z)
        return self._node_array_to_list(arr)
    
    def query_nearby(self, x: float, y: float, z: float, radius: float = 10.0) -> List[Node]:
        """
        Convenience method to find nodes near a point.
        
        Args:
            x, y, z: Query point
            radius: Search radius (default 10.0)
        
        Returns:
            List of nearby nodes
        """
        return self.query_sphere(x, y, z, radius)
    
    # ========================================================================
    # Temporal Queries
    # ========================================================================
    
    def insert_node_at_time(self, x: float, y: float, z: float, 
                           valid_start: int, valid_end: int) -> int:
        """
        Insert a node with temporal validity interval.
        
        Args:
            x, y, z: Spatial coordinates
            valid_start: Start of validity interval (inclusive)
            valid_end: End of validity interval (exclusive)
        
        Returns:
            Node ID
        """
        self._check_open()
        node_id = _lib.geodb_insert_node_temporal(
            self._handle, x, y, z, valid_start, valid_end
        )
        if node_id == 0:
            error = _lib.geodb_last_error()
            msg = _decode_c_string(error) if error else "Unknown error"
            _lib.geodb_free_string(error)
            raise RuntimeError(f"Failed to insert temporal node: {msg}")
        return node_id
    
    def query_temporal(self, start_epoch: int, end_epoch: int) -> List[Node]:
        """
        Query nodes active within a temporal window.
        
        Args:
            start_epoch: Start of time window (inclusive)
            end_epoch: End of time window (exclusive)
        
        Returns:
            List of nodes valid during the time window
        """
        self._check_open()
        arr = _lib.geodb_query_temporal(self._handle, start_epoch, end_epoch)
        return self._node_array_to_list(arr)
    
    def where_was_at(self, node_id: int, timestamp: int) -> Optional[Tuple[float, float, float]]:
        """
        Find where a node was at a specific time.
        
        Args:
            node_id: Node to query
            timestamp: Time to query at
        
        Returns:
            (x, y, z) position if found, None otherwise
        """
        self._check_open()
        x = ctypes.c_float()
        y = ctypes.c_float()
        z = ctypes.c_float()
        
        result = _lib.geodb_where_was_at(
            self._handle, node_id, timestamp,
            ctypes.byref(x), ctypes.byref(y), ctypes.byref(z)
        )
        
        if result == 1:
            return (x.value, y.value, z.value)
        elif result == 0:
            return None
        else:
            error = _lib.geodb_last_error()
            msg = _decode_c_string(error) if error else "Unknown error"
            _lib.geodb_free_string(error)
            raise RuntimeError(f"Query failed: {msg}")
    
    # ========================================================================
    # Utility
    # ========================================================================
    
    def stats(self) -> str:
        """Get database statistics as a string."""
        self._check_open()
        stats_ptr = _lib.geodb_stats(self._handle)
        stats = _decode_c_string(stats_ptr) if stats_ptr else "Unknown"
        _lib.geodb_free_string(stats_ptr)
        return stats
    
    def rebuild_octree(self) -> None:
        """Rebuild spatial index from temporal storage."""
        self._check_open()
        result = _lib.geodb_rebuild_octree(self._handle)
        if result != 0:
            error = _lib.geodb_last_error()
            msg = _decode_c_string(error) if error else "Unknown error"
            _lib.geodb_free_string(error)
            raise RuntimeError(f"Rebuild failed: {msg}")
    
    def __repr__(self) -> str:
        if self._closed:
            return "GeoGraphDB(closed)"
        try:
            return f"GeoGraphDB(nodes={self.node_count}, edges={self.edge_count})"
        except:
            return "GeoGraphDB(open)"


# ============================================================================
# Convenience Functions
# ============================================================================

def open_db(path: str) -> GeoGraphDB:
    """Convenience function to open a database."""
    return GeoGraphDB.open(path)
