use crate::concurrency::epoch::EpochManager;
use crate::storage::data_structures::{
    EdgeRec, NodeRec, WalEntry, EDGE_FLAG_TOMBSTONE, NODE_FLAG_TOMBSTONE, WAL_ENTRY_ABORT_TX,
    WAL_ENTRY_BEGIN_TX, WAL_ENTRY_COMMIT_TX, WAL_ENTRY_EDGE_CREATE, WAL_ENTRY_EDGE_DELETE,
    WAL_ENTRY_NODE_CREATE, WAL_ENTRY_NODE_DELETE,
};
use anyhow::{anyhow, bail, Result};
use bytemuck::{bytes_of, from_bytes, Pod, Zeroable};
use memmap2::MmapMut;
use parking_lot::Mutex; // replace std::sync::Mutex
use std::fs::{File, OpenOptions};
use std::io::{Error, ErrorKind, Read, Result as IoResult, Write};
use std::mem::size_of;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

// Debug-only recursive lock detector
#[cfg(debug_assertions)]
thread_local! {
    static MANIFEST_LOCKED: std::cell::Cell<bool> = std::cell::Cell::new(false);
}

/// RAII guard that resets the recursive lock detector flag on drop
struct ManifestGuard<'a> {
    guard: parking_lot::MutexGuard<'a, StorageManifest>,
}

impl<'a> std::ops::Deref for ManifestGuard<'a> {
    type Target = StorageManifest;
    fn deref(&self) -> &Self::Target {
        &self.guard
    }
}

impl<'a> std::ops::DerefMut for ManifestGuard<'a> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.guard
    }
}

impl<'a> Drop for ManifestGuard<'a> {
    fn drop(&mut self) {
        #[cfg(debug_assertions)]
        {
            MANIFEST_LOCKED.with(|locked| locked.set(false));
        }
    }
}

const CURRENT_VERSION: u32 = 1;

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, Debug)]
pub struct NodesHeader {
    pub magic: u32,         // e.g. 0x47444E44 'G D N D'
    pub version: u32,       // bump as needed
    pub logical_len: u64,   // number of valid NodeRec entries
    pub next_id: u64,       // next node id to assign
    pub reserved: [u8; 32], // padding for future (use 32 for Pod compatibility)
}

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, Debug)]
pub struct EdgesHeader {
    pub magic: u32,
    pub version: u32,
    pub logical_len: u64,
    pub reserved: [u8; 32], // use 32 for Pod compatibility
}

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, Debug)]
pub struct OctreeHeader {
    pub magic: u32,
    pub version: u32,
    pub logical_len: u64,
    pub reserved: [u8; 32], // use 32 for Pod compatibility
}

#[repr(C)]
#[derive(Clone, Copy, Zeroable, Pod, Debug)]
pub struct WalHeader {
    pub magic: u32,
    pub version: u32,
    pub logical_len: u64,
    pub reserved: [u8; 32], // use 32 for Pod compatibility
}

pub(crate) const SEGMENT_HEADER_LEN: usize = std::mem::size_of::<NodesHeader>(); // This is now 64 bytes (4+4+8+8+32+8+8)
const SEGMENT_MAGIC: u32 = 0x4747_4442; // b"GGDB"

const MANIFEST_MAGIC: u32 = 0x4747_4d4e; // b"GGMN"
const MANIFEST_VERSION: u32 = 1;

// Compile-time invariants for safe WAL mmap decoding
const _: () = {
    use crate::storage::data_structures::WalEntry;
    use core::mem::{align_of, size_of};

    // If header and entries share the same segment, we require alignment
    assert!(
        SEGMENT_HEADER_LEN % align_of::<WalEntry>() == 0,
        "SEGMENT_HEADER_LEN must be a multiple of WalEntry alignment"
    );

    assert!(
        size_of::<WalEntry>() % align_of::<WalEntry>() == 0,
        "WalEntry size must be a multiple of its alignment"
    );
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SegmentKind {
    Nodes,
    Edges,
    Octree,
    Wal,
}

struct MappedFile {
    file: File,
    mmap: MmapMut,
    // track current logical size so we know when a fsync of metadata/size is needed
    current_len: u64,
}

impl MappedFile {
    fn flush_all(&mut self) -> IoResult<()> {
        // Ensure dirty pages are pushed to the kernel
        self.mmap.flush()?;
        // Ensure kernel writes hit stable storage (size/metadata included)
        self.file.sync_data()?;
        Ok(())
    }

    fn flush_header_range(&mut self, header_len: usize) -> IoResult<()> {
        self.mmap.flush_range(0, header_len)?;
        // Header lives within existing size, but still call sync_data to be safe across platforms
        self.file.sync_data()?;
        Ok(())
    }
}

// ---------- Header Read/Write Helpers ----------

fn read_nodes_header(map: &MmapMut) -> IoResult<NodesHeader> {
    let need = size_of::<NodesHeader>();
    if map.len() < need {
        return Err(Error::new(
            ErrorKind::UnexpectedEof,
            "nodes.dat too small for header",
        ));
    }
    // Safe: NodesHeader is Pod, map has at least header size.
    let hdr: NodesHeader = *from_bytes(&map[..need]);
    if hdr.magic != 0x47444E44
    /* G D N D */
    {
        return Err(Error::new(ErrorKind::InvalidData, "nodes.dat bad magic"));
    }
    Ok(hdr)
}

fn write_nodes_header(mapped: &mut MappedFile, hdr: &NodesHeader) -> IoResult<()> {
    let need = size_of::<NodesHeader>();
    if mapped.mmap.len() < need {
        return Err(Error::new(
            ErrorKind::UnexpectedEof,
            "nodes.dat too small for header write",
        ));
    }
    // Byte-wise copy to mmap start; Pod guarantees representation.
    let src = bytes_of(hdr);
    mapped.mmap[..need].copy_from_slice(src);
    // Flush just the header + sync to disk to ensure subsequent readers see it.
    mapped.flush_header_range(need)
}

fn read_edges_header(map: &MmapMut) -> IoResult<EdgesHeader> {
    let need = size_of::<EdgesHeader>();
    if map.len() < need {
        return Err(Error::new(
            ErrorKind::UnexpectedEof,
            "edges.csr too small for header",
        ));
    }
    let hdr: EdgesHeader = *from_bytes(&map[..need]);
    if hdr.magic != 0x47444547
    /* G D E G */
    {
        return Err(Error::new(ErrorKind::InvalidData, "edges.csr bad magic"));
    }
    Ok(hdr)
}

fn write_edges_header(mapped: &mut MappedFile, hdr: &EdgesHeader) -> IoResult<()> {
    let need = size_of::<EdgesHeader>();
    if mapped.mmap.len() < need {
        return Err(Error::new(
            ErrorKind::UnexpectedEof,
            "edges.csr too small for header write",
        ));
    }
    let src = bytes_of(hdr);
    mapped.mmap[..need].copy_from_slice(src);
    mapped.flush_header_range(need)
}

fn read_octree_header(map: &MmapMut) -> IoResult<OctreeHeader> {
    let need = size_of::<OctreeHeader>();
    if map.len() < need {
        return Err(Error::new(
            ErrorKind::UnexpectedEof,
            "octree.idx too small for header",
        ));
    }
    let hdr: OctreeHeader = *from_bytes(&map[..need]);
    if hdr.magic != 0x47444F43
    /* G D O C */
    {
        return Err(Error::new(ErrorKind::InvalidData, "octree.idx bad magic"));
    }
    Ok(hdr)
}

fn write_octree_header(mapped: &mut MappedFile, hdr: &OctreeHeader) -> IoResult<()> {
    let need = size_of::<OctreeHeader>();
    if mapped.mmap.len() < need {
        return Err(Error::new(
            ErrorKind::UnexpectedEof,
            "octree.idx too small for header write",
        ));
    }
    let src = bytes_of(hdr);
    mapped.mmap[..need].copy_from_slice(src);
    mapped.flush_header_range(need)
}

fn read_wal_header(map: &MmapMut) -> IoResult<WalHeader> {
    let need = size_of::<WalHeader>();
    if map.len() < need {
        return Err(Error::new(
            ErrorKind::UnexpectedEof,
            "store.wal too small for header",
        ));
    }
    let hdr: WalHeader = *from_bytes(&map[..need]);
    if hdr.magic != 0x47445741
    /* G D W A */
    {
        return Err(Error::new(ErrorKind::InvalidData, "store.wal bad magic"));
    }
    Ok(hdr)
}

fn write_wal_header(mapped: &mut MappedFile, hdr: &WalHeader) -> IoResult<()> {
    let need = size_of::<WalHeader>();
    if mapped.mmap.len() < need {
        return Err(Error::new(
            ErrorKind::UnexpectedEof,
            "store.wal too small for header write",
        ));
    }
    let src = bytes_of(hdr);
    mapped.mmap[..need].copy_from_slice(src);
    mapped.flush_header_range(need)
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct StorageManifest {
    magic: u32,
    version: u32,
    clean_shutdown: u8,
    _reserved: [u8; 7],
    nodes_len: u64,
    edges_len: u64,
    wal_len: u64,
    next_node_id: u64,
    /// Last LSN (Log Sequence Number) successfully checkpointed.
    /// Recovery can start from this LSN instead of replaying entire WAL.
    /// LSN is the index of the last WAL entry processed (0 means no checkpoint).
    checkpoint_lsn: u64,
}

impl StorageManifest {
    fn new() -> Self {
        StorageManifest {
            magic: MANIFEST_MAGIC,
            version: MANIFEST_VERSION,
            clean_shutdown: 0,
            _reserved: [0; 7],
            nodes_len: 0,
            edges_len: 0,
            wal_len: 0,
            next_node_id: 1, // Start node IDs at 1 (ID 0 reserved)
            checkpoint_lsn: 0,
        }
    }

    fn is_clean(&self) -> bool {
        self.clean_shutdown != 0
    }

    fn set_clean(&mut self, clean: bool) {
        self.clean_shutdown = if clean { 1 } else { 0 };
    }
}

fn load_manifest(path: &Path) -> Result<StorageManifest> {
    if !path.exists() {
        return Ok(StorageManifest::new());
    }

    let mut file = File::open(path)?;
    let expected_len = std::mem::size_of::<StorageManifest>() as u64;
    if file.metadata()?.len() != expected_len {
        return Ok(StorageManifest::new());
    }

    let mut buf = vec![0u8; expected_len as usize];
    file.read_exact(&mut buf)?;
    let manifest = *bytemuck::from_bytes::<StorageManifest>(&buf);

    if manifest.magic != MANIFEST_MAGIC || manifest.version != MANIFEST_VERSION {
        Ok(StorageManifest::new())
    } else {
        Ok(manifest)
    }
}

fn write_manifest(path: &Path, manifest: &StorageManifest) -> Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)?;
    file.write_all(bytes_of(manifest))?;
    file.sync_all()?;
    Ok(())
}

fn open_segment(path: &Path, initial_size: u64, kind: SegmentKind) -> Result<MappedFile> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .open(path)?;

    let expected_size = SEGMENT_HEADER_LEN as u64 + initial_size;
    let current_len = file.metadata()?.len();
    if current_len < expected_size {
        file.set_len(expected_size)?;
    }

    let mut mmap = unsafe { MmapMut::map_mut(&file)? };

    // Initialize header if not present or invalid
    match kind {
        SegmentKind::Nodes => {
            if mmap.len() >= std::mem::size_of::<NodesHeader>() {
                let existing_header: NodesHeader =
                    *from_bytes(&mmap[0..std::mem::size_of::<NodesHeader>()]);
                if existing_header.magic != 0x47444E44 {
                    let new_header = NodesHeader {
                        magic: 0x47444E44, // G D N D
                        version: CURRENT_VERSION,
                        logical_len: 0,
                        next_id: 0,
                        reserved: [0; 32],
                    };
                    let header_bytes = bytes_of(&new_header);
                    mmap[0..header_bytes.len()].copy_from_slice(header_bytes);
                    mmap.flush()?;
                    file.sync_all()?;
                }
            } else {
                return Err(anyhow!("Mmap too small to contain header"));
            }
        }
        SegmentKind::Edges => {
            if mmap.len() >= std::mem::size_of::<EdgesHeader>() {
                let existing_header: EdgesHeader =
                    *from_bytes(&mmap[0..std::mem::size_of::<EdgesHeader>()]);
                if existing_header.magic != 0x47444547 {
                    let new_header = EdgesHeader {
                        magic: 0x47444547, // G D E G
                        version: CURRENT_VERSION,
                        logical_len: 0,
                        reserved: [0; 32],
                    };
                    let header_bytes = bytes_of(&new_header);
                    mmap[0..header_bytes.len()].copy_from_slice(header_bytes);
                    mmap.flush()?;
                    file.sync_all()?;
                }
            } else {
                return Err(anyhow!("Mmap too small to contain header"));
            }
        }
        SegmentKind::Octree => {
            if mmap.len() >= std::mem::size_of::<OctreeHeader>() {
                let existing_header: OctreeHeader =
                    *from_bytes(&mmap[0..std::mem::size_of::<OctreeHeader>()]);
                if existing_header.magic != 0x47444F43 {
                    let new_header = OctreeHeader {
                        magic: 0x47444F43, // G D O C
                        version: CURRENT_VERSION,
                        logical_len: 0,
                        reserved: [0; 32],
                    };
                    let header_bytes = bytes_of(&new_header);
                    mmap[0..header_bytes.len()].copy_from_slice(header_bytes);
                    mmap.flush()?;
                    file.sync_all()?;
                }
            } else {
                return Err(anyhow!("Mmap too small to contain header"));
            }
        }
        SegmentKind::Wal => {
            if mmap.len() >= std::mem::size_of::<WalHeader>() {
                let existing_header: WalHeader =
                    *from_bytes(&mmap[0..std::mem::size_of::<WalHeader>()]);
                if existing_header.magic != 0x47445741 {
                    let new_header = WalHeader {
                        magic: 0x47445741, // G D W A
                        version: CURRENT_VERSION,
                        logical_len: 0,
                        reserved: [0; 32],
                    };
                    let header_bytes = bytes_of(&new_header);
                    mmap[0..header_bytes.len()].copy_from_slice(header_bytes);
                    mmap.flush()?;
                    file.sync_all()?;
                }
            } else {
                return Err(anyhow!("Mmap too small to contain header"));
            }
        }
    };

    let file_len = file.metadata()?.len();
    Ok(MappedFile {
        file,
        mmap,
        current_len: file_len,
    })
}

fn write_segment_file_nodes(path: &std::path::Path, records: &[NodeRec]) -> Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)?;

    // Write header first
    let header = NodesHeader {
        magic: 0x47444E44, // G D N D
        version: CURRENT_VERSION,
        logical_len: std::mem::size_of_val(records) as u64,
        next_id: 0,
        reserved: [0; 32],
    };
    let header_bytes = bytes_of(&header);
    file.write_all(header_bytes)?;

    // Write records
    for record in records {
        let record_bytes = bytes_of(record);
        file.write_all(record_bytes)?;
    }

    file.sync_all()?;
    Ok(())
}

fn write_segment_file_edges(path: &std::path::Path, records: &[EdgeRec]) -> Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)?;

    // Write header first
    let header = EdgesHeader {
        magic: 0x47444547, // G D E G
        version: CURRENT_VERSION,
        logical_len: std::mem::size_of_val(records) as u64,
        reserved: [0; 32],
    };
    let header_bytes = bytes_of(&header);
    file.write_all(header_bytes)?;

    // Write records
    for record in records {
        let record_bytes = bytes_of(record);
        file.write_all(record_bytes)?;
    }

    file.sync_all()?;
    Ok(())
}

fn read_header(mmap: &MmapMut, kind: SegmentKind) -> Result<Box<dyn std::any::Any + Send>> {
    match kind {
        SegmentKind::Nodes => {
            if mmap.len() >= std::mem::size_of::<NodesHeader>() {
                let header: NodesHeader = *from_bytes(&mmap[0..std::mem::size_of::<NodesHeader>()]);
                Ok(Box::new(header))
            } else {
                Err(anyhow!("Mmap too small for NodesHeader"))
            }
        }
        SegmentKind::Edges => {
            if mmap.len() >= std::mem::size_of::<EdgesHeader>() {
                let header: EdgesHeader = *from_bytes(&mmap[0..std::mem::size_of::<EdgesHeader>()]);
                Ok(Box::new(header))
            } else {
                Err(anyhow!("Mmap too small for EdgesHeader"))
            }
        }
        SegmentKind::Octree => {
            if mmap.len() >= std::mem::size_of::<OctreeHeader>() {
                let header: OctreeHeader =
                    *from_bytes(&mmap[0..std::mem::size_of::<OctreeHeader>()]);
                Ok(Box::new(header))
            } else {
                Err(anyhow!("Mmap too small for OctreeHeader"))
            }
        }
        SegmentKind::Wal => {
            if mmap.len() >= std::mem::size_of::<WalHeader>() {
                let header: WalHeader = *from_bytes(&mmap[0..std::mem::size_of::<WalHeader>()]);
                Ok(Box::new(header))
            } else {
                Err(anyhow!("Mmap too small for WalHeader"))
            }
        }
    }
}

pub struct StorageManager {
    base_path: std::path::PathBuf,
    nodes: Mutex<MappedFile>,
    edges: Mutex<MappedFile>,
    octree: Mutex<MappedFile>,
    wal: Mutex<MappedFile>,
    manifest_path: std::path::PathBuf,
    manifest: Mutex<StorageManifest>,
    is_replaying: AtomicBool,
    /// Epoch manager for MVCC support
    epoch_manager: Arc<EpochManager>,
}

impl StorageManager {
    pub fn open(
        base_path: impl AsRef<Path>,
        initial_node_size: u64,
        initial_edge_size: u64,
        initial_octree_size: u64,
        initial_wal_size: u64,
    ) -> Result<Self> {
        let base_path_buf = base_path.as_ref().to_path_buf();
        std::fs::create_dir_all(&base_path_buf)?;

        let nodes_path = base_path_buf.join("nodes.dat");
        let edges_path = base_path_buf.join("edges.csr");
        let octree_path = base_path_buf.join("octree.idx");
        let wal_path = base_path_buf.join("store.wal");
        let manifest_path = base_path_buf.join("manifest.meta");
        let manifest = load_manifest(&manifest_path)?;

        let nodes_file = open_segment(&nodes_path, initial_node_size, SegmentKind::Nodes)?;
        let edges_file = open_segment(&edges_path, initial_edge_size, SegmentKind::Edges)?;
        let octree_file = open_segment(&octree_path, initial_octree_size, SegmentKind::Octree)?;
        let wal_file = open_segment(&wal_path, initial_wal_size, SegmentKind::Wal)?;

        let storage_manager = StorageManager {
            base_path: base_path_buf,
            nodes: Mutex::new(nodes_file),
            edges: Mutex::new(edges_file),
            octree: Mutex::new(octree_file),
            wal: Mutex::new(wal_file),
            manifest_path,
            manifest: Mutex::new(manifest),
            is_replaying: AtomicBool::new(false),
            epoch_manager: Arc::new(EpochManager::new()),
        };

        // Load manifest next_node_id from the actual file if available
        {
            let nodes_lock = storage_manager.nodes.lock();
            let node_size = std::mem::size_of::<NodeRec>() as u64;
            let next_node_id = if nodes_lock.mmap.len() > SEGMENT_HEADER_LEN {
                let header: NodesHeader =
                    *from_bytes(&nodes_lock.mmap[0..std::mem::size_of::<NodesHeader>()]);
                if header.logical_len == 0 {
                    0
                } else {
                    header.logical_len / node_size
                }
            } else {
                0
            };
            drop(nodes_lock);

            let mut manifest_lock = storage_manager.manifest.lock();
            if manifest_lock.next_node_id == 0 {
                manifest_lock.next_node_id = next_node_id;
            }
        }

        let needs_replay = {
            let manifest_lock = storage_manager.manifest.lock();
            !manifest_lock.is_clean() || {
                let wal_lock = storage_manager.wal.lock();
                if wal_lock.mmap.len() > SEGMENT_HEADER_LEN {
                    let header: WalHeader =
                        *from_bytes(&wal_lock.mmap[0..std::mem::size_of::<WalHeader>()]);
                    header.logical_len > 0
                } else {
                    false
                }
            }
        };

        println!("Before replay: needs replay = {needs_replay}");
        if needs_replay {
            storage_manager.replay_wal()?;
        }
        eprintln!("[DEBUG] WAL replay complete, acquiring manifest lock...");

        {
            let mut manifest_lock = storage_manager.manifest.lock();
            eprintln!("[DEBUG] Manifest lock acquired, writing manifest...");
            manifest_lock.set_clean(false);
            write_manifest(&storage_manager.manifest_path, &manifest_lock)?;
            eprintln!("[DEBUG] Manifest written successfully");
        }
        eprintln!("[DEBUG] StorageManager::open() returning");

        Ok(storage_manager)
    }

    /// Get a reference to the epoch manager for MVCC operations.
    pub fn epoch_manager(&self) -> &Arc<EpochManager> {
        &self.epoch_manager
    }

    /// Get the base path where storage files are located.
    pub fn base_path(&self) -> &std::path::Path {
        &self.base_path
    }

    /// Acquire the manifest lock with recursive lock detection in debug builds.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if the manifest is already locked by the current thread.
    /// This prevents recursive lock bugs.
    ///
    /// # Safety
    ///
    /// The caller must ensure the lock is released (dropped) before calling this again
    /// on the same thread. The flag is automatically reset when the guard is dropped
    /// via explicit drop() or scope exit.
    #[inline]
    fn lock_manifest(&self) -> ManifestGuard<'_> {
        #[cfg(debug_assertions)]
        {
            MANIFEST_LOCKED.with(|locked| {
                assert!(
                    !locked.get(),
                    "🚨 RECURSIVE MANIFEST LOCK DETECTED! 🚨\n\
                     The manifest lock is already held by this thread.\n\
                     This indicates a recursive lock bug that will deadlock in release builds.\n\
                     Check the call stack for lock_manifest() → function → lock_manifest() patterns."
                );
                locked.set(true);
            });
        }

        let guard = self.manifest.lock();
        ManifestGuard { guard }
    }

    /// Create a consistent read snapshot for MVCC operations.
    ///
    /// This provides a consistent view of the database as of the current time,
    /// enabling readers to see a consistent snapshot without blocking writers.
    pub fn create_read_snapshot(self: &Arc<Self>) -> crate::concurrency::snapshot::ReadSnapshot {
        use crate::concurrency::snapshot::TransactionBuilder;
        let builder = TransactionBuilder::new(self.epoch_manager.clone(), self.clone());
        builder.begin_read_only()
    }

    #[inline]
    fn nodes_data_capacity(&self) -> usize {
        let nodes_lock = self.nodes.lock();
        nodes_lock.mmap.len().saturating_sub(SEGMENT_HEADER_LEN)
    }

    #[inline]
    fn edges_data_capacity(&self) -> usize {
        let edges_lock = self.edges.lock();
        edges_lock.mmap.len().saturating_sub(SEGMENT_HEADER_LEN)
    }

    #[inline]
    fn wal_data_capacity(&self) -> usize {
        let wal_lock = self.wal.lock();
        wal_lock.mmap.len().saturating_sub(SEGMENT_HEADER_LEN)
    }

    fn write_nodes_header(&self) {
        let mut nodes_lock = self.nodes.lock();
        let header: NodesHeader =
            *from_bytes(&nodes_lock.mmap[0..std::mem::size_of::<NodesHeader>()]);
        write_nodes_header(&mut nodes_lock, &header).expect("Failed to write nodes header");
    }

    fn write_edges_header(&self) {
        let mut edges_lock = self.edges.lock();
        let header: EdgesHeader =
            *from_bytes(&edges_lock.mmap[0..std::mem::size_of::<EdgesHeader>()]);
        write_edges_header(&mut edges_lock, &header).expect("Failed to write edges header");
    }

    fn write_octree_header(&self) {
        let mut octree_lock = self.octree.lock();
        let header: OctreeHeader =
            *from_bytes(&octree_lock.mmap[0..std::mem::size_of::<OctreeHeader>()]);
        write_octree_header(&mut octree_lock, &header).expect("Failed to write octree header");
    }

    fn write_wal_header(&self) {
        let mut wal_lock = self.wal.lock();
        let header: WalHeader = *from_bytes(&wal_lock.mmap[0..std::mem::size_of::<WalHeader>()]);
        write_wal_header(&mut wal_lock, &header).expect("Failed to write wal header");
    }

    /// Internal helper - assumes manifest lock is already held
    /// NEVER call this unless you already have the manifest lock!
    fn update_manifest_lengths_inner(
        &self,
        manifest_lock: &mut parking_lot::MutexGuard<StorageManifest>,
    ) -> Result<()> {
        let nodes_lock = self.nodes.lock();
        let edges_lock = self.edges.lock();
        let wal_lock = self.wal.lock();

        if nodes_lock.mmap.len() > std::mem::size_of::<NodesHeader>() {
            let header: NodesHeader =
                *from_bytes(&nodes_lock.mmap[0..std::mem::size_of::<NodesHeader>()]);
            manifest_lock.nodes_len = header.logical_len;
        }

        if edges_lock.mmap.len() > std::mem::size_of::<EdgesHeader>() {
            let header: EdgesHeader =
                *from_bytes(&edges_lock.mmap[0..std::mem::size_of::<EdgesHeader>()]);
            manifest_lock.edges_len = header.logical_len;
        }

        if wal_lock.mmap.len() > std::mem::size_of::<WalHeader>() {
            let header: WalHeader =
                *from_bytes(&wal_lock.mmap[0..std::mem::size_of::<WalHeader>()]);
            manifest_lock.wal_len = header.logical_len;
        }

        Ok(())
    }

    /// Public helper - acquires its own manifest lock
    fn update_manifest_lengths(&self) -> Result<()> {
        let mut manifest_lock = self.lock_manifest();
        self.update_manifest_lengths_inner(&mut manifest_lock.guard)
    }

    fn write_manifest_file(&self) -> Result<()> {
        let manifest_lock = self.manifest.lock();
        write_manifest(&self.manifest_path, &manifest_lock)
    }

    fn mark_dirty(&self) -> Result<()> {
        let mut manifest_lock = self.lock_manifest();
        manifest_lock.set_clean(false);
        // Use _inner variant to avoid recursive lock (Bug #4 fix)
        // Need to convert ManifestGuard to MutexGuard reference
        self.update_manifest_lengths_inner(&mut manifest_lock.guard)?;
        if self.is_replaying.load(Ordering::Relaxed) {
            return Ok(());
        }
        drop(manifest_lock); // Explicit drop before calling write_manifest_file
        self.write_manifest_file()
    }

    fn persist_manifest(&self, clean: bool) -> Result<()> {
        let mut manifest_lock = self.lock_manifest();
        manifest_lock.set_clean(clean);
        self.update_manifest_lengths_inner(&mut manifest_lock.guard)?;
        drop(manifest_lock); // Explicit drop before calling write_manifest_file
        self.write_manifest_file()
    }

    pub fn sync_all(&self) -> Result<()> {
        self.write_nodes_header();
        self.write_edges_header();
        self.write_octree_header();
        self.write_wal_header();

        {
            let mut nodes_lock = self.nodes.lock();
            nodes_lock.flush_all()?;
        }
        {
            let mut edges_lock = self.edges.lock();
            edges_lock.flush_all()?;
        }
        {
            let mut octree_lock = self.octree.lock();
            octree_lock.flush_all()?;
        }
        {
            let mut wal_lock = self.wal.lock();
            wal_lock.flush_all()?;
        }

        self.update_manifest_lengths()?;
        self.write_manifest_file()
    }

    fn ensure_node_capacity(&self, required_count: u64) -> Result<()> {
        eprintln!("[ENSURE_CAP] Entry: required_count={}", required_count);
        let node_size = std::mem::size_of::<NodeRec>() as u64;
        let required_len = required_count * node_size;
        eprintln!("[ENSURE_CAP] Calling nodes_data_capacity()");
        let capacity = self.nodes_data_capacity() as u64;
        eprintln!(
            "[ENSURE_CAP] nodes_data_capacity()={}, required_len={}",
            capacity, required_len
        );

        if required_len > capacity {
            let new_size = required_len.next_power_of_two().max(node_size);
            eprintln!("[ENSURE_CAP] About to call resize_nodes({})", new_size);
            self.resize_nodes(new_size)?;
            eprintln!("[ENSURE_CAP] resize_nodes() returned");
        }

        eprintln!("[ENSURE_CAP] About to acquire nodes.lock()");
        let needs_dirty = {
            let mut nodes_lock = self.nodes.lock();
            eprintln!("[ENSURE_CAP] nodes.lock() acquired");
            let needs_update = if nodes_lock.mmap.len() > std::mem::size_of::<NodesHeader>() {
                let mut header: NodesHeader =
                    *from_bytes(&nodes_lock.mmap[0..std::mem::size_of::<NodesHeader>()]);
                eprintln!(
                    "[ENSURE_CAP] header.logical_len={}, required_len={}",
                    header.logical_len, required_len
                );
                if required_len > header.logical_len {
                    header.logical_len = required_len;
                    let header_bytes = bytes_of(&header);
                    nodes_lock.mmap[0..header_bytes.len()].copy_from_slice(header_bytes);
                    // Header already written inline above - no need to call write_nodes_header()
                    eprintln!("[ENSURE_CAP] Header updated, needs_dirty=true");
                    true
                } else {
                    eprintln!("[ENSURE_CAP] Header OK, needs_dirty=false");
                    false
                }
            } else {
                eprintln!("[ENSURE_CAP] mmap too small, needs_dirty=false");
                false
            };
            needs_update
        }; // Drop nodes_lock here (RAII)
        eprintln!(
            "[ENSURE_CAP] nodes.lock() dropped, needs_dirty={}",
            needs_dirty
        );

        // Call mark_dirty() AFTER dropping nodes_lock to avoid lock-ordering violation
        if needs_dirty {
            eprintln!("[ENSURE_CAP] About to call mark_dirty()");
            self.mark_dirty()?;
            eprintln!("[ENSURE_CAP] mark_dirty() returned");
        }
        eprintln!("[ENSURE_CAP] Returning OK");
        Ok(())
    }

    pub fn reserve_node_slot(&self) -> Result<u64> {
        eprintln!("[RESERVE] About to acquire manifest.lock()");
        let mut manifest_lock = self.manifest.lock();
        eprintln!("[RESERVE] manifest.lock() acquired");
        let id = manifest_lock.next_node_id;
        manifest_lock.next_node_id += 1;
        drop(manifest_lock);
        eprintln!("[RESERVE] manifest.lock() dropped, id={}", id);

        eprintln!("[RESERVE] About to re-acquire manifest.lock() for required_count");
        let required_count = {
            let manifest_lock = self.manifest.lock();
            manifest_lock.next_node_id
        };
        eprintln!(
            "[RESERVE] required_count={}, about to call ensure_node_capacity()",
            required_count
        );
        self.ensure_node_capacity(required_count)?;
        eprintln!("[RESERVE] ensure_node_capacity() returned");
        Ok(id)
    }

    pub fn write_node_at(&self, record: &NodeRec) -> Result<()> {
        self.ensure_node_capacity(record.id + 1)?;
        let node_size = std::mem::size_of::<NodeRec>() as u64;
        let offset = SEGMENT_HEADER_LEN as u64 + record.id * node_size;
        {
            let mut nodes_lock = self.nodes.lock();
            let mmap_slice = &mut nodes_lock.mmap[offset as usize..(offset + node_size) as usize];
            mmap_slice.copy_from_slice(bytes_of(record));
        } // Drop nodes_lock here (RAII)

        // Call mark_dirty() AFTER dropping nodes_lock to avoid lock-ordering violation
        self.mark_dirty()
    }

    fn read_node_raw(&self, node_id: u64) -> Result<NodeRec> {
        let node_size = std::mem::size_of::<NodeRec>() as u64;
        let total_nodes = {
            let nodes_lock = self.nodes.lock();
            if nodes_lock.mmap.len() > std::mem::size_of::<NodesHeader>() {
                let header: NodesHeader =
                    *from_bytes(&nodes_lock.mmap[0..std::mem::size_of::<NodesHeader>()]);
                if node_size == 0 {
                    0
                } else {
                    (header.logical_len / node_size) as u64
                }
            } else {
                0
            }
        };

        if node_id >= total_nodes {
            bail!("Node with ID {node_id} out of bounds ({total_nodes} nodes persisted)");
        }

        let offset = SEGMENT_HEADER_LEN as u64 + node_id * node_size;
        let nodes_lock = self.nodes.lock();
        let mmap_slice = &nodes_lock.mmap[offset as usize..(offset + node_size) as usize];
        let node_rec = bytemuck::from_bytes::<NodeRec>(mmap_slice);
        Ok(*node_rec)
    }

    pub fn get_node_record(&self, node_id: u64) -> Result<NodeRec> {
        self.read_node_raw(node_id)
    }

    pub fn read_edge_raw(&self, index: u32) -> Result<EdgeRec> {
        let edge_size = std::mem::size_of::<EdgeRec>();
        let offset = SEGMENT_HEADER_LEN + index as usize * edge_size;
        let edges_lock = self.edges.lock();
        if offset + edge_size > edges_lock.mmap.len() {
            bail!("Edge index {index} out of bounds");
        }
        let mmap_slice = &edges_lock.mmap[offset..offset + edge_size];
        let edge_rec = bytemuck::from_bytes::<EdgeRec>(mmap_slice);
        Ok(*edge_rec)
    }

    fn write_edge_raw(&self, index: u32, record: &EdgeRec) -> Result<()> {
        let edge_size = std::mem::size_of::<EdgeRec>();
        let offset = SEGMENT_HEADER_LEN + index as usize * edge_size;
        let mut edges_lock = self.edges.lock();
        if offset + edge_size > edges_lock.mmap.len() {
            bail!("Edge index {index} out of bounds");
        }
        let mmap_slice = &mut edges_lock.mmap[offset..offset + edge_size];
        mmap_slice.copy_from_slice(bytes_of(record));
        self.mark_dirty()
    }

    pub fn register_edge_for_node(&self, node_id: u64, edge_index: u32) -> Result<()> {
        let mut node = self.read_node_raw(node_id)?;
        if node.flags & NODE_FLAG_TOMBSTONE != 0 {
            return Ok(());
        }
        if node.edge_len == 0 {
            node.edge_off = edge_index;
        }
        node.edge_len = node.edge_len.checked_add(1).ok_or_else(|| {
            anyhow!("edge length overflow while registering edge for node {node_id}")
        })?;
        self.write_node_at(&node)?;
        Ok(())
    }

    pub fn tombstone_node(&self, node_id: u64) -> Result<()> {
        let mut node = match self.read_node_raw(node_id) {
            Ok(n) => n,
            Err(_) => return Ok(()),
        };
        if node.flags & NODE_FLAG_TOMBSTONE != 0 {
            return Ok(());
        }

        if node.edge_len > 0 {
            self.tombstone_edges_for_node(&node)?;
        }

        node.flags |= NODE_FLAG_TOMBSTONE;
        node.edge_off = 0;
        node.edge_len = 0;
        self.write_node_at(&node)?;
        Ok(())
    }

    fn tombstone_edges_for_node(&self, node: &NodeRec) -> Result<()> {
        if node.edge_len == 0 {
            return Ok(());
        }

        let start = node.edge_off as usize;
        let end = start + node.edge_len as usize;
        for idx in start..end {
            let mut edge = self.read_edge_raw(idx as u32)?;
            if edge.flags & EDGE_FLAG_TOMBSTONE != 0 {
                continue;
            }
            edge.flags |= EDGE_FLAG_TOMBSTONE;
            self.write_edge_raw(idx as u32, &edge)?;
        }
        Ok(())
    }

    pub fn tombstone_edge(&self, src_node_id: u64, dst_node_id: u64) -> Result<()> {
        let node = match self.read_node_raw(src_node_id) {
            Ok(n) => n,
            Err(_) => return Ok(()),
        };

        let start = node.edge_off as usize;
        let end = start + node.edge_len as usize;
        for idx in start..end {
            let mut edge = self.read_edge_raw(idx as u32)?;
            if edge.flags & EDGE_FLAG_TOMBSTONE != 0 {
                continue;
            }
            if edge.dst == dst_node_id {
                edge.flags |= EDGE_FLAG_TOMBSTONE;
                self.write_edge_raw(idx as u32, &edge)?;
                break;
            }
        }
        Ok(())
    }

    fn expand_wal_to_capacity(&self, min_capacity_bytes: u64) -> Result<()> {
        let current_capacity = {
            let wal_lock = self.wal.lock();
            wal_lock.mmap.len().saturating_sub(SEGMENT_HEADER_LEN) as u64
        };

        if min_capacity_bytes <= current_capacity {
            return Ok(());
        }

        // Grow geometrically to reduce future reallocations
        let mut target_capacity = min_capacity_bytes.max(current_capacity.saturating_mul(2)).max(1);

        let wal_path = self.base_path.join("store.wal");
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .open(&wal_path)?;

        let total_len = SEGMENT_HEADER_LEN as u64 + target_capacity;
        file.set_len(total_len)?;

        let mut wal_lock = self.wal.lock();
        wal_lock.mmap = unsafe {
            MmapMut::map_mut(&file)
                .map_err(|e| anyhow!("Failed to remap WAL {}: {}", wal_path.display(), e))?
        };
        wal_lock.current_len = total_len;
        Ok(())
    }

    fn ensure_wal_capacity_for_append(&self, additional_bytes: u64) -> Result<()> {
        loop {
            let (logical_len, capacity) = {
                let wal_lock = self.wal.lock();
                if wal_lock.mmap.len() <= SEGMENT_HEADER_LEN {
                    (0, 0)
                } else {
                    let header: WalHeader =
                        *from_bytes(&wal_lock.mmap[0..std::mem::size_of::<WalHeader>()]);
                    (
                        header.logical_len,
                        wal_lock.mmap.len().saturating_sub(SEGMENT_HEADER_LEN) as u64,
                    )
                }
            };

            if logical_len + additional_bytes <= capacity && capacity > 0 {
                return Ok(());
            }

            let required = logical_len + additional_bytes;
            let target = if capacity == 0 {
                required.next_power_of_two()
            } else {
                required.max(capacity.saturating_mul(2))
            };

            self.expand_wal_to_capacity(target)?;
        }
    }

    pub fn append_wal_entry(&self, entry: &WalEntry) -> Result<()> {
        let entry_bytes = bytes_of(entry);
        let entry_size = entry_bytes.len() as u64;

        self.ensure_wal_capacity_for_append(entry_size)?;

        let data_offset = SEGMENT_HEADER_LEN as u64;
        {
            let mut wal_lock = self.wal.lock();
            let wal_header: WalHeader =
                *from_bytes(&wal_lock.mmap[0..std::mem::size_of::<WalHeader>()]);
            let actual_offset = data_offset + wal_header.logical_len;

            let mmap_slice =
                &mut wal_lock.mmap[actual_offset as usize..(actual_offset + entry_size) as usize];
            mmap_slice.copy_from_slice(entry_bytes);

            // Update header inline - no need to call write_wal_header()
            let mut new_header = wal_header;
            new_header.logical_len += entry_size;
            let header_bytes = bytes_of(&new_header);
            wal_lock.mmap[0..header_bytes.len()].copy_from_slice(header_bytes);

            wal_lock
                .mmap
                .flush_range(actual_offset as usize, entry_size as usize)
                .map_err(|e| anyhow!("Failed to flush WAL entry: {}", e))?;
            wal_lock
                .mmap
                .flush_range(0, std::mem::size_of::<WalHeader>())
                .map_err(|e| anyhow!("Failed to flush WAL header: {}", e))?;
        } // Drop wal_lock here (RAII)

        // Call mark_dirty() AFTER dropping wal_lock to avoid lock-ordering violation
        self.mark_dirty()
    }

    fn clear_wal(&self) -> Result<()> {
        // Reset WAL logical length to 0 without resizing the file
        // This preserves the WAL file capacity for future entries
        let mut wal_lock = self.wal.lock();
        if wal_lock.mmap.len() > std::mem::size_of::<WalHeader>() {
            let mut header: WalHeader =
                *from_bytes(&wal_lock.mmap[0..std::mem::size_of::<WalHeader>()]);
            header.logical_len = 0;
            let header_bytes = bytes_of(&header);
            wal_lock.mmap[0..header_bytes.len()].copy_from_slice(header_bytes);
        }
        drop(wal_lock);

        self.write_wal_header();
        self.mark_dirty()?;
        Ok(())
    }

    pub fn resize_nodes(&self, new_data_len: u64) -> Result<()> {
        let nodes_path = self.base_path.join("nodes.dat");
        let total_len = new_data_len + SEGMENT_HEADER_LEN as u64;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&nodes_path)?;

        file.set_len(total_len)?;
        let actual_file_len = file.metadata()?.len();
        if actual_file_len != total_len {
            return Err(anyhow!(
                "Failed to set file length for {}. Expected {}, got {}",
                nodes_path.display(),
                total_len,
                actual_file_len
            ));
        }

        // We need to properly update the mmap reference
        let mut nodes_lock = self.nodes.lock();
        nodes_lock.mmap = unsafe {
            MmapMut::map_mut(&file)
                .map_err(|e| anyhow!("Failed to remap file {}: {}", nodes_path.display(), e))?
        };
        nodes_lock.current_len = actual_file_len;
        drop(nodes_lock);

        self.write_nodes_header();
        self.mark_dirty()
    }

    pub fn resize_edges(&self, new_data_len: u64) -> Result<()> {
        let edges_path = self.base_path.join("edges.csr");
        let total_len = new_data_len + SEGMENT_HEADER_LEN as u64;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&edges_path)?;

        file.set_len(total_len)?;
        let actual_file_len = file.metadata()?.len();
        if actual_file_len != total_len {
            return Err(anyhow!(
                "Failed to set file length for {}. Expected {}, got {}",
                edges_path.display(),
                total_len,
                actual_file_len
            ));
        }

        let mut edges_lock = self.edges.lock();
        edges_lock.mmap = unsafe {
            MmapMut::map_mut(&file)
                .map_err(|e| anyhow!("Failed to remap file {}: {}", edges_path.display(), e))?
        };
        edges_lock.current_len = actual_file_len;
        drop(edges_lock);

        self.write_edges_header();
        self.mark_dirty()
    }

    #[allow(dead_code)]
    pub fn resize_octree(&self, new_data_len: u64) -> Result<()> {
        let octree_path = self.base_path.join("octree.idx");
        let total_len = new_data_len + SEGMENT_HEADER_LEN as u64;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&octree_path)?;

        file.set_len(total_len)?;
        let actual_file_len = file.metadata()?.len();
        if actual_file_len != total_len {
            return Err(anyhow!(
                "Failed to set file length for {}. Expected {}, got {}",
                octree_path.display(),
                total_len,
                actual_file_len
            ));
        }

        let mut octree_lock = self.octree.lock();
        octree_lock.mmap = unsafe {
            MmapMut::map_mut(&file)
                .map_err(|e| anyhow!("Failed to remap file {}: {}", octree_path.display(), e))?
        };
        octree_lock.current_len = actual_file_len;
        drop(octree_lock);

        self.write_octree_header();
        self.mark_dirty()
    }

    pub fn resize_wal(&self, new_data_len: u64) -> Result<()> {
        let wal_path = self.base_path.join("store.wal");
        let total_len = new_data_len + SEGMENT_HEADER_LEN as u64;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false) // We're using set_len to grow/shrink as needed
            .open(&wal_path)?;

        file.set_len(total_len)?;
        let actual_file_len = file.metadata()?.len();
        if actual_file_len != total_len {
            return Err(anyhow!(
                "Failed to set file length for {}. Expected {}, got {}",
                wal_path.display(),
                total_len,
                actual_file_len
            ));
        }

        let mut wal_lock = self.wal.lock();
        wal_lock.mmap = unsafe {
            MmapMut::map_mut(&file)
                .map_err(|e| anyhow!("Failed to remap file {}: {}", wal_path.display(), e))?
        };
        wal_lock.current_len = actual_file_len;
        drop(wal_lock);

        // Reset WAL header logical_len to 0 since we're clearing it
        let mut wal_lock = self.wal.lock();
        let mut header: WalHeader =
            *from_bytes(&wal_lock.mmap[0..std::mem::size_of::<WalHeader>()]);
        header.logical_len = 0;
        let header_bytes = bytes_of(&header);
        wal_lock.mmap[0..header_bytes.len()].copy_from_slice(header_bytes);
        drop(wal_lock);

        self.write_wal_header();
        self.mark_dirty()
    }

    pub fn compact(&self) -> Result<()> {
        use std::fs;

        let node_size = std::mem::size_of::<NodeRec>();
        let edge_size = std::mem::size_of::<EdgeRec>();
        if node_size == 0 || edge_size == 0 {
            return Ok(());
        }

        // Figure out how many nodes we have
        let total_nodes = {
            let nodes_lock = self.nodes.lock();
            if nodes_lock.mmap.len() > std::mem::size_of::<NodesHeader>() {
                let header: NodesHeader =
                    *from_bytes(&nodes_lock.mmap[0..std::mem::size_of::<NodesHeader>()]);
                header.logical_len as usize / node_size
            } else {
                0
            }
        };

        let mut new_nodes: Vec<NodeRec> = Vec::with_capacity(total_nodes);
        let mut new_edges: Vec<EdgeRec> = Vec::new();

        for id in 0..total_nodes {
            let mut node = match self.read_node_raw(id as u64) {
                Ok(n) => n,
                Err(_) => NodeRec {
                    id: id as u64,
                    morton_code: 0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    edge_off: 0,
                    edge_len: 0,
                    flags: 0,
                    begin_ts: 0,
                    end_ts: 0,
                    tx_id: 0,
                    visibility: 1,
                    _padding: [0; 7],
                },
            };

            if node.flags & NODE_FLAG_TOMBSTONE != 0 {
                // Skip tombstoned nodes
                continue;
            }

            // Collect valid edges for this node
            let start = node.edge_off as usize;
            let end = start + node.edge_len as usize;
            let mut kept = Vec::new();
            for idx in start..end {
                let edge = self.read_edge_raw(idx as u32)?;
                if edge.flags & EDGE_FLAG_TOMBSTONE != 0 {
                    continue;
                }
                // NEW: Check if the destination node is a tombstone
                let dst_node = self.read_node_raw(edge.dst);
                if let Ok(dst_node) = dst_node {
                    if dst_node.flags & NODE_FLAG_TOMBSTONE != 0 {
                        continue;
                    }
                } else {
                    // If destination node doesn't exist, skip this edge
                    continue;
                }
                kept.push(edge);
            }

            // Update node to reflect new edge position
            node.edge_off = new_edges.len() as u32;
            node.edge_len = kept.len() as u32;
            new_edges.extend_from_slice(&kept);
            new_nodes.push(node);
        }

        let temp_nodes_path = self.base_path.join("nodes.dat.tmp");
        let temp_edges_path = self.base_path.join("edges.csr.tmp");

        // Write new compacted data to temp files
        write_segment_file_nodes(&temp_nodes_path, &new_nodes)?;
        write_segment_file_edges(&temp_edges_path, &new_edges)?;

        // Replace original files
        fs::rename(&temp_nodes_path, self.base_path.join("nodes.dat"))?;
        fs::rename(&temp_edges_path, self.base_path.join("edges.csr"))?;

        // Reload the files into memory
        let nodes_file = open_segment(
            &self.base_path.join("nodes.dat"),
            (new_nodes.len() * node_size) as u64,
            SegmentKind::Nodes,
        )?;
        let edges_file = open_segment(
            &self.base_path.join("edges.csr"),
            (new_edges.len() * edge_size) as u64,
            SegmentKind::Edges,
        )?;

        // Update the locks with new mapped files
        {
            let mut nodes_lock = self.nodes.lock();
            *nodes_lock = nodes_file;
        }
        {
            let mut edges_lock = self.edges.lock();
            *edges_lock = edges_file;
        }

        self.update_manifest_lengths()?;
        self.mark_dirty()?;
        Ok(())
    }

    /// Compile-time invariants for safe WAL mmap decoding
    ///
    /// # Safety
    ///
    /// Must be called **only during startup** before any concurrent access.
    /// This function acquires the WAL lock and then mutates storage/indexes.
    /// If called while other threads can acquire storage locks and then the WAL
    /// lock, deadlock is possible. The global lock order must be:
    ///   WAL → catalog/index → stores/graphs
    ///
    /// # Invariants
    ///
    /// - `WalEntry` must be `#[repr(C)]` for stable layout (verified at compile-time)
    /// - `SEGMENT_HEADER_LEN` must be multiple of `WalEntry` alignment (verified at compile-time)
    /// - Memory-mapped file is guaranteed page-aligned by OS
    pub fn replay_wal(&self) -> Result<()> {
        use anyhow::Context;
        use std::sync::atomic::Ordering;
        use std::time::{Duration, Instant};

        // ---- Header & file sanity checks -------------------------------------
        let wal_lock = self.wal.lock();
        let mmap_len = wal_lock.mmap.len();
        let header_size = std::mem::size_of::<WalHeader>();

        if mmap_len < header_size {
            drop(wal_lock);
            eprintln!("[WAL] WAL too small for header ({} bytes)", mmap_len);
            return Ok(()); // Empty WAL is valid
        }

        let wal_header: WalHeader = *from_bytes(&wal_lock.mmap[0..header_size]);
        let reported_usable_bytes = wal_header.logical_len as usize;

        // Validate usable_bytes doesn't exceed actual mmap bounds
        let max_usable_bytes = mmap_len.saturating_sub(SEGMENT_HEADER_LEN);
        let usable_bytes = if reported_usable_bytes > max_usable_bytes {
            eprintln!(
                "[WAL] WARNING: Header logical_len={} exceeds mmap bounds (max={}), clamping",
                reported_usable_bytes, max_usable_bytes
            );
            max_usable_bytes
        } else {
            reported_usable_bytes
        };

        drop(wal_lock);

        // ---- Re-entrancy guard ------------------------------------------------
        // Prevent recursive replay (e.g., if apply_* tries to touch WAL)
        if self.is_replaying.swap(true, Ordering::SeqCst) {
            bail!("replay_wal() called re-entrantly");
        }

        // RAII guard to reset flag on exit
        struct ResetFlag<'a> {
            flag: &'a std::sync::atomic::AtomicBool,
        }
        impl<'a> Drop for ResetFlag<'a> {
            fn drop(&mut self) {
                self.flag.store(false, Ordering::SeqCst);
            }
        }
        let _guard = ResetFlag {
            flag: &self.is_replaying,
        };

        // ---- Entry size validation --------------------------------------------
        let wal_entry_size = std::mem::size_of::<WalEntry>();
        if wal_entry_size == 0 {
            bail!("wal_entry_size evaluated to 0; aborting to avoid infinite loop");
        }

        // ---- Diagnostics ------------------------------------------------------
        eprintln!(
            "[WAL] Starting replay: usable_bytes={}, entry_size={}",
            usable_bytes, wal_entry_size
        );

        let mut current_wal_offset: usize = 0;
        let start_time = Instant::now();
        let mut iteration_count: u32 = 0;
        const TIMEOUT: Duration = Duration::from_secs(10);
        const MAX_ITER: u32 = 100_000;

        while current_wal_offset + wal_entry_size <= usable_bytes {
            // ---- Safety guards ------------------------------------------------
            if start_time.elapsed() > TIMEOUT {
                bail!(
                    "WAL replay timeout after {:?} at offset {}/{}",
                    TIMEOUT,
                    current_wal_offset,
                    usable_bytes
                );
            }

            iteration_count = iteration_count.saturating_add(1);
            if iteration_count > MAX_ITER {
                bail!(
                    "WAL replay exceeded {} iterations at offset {}/{}",
                    MAX_ITER,
                    current_wal_offset,
                    usable_bytes
                );
            }

            // ---- Read entry ---------------------------------------------------
            let start = SEGMENT_HEADER_LEN + current_wal_offset;
            let end = start + wal_entry_size;

            let wal_entry = {
                let wal_lock = self.wal.lock();

                // Extra bounds check per iteration
                if end > wal_lock.mmap.len() {
                    drop(wal_lock);
                    bail!(
                        "WAL entry overrun: [{}..{}) beyond mmap {} (offset={}, entry_size={})",
                        start,
                        end,
                        mmap_len,
                        current_wal_offset,
                        wal_entry_size
                    );
                }

                let wal_slice = &wal_lock.mmap[start..end];
                *bytemuck::from_bytes::<WalEntry>(wal_slice)
            };

            eprintln!(
                "[WAL] Iter {} | Offset {}/{} | entry_type={} node_id={} edge_dst={}",
                iteration_count,
                current_wal_offset,
                usable_bytes,
                wal_entry.entry_type,
                wal_entry.node_id,
                wal_entry.edge_dst
            );

            // ---- Apply entry --------------------------------------------------
            // Fixed: Single source of truth for offset advancement (no continue statements)
            match wal_entry.entry_type {
                WAL_ENTRY_NODE_CREATE => {
                    let node_rec = NodeRec {
                        id: wal_entry.node_id,
                        morton_code: 0,
                        x: wal_entry.x,
                        y: wal_entry.y,
                        z: wal_entry.z,
                        edge_off: 0,
                        edge_len: 0,
                        flags: 0,
                        begin_ts: 0,
                        end_ts: 0,
                        tx_id: 0,
                        visibility: 1,
                        _padding: [0; 7],
                    };

                    self.write_node_from_wal(&node_rec)
                        .with_context(|| format!("apply_node_create @{}", current_wal_offset))?;
                }
                WAL_ENTRY_EDGE_CREATE => {
                    // Decide once; no early continue, keep flow linear
                    let should_skip = match self.read_node_raw(wal_entry.edge_dst) {
                        Ok(dst_node) if (dst_node.flags & NODE_FLAG_TOMBSTONE) != 0 => {
                            eprintln!("[WAL] Skip edge → tombstoned dst {}", wal_entry.edge_dst);
                            true
                        }
                        Err(_) => {
                            eprintln!("[WAL] Skip edge → missing dst {}", wal_entry.edge_dst);
                            true
                        }
                        Ok(_) => false,
                    };

                    if !should_skip {
                        let edge_rec = EdgeRec {
                            dst: wal_entry.edge_dst,
                            w: wal_entry.edge_w,
                            flags: 0,
                            begin_ts: 0,
                            end_ts: 0,
                            tx_id: 0,
                            visibility: 1,
                            _padding: [0; 7],
                        };

                        let edge_index = self
                            .append_edge_record(&edge_rec)
                            .with_context(|| format!("append_edge @{}", current_wal_offset))?;
                        self.register_edge_for_node(wal_entry.node_id, edge_index)
                            .with_context(|| format!("register_edge @{}", current_wal_offset))?;
                    }
                }
                WAL_ENTRY_NODE_DELETE => {
                    self.tombstone_node(wal_entry.node_id)
                        .with_context(|| format!("tombstone_node @{}", current_wal_offset))?;
                }
                WAL_ENTRY_EDGE_DELETE => {
                    self.tombstone_edge(wal_entry.node_id, wal_entry.edge_dst)
                        .with_context(|| format!("tombstone_edge @{}", current_wal_offset))?;
                }
                WAL_ENTRY_BEGIN_TX | WAL_ENTRY_COMMIT_TX | WAL_ENTRY_ABORT_TX => {
                    // Transaction markers - skip during data replay
                    // These are handled by RecoveryAnalyzer, not StorageManager replay
                    eprintln!(
                        "[WAL] Skipping transaction marker type={} @{}",
                        wal_entry.entry_type, current_wal_offset
                    );
                }
                _ => {
                    eprintln!(
                        "[WAL] Unknown entry_type {} @{}",
                        wal_entry.entry_type, current_wal_offset
                    );
                    bail!(
                        "Unknown WAL entry_type {} at offset {}",
                        wal_entry.entry_type,
                        current_wal_offset
                    );
                }
            }

            // Single source of truth: advance exactly once per loop
            current_wal_offset += wal_entry_size;
        }

        eprintln!(
            "[WAL] Replay complete: {} entries in {:?}",
            iteration_count,
            start_time.elapsed()
        );

        self.update_manifest_lengths()?;
        Ok(())
    }

    fn write_node_from_wal(&self, record: &NodeRec) -> Result<()> {
        let mut manifest_lock = self.manifest.lock();
        if record.id >= manifest_lock.next_node_id {
            manifest_lock.next_node_id = record.id + 1;
        }
        drop(manifest_lock);

        self.write_node_at(record)
    }

    pub fn append_edge_record(&self, record: &EdgeRec) -> Result<u32> {
        let edge_size = std::mem::size_of::<EdgeRec>() as u64;

        // Bug #7 Fix: Inline capacity check instead of calling edges_data_capacity()
        // which would try to lock edges again (recursive lock deadlock)
        {
            let edges_lock = self.edges.lock();
            if edges_lock.mmap.len() > std::mem::size_of::<EdgesHeader>() {
                let header: EdgesHeader =
                    *from_bytes(&edges_lock.mmap[0..std::mem::size_of::<EdgesHeader>()]);
                // Inline capacity calculation to avoid recursive lock
                let edges_capacity =
                    edges_lock.mmap.len().saturating_sub(SEGMENT_HEADER_LEN) as u64;
                if header.logical_len + edge_size > edges_capacity {
                    return Err(anyhow!("Edge storage full"));
                }
            }
        }

        // Get edge index based on current logical length
        let edge_index: u32;
        {
            let mut edges_lock = self.edges.lock();
            if edges_lock.mmap.len() > std::mem::size_of::<EdgesHeader>() {
                let mut header: EdgesHeader =
                    *from_bytes(&edges_lock.mmap[0..std::mem::size_of::<EdgesHeader>()]);
                edge_index = (header.logical_len / edge_size) as u32;
                header.logical_len += edge_size;
                let header_bytes = bytes_of(&header);
                edges_lock.mmap[0..header_bytes.len()].copy_from_slice(header_bytes);
            } else {
                return Err(anyhow!("Edge header not found"));
            }
        }

        let offset = SEGMENT_HEADER_LEN as u64 + (edge_index as u64) * edge_size;
        {
            let mut edges_lock = self.edges.lock();
            let mmap_slice = &mut edges_lock.mmap[offset as usize..(offset + edge_size) as usize];
            mmap_slice.copy_from_slice(bytes_of(record));
        } // Drop edges_lock before calling functions that might lock edges

        self.write_edges_header();
        self.mark_dirty()?;
        Ok(edge_index)
    }

    pub fn checkpoint(&self) -> Result<()> {
        println!("Starting checkpoint...");

        // Count WAL entries before replaying
        let wal_entries = self.read_wal_entries()?;
        let new_entries_count = wal_entries.len() as u64;

        // Checkpoint LSN is cumulative across checkpoints
        let prev_checkpoint_lsn = self.get_checkpoint_lsn();
        let new_checkpoint_lsn = prev_checkpoint_lsn + new_entries_count;

        self.replay_wal()?;
        // Note: compact() removed - compaction is orthogonal to checkpointing
        // and can be done separately if needed

        // Record cumulative checkpoint LSN before clearing WAL
        self.set_checkpoint_lsn(new_checkpoint_lsn)?;

        self.clear_wal()?;
        self.sync_all()?;
        self.persist_manifest(true)?;
        println!("Checkpoint finished. checkpoint_lsn={}", new_checkpoint_lsn);
        Ok(())
    }

    /// Get the last checkpointed LSN from the manifest.
    /// Returns 0 if no checkpoint has been taken.
    pub fn get_checkpoint_lsn(&self) -> u64 {
        let manifest_lock = self.lock_manifest();
        manifest_lock.checkpoint_lsn
    }

    /// Set the checkpoint LSN in the manifest.
    /// This should be called after successfully replaying WAL entries during checkpoint.
    pub fn set_checkpoint_lsn(&self, lsn: u64) -> Result<()> {
        let mut manifest_lock = self.lock_manifest();
        manifest_lock.checkpoint_lsn = lsn;
        Ok(())
    }

    pub fn nodes_logical_len(&self) -> u64 {
        let nodes_lock = self.nodes.lock();
        if nodes_lock.mmap.len() > std::mem::size_of::<NodesHeader>() {
            let header: NodesHeader =
                *from_bytes(&nodes_lock.mmap[0..std::mem::size_of::<NodesHeader>()]);
            header.logical_len
        } else {
            0
        }
    }

    pub fn edges_logical_len(&self) -> u64 {
        let edges_lock = self.edges.lock();
        if edges_lock.mmap.len() > std::mem::size_of::<EdgesHeader>() {
            let header: EdgesHeader =
                *from_bytes(&edges_lock.mmap[0..std::mem::size_of::<EdgesHeader>()]);
            header.logical_len
        } else {
            0
        }
    }

    #[allow(dead_code)]
    pub fn wal_logical_len(&self) -> u64 {
        let wal_lock = self.wal.lock();
        if wal_lock.mmap.len() > std::mem::size_of::<WalHeader>() {
            let header: WalHeader =
                *from_bytes(&wal_lock.mmap[0..std::mem::size_of::<WalHeader>()]);
            header.logical_len
        } else {
            0
        }
    }

    /// Read all WAL entries for testing/verification purposes.
    ///
    /// Returns a vector of all WAL entries currently in the log.
    pub fn read_wal_entries(&self) -> Result<Vec<WalEntry>> {
        let wal_lock = self.wal.lock();
        let header_size = std::mem::size_of::<WalHeader>();

        if wal_lock.mmap.len() < header_size {
            return Ok(Vec::new());
        }

        let header: WalHeader = *from_bytes(&wal_lock.mmap[0..header_size]);
        let usable_bytes = header.logical_len as usize;
        let entry_size = std::mem::size_of::<WalEntry>();

        let mut entries = Vec::new();
        let mut offset = 0;

        while offset + entry_size <= usable_bytes {
            let start = SEGMENT_HEADER_LEN + offset;
            let end = start + entry_size;

            if end > wal_lock.mmap.len() {
                break;
            }

            let entry: WalEntry = *from_bytes(&wal_lock.mmap[start..end]);
            entries.push(entry);
            offset += entry_size;
        }

        Ok(entries)
    }

    /// Get the total number of nodes in storage (for GC scanning).
    pub fn node_count(&self) -> usize {
        self.nodes_logical_len() as usize
    }

    /// Get the total number of edges in storage (for GC scanning).
    pub fn edge_count(&self) -> usize {
        self.edges_logical_len() as usize
    }

    /// Get a node record by its index (for GC scanning).
    pub fn get_node_record_by_index(&self, index: u64) -> Result<NodeRec> {
        self.get_node_record(index)
    }

    /// Get an edge record by its index (for GC scanning).
    pub fn get_edge_record_by_index(&self, index: u64) -> Result<EdgeRec> {
        self.read_edge_raw(index as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use morton_encoding::morton_encode;
    use std::path::Path;
    use tempfile::tempdir;

    const INITIAL_FILE_SIZE: u64 = 4096;

    fn open_manager(base_path: &Path) -> StorageManager {
        StorageManager::open(
            base_path,
            INITIAL_FILE_SIZE,
            INITIAL_FILE_SIZE,
            INITIAL_FILE_SIZE,
            INITIAL_FILE_SIZE,
        )
        .expect("open storage manager")
    }

    fn sample_node(id: u64, x: f32, y: f32, z: f32) -> NodeRec {
        let morton = morton_encode([
            (x.round() as i64).clamp(0, u32::MAX as i64) as u32,
            (y.round() as i64).clamp(0, u32::MAX as i64) as u32,
            (z.round() as i64).clamp(0, u32::MAX as i64) as u32,
        ])
        .try_into()
        .expect("morton fits in u64");

        NodeRec {
            id,
            morton_code: morton,
            x,
            y,
            z,
            edge_off: 0,
            edge_len: 0,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        }
    }

    #[test]
    fn open_initializes_headers() {
        let temp = tempdir().expect("create tempdir");
        let base_path = temp.path().join("store");
        let manager = open_manager(&base_path);
        assert_eq!(manager.nodes_logical_len(), 0);
        assert_eq!(manager.edges_logical_len(), 0);
        assert_eq!(manager.wal_logical_len(), 0);
        assert!(base_path.join("manifest.meta").exists());
    }

    #[test]
    fn reserve_and_write_node_persists() {
        let temp = tempdir().expect("create tempdir");
        let base_path = temp.path().join("store");
        let manager = open_manager(&base_path);
        let node_id = manager.reserve_node_slot().expect("reserve slot");
        let node = sample_node(node_id, 1.0, 2.0, 3.0);
        manager.write_node_at(&node).expect("persist node");
        manager.sync_all().expect("sync");
        drop(manager);

        let reopened = open_manager(&base_path);
        let stored = reopened.get_node_record(node_id).expect("read node");
        assert!((stored.x - 1.0).abs() < f32::EPSILON);
        assert_eq!(stored.morton_code, node.morton_code);
    }

    #[test]
    fn append_edge_updates_metadata() {
        let temp = tempdir().expect("create tempdir");
        let base_path = temp.path().join("store");
        let manager = open_manager(&base_path);

        let node_id = manager.reserve_node_slot().expect("reserve slot");
        let node = sample_node(node_id, 0.0, 0.0, 0.0);
        manager.write_node_at(&node).expect("write node");

        let edge = EdgeRec {
            dst: 42,
            w: 1.5,
            flags: 0,
            begin_ts: 0,
            end_ts: 0,
            tx_id: 0,
            visibility: 1,
            _padding: [0; 7],
        };

        let index = manager
            .append_edge_record(&edge)
            .expect("append edge record");
        manager
            .register_edge_for_node(node_id, index)
            .expect("register edge");

        let reloaded = manager.get_node_record(node_id).expect("read node");
        assert_eq!(reloaded.edge_off, index);
        assert_eq!(reloaded.edge_len, 1);
        assert_eq!(
            manager.edges_logical_len(),
            std::mem::size_of::<EdgeRec>() as u64
        );
    }

    #[test]
    fn wal_replay_restores_nodes_and_edges() {
        let temp = tempdir().expect("create tempdir");
        let base_path = temp.path().join("store");
        let manager = open_manager(&base_path);

        // Create first node (will get ID based on next_node_id)
        let node_create_0 = WalEntry {
            timestamp: 1,
            node_id: 0,
            edge_dst: 0,
            x: 3.0,
            y: 4.0,
            z: 5.0,
            edge_w: 0.0,
            entry_type: WAL_ENTRY_NODE_CREATE,
            _padding: [0; 7],
            tx_id: 0,
            lsn: 0,
        };
        manager
            .append_wal_entry(&node_create_0)
            .expect("append node 0 wal");

        // Create second node for edge destination
        let node_create_1 = WalEntry {
            timestamp: 2,
            node_id: 1,
            edge_dst: 0,
            x: 4.0,
            y: 5.0,
            z: 6.0,
            edge_w: 0.0,
            entry_type: WAL_ENTRY_NODE_CREATE,
            _padding: [0; 7],
            tx_id: 0,
            lsn: 0,
        };
        manager
            .append_wal_entry(&node_create_1)
            .expect("append node 1 wal");

        // Create edge from node 0 to node 1
        let edge_create = WalEntry {
            timestamp: 3,
            node_id: 0,
            edge_dst: 1,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            edge_w: 2.5,
            entry_type: WAL_ENTRY_EDGE_CREATE,
            _padding: [0; 7],
            tx_id: 0,
            lsn: 0,
        };
        manager
            .append_wal_entry(&edge_create)
            .expect("append edge wal");

        // Simulate crash by removing data files so replay is required
        drop(manager);
        std::fs::remove_file(base_path.join("nodes.dat")).expect("remove nodes");
        std::fs::remove_file(base_path.join("edges.csr")).expect("remove edges");

        let reopened = open_manager(&base_path);
        // WAL replay is triggered during open when manifest is dirty
        let node = reopened.get_node_record(0).expect("node after replay");
        assert!((node.x - 3.0).abs() < f32::EPSILON);

        let edge = reopened.read_edge_raw(0).expect("edge after replay");
        assert_eq!(edge.dst, 1);
    }
}
