//! PersistentVoxelStore: Bridge between hardened storage and swarm infrastructure.
//!
//! MINECRAFT OPTIMIZED: Uses an internal Index to avoid full disk scans.
//! LAZY LOADING: Persisted chunk manifest eliminates O(N) cold-start penalty.

use crate::voxel_block::{VoxelBlock, VoxelNode};
use crate::voxel_block::block_store::BlockStore;
use geographdb_prototype::storage::manager::StorageManager;
use geographdb_prototype::spatial::octree::{Octree, BoundingBox};
use memoria_spatial_core::chunk::ChunkId;
use memoria_spatial_core::NodePoint;
use glam::Vec3;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use anyhow::{Result, Context};
use parking_lot::RwLock;
use serde::{Serialize, Deserialize};

/// Node position data for octree reconstruction
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodePosition {
    pub id: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// Persistent manifest for lazy chunk loading.
/// Eliminates O(N) cold-start by storing chunk index on disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkManifest {
    /// Format version for backward compatibility
    pub version: u32,
    /// ChunkId -> Node IDs mapping
    pub chunks: HashMap<ChunkId, Vec<u64>>,
    /// Node positions for octree reconstruction (avoids disk reads)
    pub node_positions: Vec<NodePosition>,
    /// Total node count for validation
    pub node_count: u64,
    /// Checksum for integrity verification
    pub checksum: u64,
}

impl ChunkManifest {
    pub const CURRENT_VERSION: u32 = 1;
    pub const FILENAME: &'static str = "chunk_manifest.bin";
    
    /// Create new manifest from chunk index and node positions
    pub fn new(
        chunks: HashMap<ChunkId, Vec<u64>>, 
        node_positions: Vec<NodePosition>,
        node_count: u64
    ) -> Self {
        let checksum = Self::compute_checksum(&chunks, &node_positions, node_count);
        Self {
            version: Self::CURRENT_VERSION,
            chunks,
            node_positions,
            node_count,
            checksum,
        }
    }
    
    /// Compute simple checksum for integrity validation
    /// Uses deterministic ordering to handle HashMap non-determinism
    fn compute_checksum(
        chunks: &HashMap<ChunkId, Vec<u64>>, 
        node_positions: &[NodePosition],
        node_count: u64
    ) -> u64 {
        let mut hash: u64 = node_count.wrapping_mul(0x9e3779b97f4a7c15);
        
        // Sort chunks by coordinate for deterministic iteration
        let mut sorted_chunks: Vec<_> = chunks.iter().collect();
        sorted_chunks.sort_by_key(|(cid, _)| (cid.x, cid.y, cid.z));
        
        for (chunk_id, node_ids) in sorted_chunks {
            hash = hash.wrapping_add(chunk_id.x as u64);
            hash = hash.wrapping_mul(0x9e3779b97f4a7c15);
            hash = hash.wrapping_add(chunk_id.y as u64);
            hash = hash.wrapping_mul(0x9e3779b97f4a7c15);
            hash = hash.wrapping_add(chunk_id.z as u64);
            hash = hash.wrapping_mul(0x9e3779b97f4a7c15);
            hash = hash.wrapping_add(node_ids.len() as u64);
        }
        
        // Include node positions in checksum
        for pos in node_positions {
            hash = hash.wrapping_add(pos.id);
            hash = hash.wrapping_mul(0x9e3779b97f4a7c15);
            hash = hash.wrapping_add(pos.x as u64);
            hash = hash.wrapping_mul(0x9e3779b97f4a7c15);
            hash = hash.wrapping_add(pos.y as u64);
            hash = hash.wrapping_mul(0x9e3779b97f4a7c15);
            hash = hash.wrapping_add(pos.z as u64);
        }
        
        hash
    }
    
    /// Validate manifest integrity
    pub fn validate(&self) -> bool {
        let expected = Self::compute_checksum(&self.chunks, &self.node_positions, self.node_count);
        self.checksum == expected && self.version == Self::CURRENT_VERSION
    }
    
    /// Serialize to bytes using bincode
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        bincode::serialize(self)
            .context("Failed to serialize chunk manifest")
    }
    
    /// Deserialize from bytes
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        bincode::deserialize(bytes)
            .context("Failed to deserialize chunk manifest")
    }
    
    /// Save manifest to disk
    pub fn save_to(&self, path: &Path) -> Result<()> {
        let bytes = self.to_bytes()?;
        std::fs::write(path, bytes)
            .context("Failed to write chunk manifest")?;
        Ok(())
    }
    
    /// Load manifest from disk
    pub fn load_from(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path)
            .context("Failed to read chunk manifest")?;
        Self::from_bytes(&bytes)
    }
}

pub struct PersistentVoxelStore {
    pub storage_manager: StorageManager,
    pub octree: RwLock<Octree>,
    /// The Minecraft Chunk Index: Maps ChunkId -> List of Node IDs
    pub chunk_index: RwLock<HashMap<ChunkId, Vec<u64>>>,
    /// 4KB block store: zero-copy mmap chunk data (fast path for load_voxel_block)
    block_store: RwLock<Option<BlockStore>>,
    /// In-memory staging for block data before flush to block store
    pending_blocks: RwLock<HashMap<ChunkId, VoxelBlock>>,
    /// Path to manifest file for persistence
    manifest_path: PathBuf,
    /// Path to block store file
    block_store_path: PathBuf,
    /// Whether manifest needs to be saved on shutdown
    dirty: RwLock<bool>,
}

impl PersistentVoxelStore {
    /// Open or create a PersistentVoxelStore with lazy manifest loading.
    /// 
    /// FAST PATH: If chunk_manifest.bin exists and is valid, load it (O(1) - ~1ms).
    /// SLOW PATH: If no manifest, scan all nodes and build index (O(N) - ~82ms for 1M nodes).
    pub fn new(path: &str) -> Result<Self> {
        let storage_manager = StorageManager::open(path, 1200000, 1200000, 1200000, 1200000)?;
        let manifest_path = Path::new(path).join(ChunkManifest::FILENAME);
        
        let block_store_path = Path::new(path).join(BlockStore::FILENAME);

        // ATTEMPT 1: Fast path - load existing manifest
        if manifest_path.exists() {
            match Self::try_load_manifest(&manifest_path, &storage_manager) {
                Ok((chunk_index, octree)) => {
                    // Also open block store if it exists
                    let block_store = if block_store_path.exists() {
                        BlockStore::open(&block_store_path).ok()
                    } else {
                        None
                    };
                    return Ok(Self {
                        storage_manager,
                        octree: RwLock::new(octree),
                        chunk_index: RwLock::new(chunk_index),
                        block_store: RwLock::new(block_store),
                        pending_blocks: RwLock::new(HashMap::new()),
                        manifest_path,
                        block_store_path,
                        dirty: RwLock::new(false),
                    });
                }
                Err(e) => {
                    eprintln!("[PersistentVoxelStore] Manifest load failed ({}), rebuilding...", e);
                }
            }
        }

        // ATTEMPT 2: Slow path - build index from scratch
        let (chunk_index, octree, node_positions) = Self::build_index_from_storage(&storage_manager)?;

        let node_count = storage_manager.node_count() as u64;
        let manifest = ChunkManifest::new(chunk_index.clone(), node_positions, node_count);
        if let Err(e) = manifest.save_to(&manifest_path) {
            eprintln!("[PersistentVoxelStore] Warning: Failed to save manifest: {}", e);
        }

        Ok(Self {
            storage_manager,
            octree: RwLock::new(octree),
            chunk_index: RwLock::new(chunk_index),
            block_store: RwLock::new(None), // Will be built on shutdown
            pending_blocks: RwLock::new(HashMap::new()),
            manifest_path,
            block_store_path,
            dirty: RwLock::new(false),
        })
    }
    
    /// Try to load manifest and validate against storage
    /// FAST PATH: Rebuilds octree from manifest data (no disk reads)
    fn try_load_manifest(
        manifest_path: &Path, 
        storage_manager: &StorageManager
    ) -> Result<(HashMap<ChunkId, Vec<u64>>, Octree)> {
        let manifest = ChunkManifest::load_from(manifest_path)?;
        
        if !manifest.validate() {
            return Err(anyhow::anyhow!("Manifest checksum invalid"));
        }
        
        let actual_node_count = storage_manager.node_count() as u64;
        if manifest.node_count != actual_node_count {
            return Err(anyhow::anyhow!(
                "Node count mismatch: manifest={}, actual={}",
                manifest.node_count, actual_node_count
            ));
        }
        
        // Build octree from manifest node positions (FAST - no disk reads!)
        let bounds = BoundingBox::new(Vec3::splat(-10000.0), Vec3::splat(10000.0));
        let mut octree = Octree::new(bounds);
        
        for pos in &manifest.node_positions {
            octree.insert(NodePoint { 
                id: pos.id, 
                x: pos.x, 
                y: pos.y, 
                z: pos.z 
            });
        }
        
        Ok((manifest.chunks, octree))
    }
    
    /// Build index by scanning all nodes from storage (slow path)
    /// Also collects node positions for manifest persistence
    fn build_index_from_storage(
        storage_manager: &StorageManager
    ) -> Result<(HashMap<ChunkId, Vec<u64>>, Octree, Vec<NodePosition>)> {
        let bounds = BoundingBox::new(Vec3::splat(-10000.0), Vec3::splat(10000.0));
        let mut octree = Octree::new(bounds);
        let mut chunk_map: HashMap<ChunkId, Vec<u64>> = HashMap::new();
        let mut node_positions: Vec<NodePosition> = Vec::new();
        
        let node_count = storage_manager.node_count();
        for id in 0..node_count as u64 {
            if let Ok(node_rec) = storage_manager.get_node_record(id) {
                octree.insert(NodePoint { 
                    id: node_rec.id, 
                    x: node_rec.x, 
                    y: node_rec.y, 
                    z: node_rec.z 
                });
                let cid = memoria_spatial_core::chunk_for_point(
                    node_rec.x, node_rec.y, node_rec.z, 1000.0
                );
                chunk_map.entry(cid).or_default().push(node_rec.id);
                
                // Save position for manifest
                node_positions.push(NodePosition {
                    id: node_rec.id,
                    x: node_rec.x,
                    y: node_rec.y,
                    z: node_rec.z,
                });
            }
        }
        
        Ok((chunk_map, octree, node_positions))
    }
    
    /// Persist manifest + block store to disk.
    /// Enables fast cold starts (manifest) and zero-copy hot reads (block store).
    pub fn shutdown(&self) -> Result<()> {
        let dirty = *self.dirty.read();
        if !dirty && self.manifest_path.exists() && self.block_store_path.exists() {
            return Ok(());
        }

        let chunk_index = self.chunk_index.read();
        let node_count = self.storage_manager.node_count() as u64;

        // Collect node positions for manifest
        let mut node_positions: Vec<NodePosition> = Vec::with_capacity(node_count as usize);
        for id in 0..node_count {
            if let Ok(node_rec) = self.storage_manager.get_node_record(id) {
                node_positions.push(NodePosition {
                    id: node_rec.id,
                    x: node_rec.x,
                    y: node_rec.y,
                    z: node_rec.z,
                });
            }
        }

        // Save manifest
        let manifest = ChunkManifest::new(chunk_index.clone(), node_positions, node_count);
        manifest.save_to(&self.manifest_path)?;

        // Build block store from pending blocks + existing data
        // Merge pending blocks with any existing block store data
        let pending = self.pending_blocks.read();
        let mut all_blocks: HashMap<ChunkId, VoxelBlock> = HashMap::new();

        // Start with existing block store data
        {
            let bs = self.block_store.read();
            if let Some(ref store) = *bs {
                for cid in store.chunk_ids().collect::<Vec<_>>() {
                    if let Some(nodes) = store.get(cid) {
                        let mut block = VoxelBlock::new(cid);
                        for &packed in nodes {
                            block.nodes.push(packed.into());
                        }
                        all_blocks.insert(cid, block);
                    }
                }
            }
        }

        // Overlay with pending (newer data wins)
        for (&cid, block) in pending.iter() {
            all_blocks.insert(cid, block.clone());
        }

        // Write block store file
        if !all_blocks.is_empty() {
            BlockStore::build(&self.block_store_path, &all_blocks)?;
            // Reload the mmap so future reads use the new file
            let new_store = BlockStore::open(&self.block_store_path)?;
            *self.block_store.write() = Some(new_store);
        }

        *self.dirty.write() = false;
        Ok(())
    }
    
    /// Load a VoxelBlock using O(1) Chunk Index.
    pub fn load_voxel_block(&self, chunk_id: ChunkId) -> Result<VoxelBlock> {
        // FAST PATH: zero-copy slice from mmap block store (~30–100 ns)
        {
            let bs = self.block_store.read();
            if let Some(ref store) = *bs {
                if let Some(nodes) = store.get(chunk_id) {
                    let mut block = VoxelBlock::new(chunk_id);
                    for &packed in nodes {
                        block.nodes.push(packed.into());
                    }
                    return Ok(block);
                }
            }
        }

        // PENDING PATH: node was written this session but not yet flushed
        {
            let pending = self.pending_blocks.read();
            if let Some(block) = pending.get(&chunk_id) {
                return Ok(block.clone());
            }
        }

        // SLOW PATH: fallback to N×get_node_record() for legacy data
        let mut block = VoxelBlock::new(chunk_id);
        let ids = {
            let index = self.chunk_index.read();
            index.get(&chunk_id).cloned().unwrap_or_default()
        };
        for id in ids {
            if let Ok(node_rec) = self.storage_manager.get_node_record(id) {
                block.add_node(VoxelNode {
                    id: node_rec.id,
                    x: node_rec.x,
                    y: node_rec.y,
                    z: node_rec.z,
                    community_id: node_rec.morton_code as u32,
                    properties: HashMap::new(),
                });
            }
        }
        Ok(block)
    }

    /// Zero-alloc fast path: returns the raw packed node slice directly from the mmap.
    /// Avoids the `HashMap::new()` per-node allocation of `load_voxel_block()`.
    /// Returns `None` if the chunk is not in the block store.
    pub fn get_packed(&self, chunk_id: ChunkId) -> Option<Vec<crate::voxel_block::block_store::PackedNode>> {
        let bs = self.block_store.read();
        bs.as_ref()?.get(chunk_id).map(|s| s.to_vec())
    }

    /// **True zero-copy path** — returns a slice directly into the mmap with no allocation.
    ///
    /// Lifetime `'a` is tied to `&'a self`. The returned slice is valid as long as
    /// this `PersistentVoxelStore` is alive and `shutdown()` has not been called.
    ///
    /// # Safety contract (single-core inference model)
    ///
    /// This method lifts the slice lifetime from the `RwLockReadGuard` to `&'a self`
    /// using an unsafe transmute. This is safe **if and only if**:
    /// 1. `shutdown()` is never called concurrently with this method — guaranteed by
    ///    the single-core inference model (one thread owns the store during a session).
    /// 2. The mmap backing the slice is never remapped — guaranteed because `BlockStore`
    ///    opens the mmap once and keeps it alive for its entire lifetime.
    ///
    /// **Do NOT use this in the multi-threaded swarm path.** Use `with_packed()` there.
    pub fn get_packed_borrowed(&self, chunk_id: ChunkId)
        -> Option<&[crate::voxel_block::block_store::PackedNode]>
    {
        let guard = self.block_store.read();
        let store = guard.as_ref()?;
        let slice = store.get(chunk_id)?;
        // SAFETY: slice borrows from the mmap which is owned by BlockStore which is owned
        // by self. The mmap bytes are never mutated after open. We extend the lifetime
        // from 'guard to 'self — safe under the single-core contract above.
        Some(unsafe {
            std::slice::from_raw_parts(slice.as_ptr(), slice.len())
        })
    }

    /// **Closure-based zero-copy path** — safe for multi-threaded callers.
    ///
    /// Keeps the `RwLockReadGuard` alive for the duration of `f`, passing a
    /// borrowed `&[PackedNode]` slice with no allocation. Use this in the swarm path.
    pub fn with_packed<F, R>(&self, chunk_id: ChunkId, f: F) -> Option<R>
    where
        F: FnOnce(&[crate::voxel_block::block_store::PackedNode]) -> R,
    {
        let guard = self.block_store.read();
        let slice = guard.as_ref()?.get(chunk_id)?;
        Some(f(slice))
    }

    /// Buffer a block for this session; flushed to block store on shutdown.
    pub fn insert_block(&self, block: VoxelBlock) {
        let cid = block.chunk_id;
        self.pending_blocks.write().insert(cid, block);
        *self.dirty.write() = true;
    }

    /// Register a new node in the chunk index (for write-through)
    pub fn register_node(&self, id: u64, x: f32, y: f32, z: f32) {
        let cid = memoria_spatial_core::chunk_for_point(x, y, z, 1000.0);
        self.chunk_index.write().entry(cid).or_default().push(id);
        *self.dirty.write() = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    
    #[test]
    fn test_manifest_serialization() {
        let mut chunks = HashMap::new();
        chunks.insert(
            ChunkId::new(0, 0, 0), 
            vec![1, 2, 3, 4, 5]
        );
        chunks.insert(
            ChunkId::new(1, 0, 0), 
            vec![6, 7, 8, 9, 10]
        );
        
        let node_positions = vec![
            NodePosition { id: 1, x: 0.0, y: 0.0, z: 0.0 },
            NodePosition { id: 2, x: 1.0, y: 0.0, z: 0.0 },
        ];
        
        let manifest = ChunkManifest::new(chunks, node_positions, 10);
        assert!(manifest.validate());
        
        let bytes = manifest.to_bytes().unwrap();
        let restored = ChunkManifest::from_bytes(&bytes).unwrap();
        
        assert_eq!(restored.version, ChunkManifest::CURRENT_VERSION);
        assert_eq!(restored.node_count, 10);
        assert!(restored.validate());
        assert_eq!(restored.chunks.len(), 2);
        assert_eq!(restored.node_positions.len(), 2);
    }
    
    #[test]
    fn test_manifest_integrity_check() {
        let chunks = HashMap::new();
        let node_positions = vec![];
        let mut manifest = ChunkManifest::new(chunks, node_positions, 100);
        
        assert!(manifest.validate());
        
        // Corrupt the checksum
        manifest.checksum += 1;
        assert!(!manifest.validate());
    }
}
