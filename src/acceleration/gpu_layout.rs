//! Shared GPU buffer layout utilities.
//!
//! This module translates `NodeRec`/`EdgeRec` structures into
//! structure-of-arrays (SoA) buffers that our Vulkan and ROCm
//! backends can consume without duplicating packing logic.
//! It also exposes light-weight descriptor metadata so compute
//! backends can bind buffers consistently across APIs.

use crate::storage::data_structures::{EdgeRec, NodeRec};

/// Describes how a logical buffer should be bound inside a GPU descriptor set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuBufferBinding {
    pub name: &'static str,
    pub binding: u32,
    pub elem_size_bytes: u32,
    pub len: usize,
    pub usage: GpuBindingUsage,
}

/// Buffer usage hints so shaders can decide read/write semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuBindingUsage {
    StorageReadOnly,
    StorageReadWrite,
}

/// Structure-of-arrays view for nodes.
#[derive(Debug, Clone)]
pub struct NodeSoABuffers {
    pub ids: Vec<u64>,
    pub morton_codes: Vec<u64>,
    /// Packed positions (x, y, z, pad) to keep 16-byte alignment.
    pub positions: Vec<[f32; 4]>,
    pub edge_offsets: Vec<u32>,
    pub edge_lengths: Vec<u32>,
    pub flags: Vec<u32>,
    pub begin_ts: Vec<u64>,
    pub end_ts: Vec<u64>,
    pub tx_ids: Vec<u64>,
    /// Visibility expanded to u32 so shaders can treat it uniformly.
    pub visibility: Vec<u32>,
}

impl NodeSoABuffers {
    pub fn from_nodes(nodes: &[NodeRec]) -> Self {
        let mut ids = Vec::with_capacity(nodes.len());
        let mut morton_codes = Vec::with_capacity(nodes.len());
        let mut positions = Vec::with_capacity(nodes.len());
        let mut edge_offsets = Vec::with_capacity(nodes.len());
        let mut edge_lengths = Vec::with_capacity(nodes.len());
        let mut flags = Vec::with_capacity(nodes.len());
        let mut begin_ts = Vec::with_capacity(nodes.len());
        let mut end_ts = Vec::with_capacity(nodes.len());
        let mut tx_ids = Vec::with_capacity(nodes.len());
        let mut visibility = Vec::with_capacity(nodes.len());

        for node in nodes {
            ids.push(node.id);
            morton_codes.push(node.morton_code);
            positions.push([node.x, node.y, node.z, 1.0]);
            edge_offsets.push(node.edge_off);
            edge_lengths.push(node.edge_len);
            flags.push(node.flags);
            begin_ts.push(node.begin_ts);
            end_ts.push(node.end_ts);
            tx_ids.push(node.tx_id);
            visibility.push(node.visibility as u32);
        }

        Self {
            ids,
            morton_codes,
            positions,
            edge_offsets,
            edge_lengths,
            flags,
            begin_ts,
            end_ts,
            tx_ids,
            visibility,
        }
    }

    /// Descriptor metadata describing how these buffers should be bound.
    pub fn descriptor_bindings(&self) -> Vec<GpuBufferBinding> {
        vec![
            GpuBufferBinding {
                name: "node_ids",
                binding: 0,
                elem_size_bytes: std::mem::size_of::<u64>() as u32,
                len: self.ids.len(),
                usage: GpuBindingUsage::StorageReadOnly,
            },
            GpuBufferBinding {
                name: "node_positions",
                binding: 1,
                elem_size_bytes: (std::mem::size_of::<f32>() * 4) as u32,
                len: self.positions.len(),
                usage: GpuBindingUsage::StorageReadOnly,
            },
            GpuBufferBinding {
                name: "node_morton_codes",
                binding: 2,
                elem_size_bytes: std::mem::size_of::<u64>() as u32,
                len: self.morton_codes.len(),
                usage: GpuBindingUsage::StorageReadOnly,
            },
            GpuBufferBinding {
                name: "node_edge_offsets",
                binding: 3,
                elem_size_bytes: std::mem::size_of::<u32>() as u32,
                len: self.edge_offsets.len(),
                usage: GpuBindingUsage::StorageReadOnly,
            },
            GpuBufferBinding {
                name: "node_edge_lengths",
                binding: 4,
                elem_size_bytes: std::mem::size_of::<u32>() as u32,
                len: self.edge_lengths.len(),
                usage: GpuBindingUsage::StorageReadOnly,
            },
            GpuBufferBinding {
                name: "node_flags",
                binding: 5,
                elem_size_bytes: std::mem::size_of::<u32>() as u32,
                len: self.flags.len(),
                usage: GpuBindingUsage::StorageReadOnly,
            },
            GpuBufferBinding {
                name: "node_begin_ts",
                binding: 6,
                elem_size_bytes: std::mem::size_of::<u64>() as u32,
                len: self.begin_ts.len(),
                usage: GpuBindingUsage::StorageReadOnly,
            },
            GpuBufferBinding {
                name: "node_end_ts",
                binding: 7,
                elem_size_bytes: std::mem::size_of::<u64>() as u32,
                len: self.end_ts.len(),
                usage: GpuBindingUsage::StorageReadOnly,
            },
            GpuBufferBinding {
                name: "node_tx_ids",
                binding: 8,
                elem_size_bytes: std::mem::size_of::<u64>() as u32,
                len: self.tx_ids.len(),
                usage: GpuBindingUsage::StorageReadOnly,
            },
            GpuBufferBinding {
                name: "node_visibility",
                binding: 9,
                elem_size_bytes: std::mem::size_of::<u32>() as u32,
                len: self.visibility.len(),
                usage: GpuBindingUsage::StorageReadOnly,
            },
        ]
    }
}

/// Structure-of-arrays view for edges.
#[derive(Debug, Clone)]
pub struct EdgeSoABuffers {
    pub src: Vec<u64>,
    pub dst: Vec<u64>,
    pub weights: Vec<f32>,
    pub flags: Vec<u32>,
    pub begin_ts: Vec<u64>,
    pub end_ts: Vec<u64>,
    pub tx_ids: Vec<u64>,
    pub visibility: Vec<u32>,
}

impl EdgeSoABuffers {
    /// Build edge buffers. `src_ids` length must match `edges.len()`.
    pub fn from_edges(edges: &[EdgeRec], src_ids: &[u64]) -> Self {
        assert_eq!(
            edges.len(),
            src_ids.len(),
            "source node list must match edges length"
        );

        let mut src = Vec::with_capacity(edges.len());
        let mut dst = Vec::with_capacity(edges.len());
        let mut weights = Vec::with_capacity(edges.len());
        let mut flags = Vec::with_capacity(edges.len());
        let mut begin_ts = Vec::with_capacity(edges.len());
        let mut end_ts = Vec::with_capacity(edges.len());
        let mut tx_ids = Vec::with_capacity(edges.len());
        let mut visibility = Vec::with_capacity(edges.len());

        for (edge, &src_id) in edges.iter().zip(src_ids.iter()) {
            src.push(src_id);
            dst.push(edge.dst);
            weights.push(edge.w);
            flags.push(edge.flags);
            begin_ts.push(edge.begin_ts);
            end_ts.push(edge.end_ts);
            tx_ids.push(edge.tx_id);
            visibility.push(edge.visibility as u32);
        }

        Self {
            src,
            dst,
            weights,
            flags,
            begin_ts,
            end_ts,
            tx_ids,
            visibility,
        }
    }

    /// Build edge buffers by deriving source IDs from node adjacency metadata.
    pub fn from_nodes_and_edges(nodes: &[NodeRec], edges: &[EdgeRec]) -> Self {
        let mut sources = Vec::with_capacity(edges.len());

        for node in nodes {
            let start = node.edge_off as usize;
            let end = start.saturating_add(node.edge_len as usize);

            assert!(
                end <= edges.len(),
                "node {} edge range {}..{} exceeds edge array (len={})",
                node.id,
                start,
                end,
                edges.len()
            );

            for _ in start..end {
                sources.push(node.id);
            }
        }

        assert_eq!(
            sources.len(),
            edges.len(),
            "edge source derivation mismatch ({} sources for {} edges)",
            sources.len(),
            edges.len()
        );

        Self::from_edges(edges, &sources)
    }

    pub fn descriptor_bindings(&self) -> Vec<GpuBufferBinding> {
        vec![
            GpuBufferBinding {
                name: "edge_src",
                binding: 0,
                elem_size_bytes: std::mem::size_of::<u64>() as u32,
                len: self.src.len(),
                usage: GpuBindingUsage::StorageReadOnly,
            },
            GpuBufferBinding {
                name: "edge_dst",
                binding: 1,
                elem_size_bytes: std::mem::size_of::<u64>() as u32,
                len: self.dst.len(),
                usage: GpuBindingUsage::StorageReadOnly,
            },
            GpuBufferBinding {
                name: "edge_weights",
                binding: 2,
                elem_size_bytes: std::mem::size_of::<f32>() as u32,
                len: self.weights.len(),
                usage: GpuBindingUsage::StorageReadOnly,
            },
            GpuBufferBinding {
                name: "edge_flags",
                binding: 3,
                elem_size_bytes: std::mem::size_of::<u32>() as u32,
                len: self.flags.len(),
                usage: GpuBindingUsage::StorageReadOnly,
            },
            GpuBufferBinding {
                name: "edge_begin_ts",
                binding: 4,
                elem_size_bytes: std::mem::size_of::<u64>() as u32,
                len: self.begin_ts.len(),
                usage: GpuBindingUsage::StorageReadOnly,
            },
            GpuBufferBinding {
                name: "edge_end_ts",
                binding: 5,
                elem_size_bytes: std::mem::size_of::<u64>() as u32,
                len: self.end_ts.len(),
                usage: GpuBindingUsage::StorageReadOnly,
            },
            GpuBufferBinding {
                name: "edge_tx_ids",
                binding: 6,
                elem_size_bytes: std::mem::size_of::<u64>() as u32,
                len: self.tx_ids.len(),
                usage: GpuBindingUsage::StorageReadOnly,
            },
            GpuBufferBinding {
                name: "edge_visibility",
                binding: 7,
                elem_size_bytes: std::mem::size_of::<u32>() as u32,
                len: self.visibility.len(),
                usage: GpuBindingUsage::StorageReadOnly,
            },
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::data_structures::{NODE_FLAG_TOMBSTONE, VERSION_COMMITTED};

    fn sample_node(id: u64, edge_off: u32, edge_len: u32) -> NodeRec {
        NodeRec {
            id,
            morton_code: id * 17,
            x: id as f32,
            y: id as f32 + 1.0,
            z: id as f32 + 2.0,
            edge_off,
            edge_len,
            flags: if id % 2 == 0 { NODE_FLAG_TOMBSTONE } else { 0 },
            begin_ts: 10 + id,
            end_ts: 0,
            tx_id: id * 3,
            visibility: VERSION_COMMITTED,
            _padding: [0; 7],
        }
    }

    fn sample_edge(dst: u64, weight: f32) -> EdgeRec {
        EdgeRec {
            dst,
            w: weight,
            flags: 0,
            begin_ts: 1,
            end_ts: 0,
            tx_id: 42,
            visibility: VERSION_COMMITTED,
            _padding: [0; 7],
        }
    }

    #[test]
    fn node_buffers_pack_all_fields() {
        let nodes = vec![sample_node(1, 0, 2), sample_node(2, 2, 1)];

        let layout = NodeSoABuffers::from_nodes(&nodes);
        assert_eq!(layout.ids, vec![1, 2]);
        assert_eq!(layout.morton_codes, vec![17, 34]);
        assert_eq!(layout.edge_offsets, vec![0, 2]);
        assert_eq!(layout.edge_lengths, vec![2, 1]);
        assert_eq!(layout.begin_ts, vec![11, 12]);
        assert_eq!(layout.tx_ids, vec![3, 6]);
        assert_eq!(layout.visibility, vec![1, 1]);
        assert_eq!(layout.positions.len(), 2);

        let descriptors = layout.descriptor_bindings();
        assert_eq!(descriptors.len(), 10);
        assert!(descriptors.iter().all(|d| d.len == nodes.len()));
    }

    #[test]
    fn edge_buffers_require_src_ids() {
        let edges = vec![sample_edge(2, 1.0), sample_edge(3, 2.0)];
        let sources = vec![1, 2];
        let edge_buffers = EdgeSoABuffers::from_edges(&edges, &sources);

        assert_eq!(edge_buffers.src, sources);
        assert_eq!(edge_buffers.dst, vec![2, 3]);
        assert_eq!(edge_buffers.weights, vec![1.0, 2.0]);
        assert_eq!(edge_buffers.visibility, vec![1, 1]);

        let descriptors = edge_buffers.descriptor_bindings();
        assert_eq!(descriptors.len(), 8);
        assert!(descriptors.iter().all(|d| d.len == edges.len()));
    }

    #[test]
    #[should_panic(expected = "source node list must match edges length")]
    fn edge_buffers_validate_sources() {
        let edges = vec![sample_edge(2, 1.0)];
        let sources = vec![];
        let _ = EdgeSoABuffers::from_edges(&edges, &sources);
    }

    #[test]
    fn edge_buffers_from_nodes_and_edges() {
        let nodes = vec![sample_node(10, 0, 1), sample_node(20, 1, 2)];
        let edges = vec![
            sample_edge(11, 1.0),
            sample_edge(12, 2.0),
            sample_edge(21, 3.0),
        ];

        let layout = EdgeSoABuffers::from_nodes_and_edges(&nodes, &edges);
        assert_eq!(layout.src, vec![10, 20, 20]);
        assert_eq!(layout.dst, vec![11, 12, 21]);
        assert_eq!(layout.weights, vec![1.0, 2.0, 3.0]);
    }
}
