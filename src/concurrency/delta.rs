//! Delta buffer for MVCC write operations.
//!
//! This module provides lock-free data structures for buffering write operations
//! in MVCC transactions. Writes are buffered in memory until committed, at which
//! point they can be applied to the main storage.

use std::sync::atomic::{AtomicU64, Ordering};
use crossbeam::queue::SegQueue;
use crate::storage::data_structures::{NodeRec};

/// A pending node creation operation.
#[derive(Debug, Clone)]
pub struct PendingNodeCreate {
    /// The node record to create.
    pub node: NodeRec,
    /// Transaction ID that created this node.
    pub tx_id: u64,
}

/// A pending node deletion operation.
#[derive(Debug, Clone)]
pub struct PendingNodeDelete {
    /// The ID of the node to delete.
    pub node_id: u64,
    /// Transaction ID that deleted this node.
    pub tx_id: u64,
}

/// A pending edge creation operation.
#[derive(Debug, Clone)]
pub struct PendingEdgeCreate {
    /// Source node ID.
    pub src_id: u64,
    /// Destination node ID.
    pub dst_id: u64,
    /// Edge weight.
    pub weight: f32,
    /// Transaction ID that created this edge.
    pub tx_id: u64,
}

/// A pending edge deletion operation.
#[derive(Debug, Clone)]
pub struct PendingEdgeDelete {
    /// Source node ID.
    pub src_id: u64,
    /// Destination node ID.
    pub dst_id: u64,
    /// Transaction ID that deleted this edge.
    pub tx_id: u64,
}

/// A pending write operation that can be applied to storage.
#[derive(Debug, Clone)]
pub enum PendingOperation {
    /// Create a new node.
    NodeCreate(PendingNodeCreate),
    /// Delete an existing node.
    NodeDelete(PendingNodeDelete),
    /// Create a new edge.
    EdgeCreate(PendingEdgeCreate),
    /// Delete an existing edge.
    EdgeDelete(PendingEdgeDelete),
}

/// Delta buffer for MVCC write operations.
///
/// This provides a lock-free queue for buffering write operations during transactions.
/// Operations are queued when performed and only applied to main storage on commit.
#[derive(Debug)]
pub struct DeltaBuffer {
    /// Queue of pending operations.
    operations: SegQueue<PendingOperation>,
    
    /// Counter for generating unique operation IDs.
    op_counter: AtomicU64,
}

impl DeltaBuffer {
    /// Create a new delta buffer.
    pub fn new() -> Self {
        Self {
            operations: SegQueue::new(),
            op_counter: AtomicU64::new(1), // Start from 1 to reserve 0 as invalid
        }
    }

    /// Generate a unique operation ID.
    fn next_op_id(&self) -> u64 {
        self.op_counter.fetch_add(1, Ordering::SeqCst)
    }

    /// Add a node creation operation to the buffer.
    pub fn add_node_create(&self, node: NodeRec, tx_id: u64) {
        let op = PendingNodeCreate {
            node,
            tx_id,
        };
        self.operations.push(PendingOperation::NodeCreate(op));
    }

    /// Add a node deletion operation to the buffer.
    pub fn add_node_delete(&self, node_id: u64, tx_id: u64) {
        let op = PendingNodeDelete {
            node_id,
            tx_id,
        };
        self.operations.push(PendingOperation::NodeDelete(op));
    }

    /// Add an edge creation operation to the buffer.
    pub fn add_edge_create(&self, src_id: u64, dst_id: u64, weight: f32, tx_id: u64) {
        let op = PendingEdgeCreate {
            src_id,
            dst_id,
            weight,
            tx_id,
        };
        self.operations.push(PendingOperation::EdgeCreate(op));
    }

    /// Add an edge deletion operation to the buffer.
    pub fn add_edge_delete(&self, src_id: u64, dst_id: u64, tx_id: u64) {
        let op = PendingEdgeDelete {
            src_id,
            dst_id,
            tx_id,
        };
        self.operations.push(PendingOperation::EdgeDelete(op));
    }

    /// Get the number of pending operations.
    pub fn len(&self) -> usize {
        self.operations.len()
    }

    /// Check if there are no pending operations.
    pub fn is_empty(&self) -> bool {
        self.operations.is_empty()
    }

    /// Drain all pending operations from the buffer.
    ///
    /// This consumes all operations and returns them in a vector.
    /// The operations are ordered by the time they were added to the buffer.
    pub fn drain(&self) -> Vec<PendingOperation> {
        let mut ops = Vec::new();
        while let Some(op) = self.operations.pop() {
            ops.push(op);
        }
        ops
    }

    /// Clear all pending operations from the buffer.
    ///
    /// This discards all operations without applying them.
    /// Used for transaction rollback.
    pub fn clear(&self) {
        while self.operations.pop().is_some() {
            // Continue popping until queue is empty
        }
    }
}

impl Default for DeltaBuffer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::data_structures::{NodeRec};

    #[test]
    fn test_delta_buffer_new() {
        let buffer = DeltaBuffer::new();
        assert!(buffer.is_empty());
        assert_eq!(buffer.len(), 0);
    }

    #[test]
    fn test_delta_buffer_operations() {
        let buffer = DeltaBuffer::new();
        let tx_id = 1;

        // Add a node creation
        let node = NodeRec {
            id: 42,
            morton_code: 0,
            x: 1.0,
            y: 2.0,
            z: 3.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        };
        buffer.add_node_create(node, tx_id);
        assert!(!buffer.is_empty());
        assert_eq!(buffer.len(), 1);
        
        // Add a node deletion
        buffer.add_node_delete(43, tx_id);
        assert_eq!(buffer.len(), 2);
        
        // Add an edge creation
        buffer.add_edge_create(1, 2, 1.5, tx_id);
        assert_eq!(buffer.len(), 3);
        
        // Add an edge deletion
        buffer.add_edge_delete(2, 3, tx_id);
        assert_eq!(buffer.len(), 4);
    }

    #[test]
    fn test_delta_buffer_drain() {
        let buffer = DeltaBuffer::new();
        let tx_id = 1;

        // Add some operations
        let node = NodeRec {
            id: 42,
            morton_code: 0,
            x: 1.0,
            y: 2.0,
            z: 3.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        };
        buffer.add_node_create(node, tx_id);
        buffer.add_node_delete(43, tx_id);
        buffer.add_edge_create(1, 2, 1.5, tx_id);
        
        // Drain operations
        let ops = buffer.drain();
        assert_eq!(ops.len(), 3);
        assert!(buffer.is_empty());
        
        // Check operation types
        match ops[0] {
            PendingOperation::NodeCreate(_) => {},
            _ => panic!("Expected NodeCreate operation"),
        }
        match ops[1] {
            PendingOperation::NodeDelete(_) => {},
            _ => panic!("Expected NodeDelete operation"),
        }
        match ops[2] {
            PendingOperation::EdgeCreate(_) => {},
            _ => panic!("Expected EdgeCreate operation"),
        }
    }

    #[test]
    fn test_delta_buffer_clear() {
        let buffer = DeltaBuffer::new();
        let tx_id = 1;

        // Add some operations
        let node = NodeRec {
            id: 42,
            morton_code: 0,
            x: 1.0,
            y: 2.0,
            z: 3.0,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        };
        buffer.add_node_create(node, tx_id);
        buffer.add_node_delete(43, tx_id);
        assert_eq!(buffer.len(), 2);
        
        // Clear operations
        buffer.clear();
        assert!(buffer.is_empty());
        assert_eq!(buffer.len(), 0);
        
        // Draining should return empty vector
        let ops = buffer.drain();
        assert!(ops.is_empty());
    }
}