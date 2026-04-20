"""
GeoGraphDB Python Bindings

A 3D-native graph database with spatial and temporal indexing.

Example:
    >>> from geographdb import GeoGraphDB
    >>> 
    >>> # Open database
    >>> db = GeoGraphDB.open("/tmp/mydb")
    >>> 
    >>> # Insert nodes with 3D coordinates
    >>> node1 = db.insert_node(0.0, 0.0, 0.0)
    >>> node2 = db.insert_node(3.0, 4.0, 0.0)
    >>> 
    >>> # Create edge
    >>> db.insert_edge(node1, node2, weight=1.0)
    >>> 
    >>> # Spatial query: find nodes within 10 units of origin
    >>> nearby = db.query_sphere(0.0, 0.0, 0.0, radius=10.0)
    >>> 
    >>> # Close database
    >>> db.close()
"""

from .geographdb import GeoGraphDB, Node, open_db

__version__ = "0.1.0"
__all__ = ["GeoGraphDB", "Node", "open_db"]
