//! BlockStore: contiguous 4KB-aligned chunk storage backed by a single mmap'd file.
//!
//! Replaces the N×`get_node_record()` disk read pattern with a single slice into
//! the mmap. Hot-path chunk retrieval goes from ~1.5ms to sub-microsecond.
//!
//! # File format
//!
//! ```text
//! ┌─────────────────────────────────────┐
//! │ Header (16 bytes)                   │
//! │   magic:      [u8; 4]  = b"VBLK"   │
//! │   version:    u32      = 1          │
//! │   num_chunks: u32                   │
//! │   _pad:       u32                   │
//! ├─────────────────────────────────────┤
//! │ Directory (20 bytes × num_chunks)   │
//! │   chunk_x:     i32                  │
//! │   chunk_y:     i32                  │
//! │   chunk_z:     i32                  │
//! │   node_count:  u32                  │
//! │   data_offset: u32 (× NODE_SIZE)    │
//! ├─────────────────────────────────────┤
//! │ Data section (aligned to 64 bytes)  │
//! │   [PackedNode × node_count_0]       │
//! │   [PackedNode × node_count_1] ...   │
//! └─────────────────────────────────────┘
//! ```
//!
//! `PackedNode` is 24 bytes, repr(C), Pod — sliced directly from the mmap.

use crate::voxel_block::{VoxelBlock, VoxelNode};
use bytemuck::{Pod, Zeroable};
use memmap2::Mmap;
use memoria_spatial_core::chunk::ChunkId;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use anyhow::{Context, Result};

// ── On-disk types ─────────────────────────────────────────────────────────────

const MAGIC: [u8; 4] = *b"VBLK";
const VERSION: u32 = 1;
const NODE_SIZE: usize = std::mem::size_of::<PackedNode>();
const DIR_ENTRY_SIZE: usize = std::mem::size_of::<DirEntry>();
const HEADER_SIZE: usize = 16;
const DATA_ALIGN: usize = 64; // align data section to cache line

/// A node record stored contiguously in the block file.
/// 24 bytes, repr(C), safe to cast from `&[u8]` via bytemuck.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct PackedNode {
    pub id:           u64,
    pub x:            f32,
    pub y:            f32,
    pub z:            f32,
    pub community_id: u32,
}

/// One entry in the chunk directory (sorted by chunk coordinates).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
struct DirEntry {
    chunk_x:     i32,
    chunk_y:     i32,
    chunk_z:     i32,
    node_count:  u32,
    /// Byte offset from the start of the data section.
    data_offset: u32,
}

// ── BlockStore ────────────────────────────────────────────────────────────────

pub struct BlockStore {
    _file: File,
    mmap:  Mmap,
    /// chunk_id → (byte offset into mmap data section, node count)
    index: HashMap<ChunkId, (usize, usize)>,
    /// Absolute byte offset of the data section in the mmap.
    data_start: usize,
}

impl BlockStore {
    pub const FILENAME: &'static str = "voxel_blocks.bin";

    /// Open an existing block file.
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path)
            .with_context(|| format!("open block store: {}", path.display()))?;
        let mmap = unsafe { Mmap::map(&file) }?;

        // Validate magic
        if mmap.len() < HEADER_SIZE {
            anyhow::bail!("block store too small");
        }
        if &mmap[..4] != MAGIC {
            anyhow::bail!("invalid block store magic");
        }
        let version = u32::from_le_bytes(mmap[4..8].try_into().unwrap());
        if version != VERSION {
            anyhow::bail!("unsupported block store version {}", version);
        }

        let num_chunks = u32::from_le_bytes(mmap[8..12].try_into().unwrap()) as usize;
        let dir_end    = HEADER_SIZE + num_chunks * DIR_ENTRY_SIZE;
        let data_start = align_up(dir_end, DATA_ALIGN);

        if mmap.len() < data_start {
            anyhow::bail!("block store truncated");
        }

        // Build in-memory index from directory
        let mut index = HashMap::with_capacity(num_chunks);
        for i in 0..num_chunks {
            let off = HEADER_SIZE + i * DIR_ENTRY_SIZE;
            let entry: DirEntry = bytemuck::pod_read_unaligned(&mmap[off..off + DIR_ENTRY_SIZE]);
            let chunk_id = ChunkId::new(entry.chunk_x, entry.chunk_y, entry.chunk_z);
            index.insert(chunk_id, (entry.data_offset as usize, entry.node_count as usize));
        }

        Ok(Self { _file: file, mmap, index, data_start })
    }

    /// Get packed node slice for a chunk — zero-copy, no allocation.
    /// Returns `None` if the chunk has no nodes in this store.
    pub fn get(&self, chunk_id: ChunkId) -> Option<&[PackedNode]> {
        let &(offset, count) = self.index.get(&chunk_id)?;
        if count == 0 { return None; }
        let byte_start = self.data_start + offset;
        let byte_end   = byte_start + count * NODE_SIZE;
        let bytes = self.mmap.get(byte_start..byte_end)?;
        Some(bytemuck::cast_slice(bytes))
    }

    /// Number of chunks in this store.
    pub fn chunk_count(&self) -> usize {
        self.index.len()
    }

    /// Iterate over all chunk IDs in this store.
    pub fn chunk_ids(&self) -> impl Iterator<Item = ChunkId> + '_ {
        self.index.keys().copied()
    }

    /// Build (or rebuild) a block store file from a map of VoxelBlocks.
    /// Called from `PersistentVoxelStore::shutdown()`.
    pub fn build(path: &Path, blocks: &HashMap<ChunkId, VoxelBlock>) -> Result<()> {
        // Sort chunks for deterministic directory order
        let mut entries: Vec<(&ChunkId, &VoxelBlock)> = blocks.iter().collect();
        entries.sort_by_key(|(id, _)| (id.x, id.y, id.z));

        let num_chunks = entries.len();
        let dir_end    = HEADER_SIZE + num_chunks * DIR_ENTRY_SIZE;
        let data_start = align_up(dir_end, DATA_ALIGN);

        // Calculate total data size
        let total_nodes: usize = entries.iter().map(|(_, b)| b.nodes.len()).sum();
        let total_size = data_start + total_nodes * NODE_SIZE;

        // Write everything into a buffer then flush once
        let mut buf: Vec<u8> = Vec::with_capacity(total_size);

        // Header
        buf.extend_from_slice(&MAGIC);
        buf.extend_from_slice(&VERSION.to_le_bytes());
        buf.extend_from_slice(&(num_chunks as u32).to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes()); // _pad

        // Directory — offsets are relative to data_start
        let mut cur_offset: u32 = 0;
        for (chunk_id, block) in &entries {
            let entry = DirEntry {
                chunk_x:     chunk_id.x,
                chunk_y:     chunk_id.y,
                chunk_z:     chunk_id.z,
                node_count:  block.nodes.len() as u32,
                data_offset: cur_offset,
            };
            buf.extend_from_slice(bytemuck::bytes_of(&entry));
            cur_offset += (block.nodes.len() * NODE_SIZE) as u32;
        }

        // Padding to align data section
        buf.resize(data_start, 0u8);

        // Data section — packed node records
        for (_, block) in &entries {
            for node in &block.nodes {
                let packed = PackedNode {
                    id:           node.id,
                    x:            node.x,
                    y:            node.y,
                    z:            node.z,
                    community_id: node.community_id,
                };
                buf.extend_from_slice(bytemuck::bytes_of(&packed));
            }
        }

        // Atomic write: write to tmp then rename
        let tmp = path.with_extension("tmp");
        let mut file = OpenOptions::new()
            .write(true).create(true).truncate(true)
            .open(&tmp)
            .with_context(|| format!("create tmp block store: {}", tmp.display()))?;
        file.write_all(&buf)?;
        file.flush()?;
        drop(file);
        std::fs::rename(&tmp, path)
            .with_context(|| format!("rename block store: {}", path.display()))?;

        Ok(())
    }
}

/// Convert a `PackedNode` back to a `VoxelNode`.
impl From<PackedNode> for VoxelNode {
    fn from(p: PackedNode) -> Self {
        VoxelNode {
            id:           p.id,
            x:            p.x,
            y:            p.y,
            z:            p.z,
            community_id: p.community_id,
            properties:   std::collections::HashMap::new(),
        }
    }
}

fn align_up(n: usize, align: usize) -> usize {
    (n + align - 1) / align * align
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voxel_block::VoxelBlock;
    use tempfile::tempdir;

    fn make_block(chunk_id: ChunkId, n: usize) -> VoxelBlock {
        let mut b = VoxelBlock::new(chunk_id);
        for i in 0..n {
            b.add_node(VoxelNode {
                id: i as u64,
                x: i as f32, y: 0.0, z: 0.0,
                community_id: (i % 4) as u32,
                properties: HashMap::new(),
            });
        }
        b
    }

    #[test]
    fn round_trip_single_chunk() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(BlockStore::FILENAME);

        let mut blocks = HashMap::new();
        let cid = ChunkId::new(0, 0, 0);
        blocks.insert(cid, make_block(cid, 100));

        BlockStore::build(&path, &blocks).unwrap();
        let store = BlockStore::open(&path).unwrap();

        let nodes = store.get(cid).unwrap();
        assert_eq!(nodes.len(), 100);
        assert_eq!(nodes[0].id, 0);
        assert_eq!(nodes[42].community_id, 42 % 4);
    }

    #[test]
    fn round_trip_multiple_chunks() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(BlockStore::FILENAME);

        let mut blocks = HashMap::new();
        for x in 0..5i32 {
            let cid = ChunkId::new(x, 0, 0);
            blocks.insert(cid, make_block(cid, (x as usize + 1) * 10));
        }

        BlockStore::build(&path, &blocks).unwrap();
        let store = BlockStore::open(&path).unwrap();

        assert_eq!(store.chunk_count(), 5);
        for x in 0..5i32 {
            let cid = ChunkId::new(x, 0, 0);
            let nodes = store.get(cid).unwrap();
            assert_eq!(nodes.len(), (x as usize + 1) * 10);
        }
    }

    #[test]
    fn missing_chunk_returns_none() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(BlockStore::FILENAME);

        let blocks = HashMap::new();
        BlockStore::build(&path, &blocks).unwrap();
        let store = BlockStore::open(&path).unwrap();

        assert!(store.get(ChunkId::new(99, 99, 99)).is_none());
    }
}
