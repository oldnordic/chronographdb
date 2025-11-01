use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use anyhow::{Result, anyhow};
use memmap2::MmapMut;

pub struct StorageManager {
    base_path: PathBuf,
    pub nodes_mmap: MmapMut,
    pub edges_mmap: MmapMut,
    pub octree_mmap: MmapMut,
    pub wal_mmap: MmapMut,
}

impl StorageManager {
    pub fn new(base_path: impl AsRef<Path>) -> Self {
        StorageManager {
            base_path: base_path.as_ref().to_path_buf(),
            // These will be initialized in the open method
            nodes_mmap: MmapMut::map_anon(0).unwrap(), // Placeholder
            edges_mmap: MmapMut::map_anon(0).unwrap(), // Placeholder
            octree_mmap: MmapMut::map_anon(0).unwrap(), // Placeholder
            wal_mmap: MmapMut::map_anon(0).unwrap(),   // Placeholder
        }
    }

    fn open_file(path: &Path, initial_size: u64) -> Result<MmapMut> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .open(path)?;

        // Set initial size if file is new or smaller than initial_size
        if file.metadata()?.len() < initial_size {
            file.set_len(initial_size)?; // Ensure file is at least initial_size
        }

        unsafe { MmapMut::map_mut(&file).map_err(|e| anyhow!("Failed to mmap file {}: {}", path.display(), e)) }
    }

    pub fn open(base_path: impl AsRef<Path>, initial_node_size: u64, initial_edge_size: u64, initial_octree_size: u64, initial_wal_size: u64) -> Result<Self> {
        let base_path_buf = base_path.as_ref().to_path_buf();
        std::fs::create_dir_all(&base_path_buf)?; // Ensure base directory exists

        let nodes_path = base_path_buf.join("nodes.dat");
        let edges_path = base_path_buf.join("edges.csr");
        let octree_path = base_path_buf.join("octree.idx");
        let wal_path = base_path_buf.join("store.wal");

        let nodes_mmap = Self::open_file(&nodes_path, initial_node_size)?; // Use Self::open_file
        let edges_mmap = Self::open_file(&edges_path, initial_edge_size)?; // Use Self::open_file
        let octree_mmap = Self::open_file(&octree_path, initial_octree_size)?; // Use Self::open_file
        let wal_mmap = Self::open_file(&wal_path, initial_wal_size)?;     // Use Self::open_file

        Ok(StorageManager {
            base_path: base_path_buf,
            nodes_mmap,
            edges_mmap,
            octree_mmap,
            wal_mmap,
        })
    }

    pub fn sync_all(&self) -> Result<()> {
        self.nodes_mmap.flush()?;
        self.edges_mmap.flush()?;
        self.octree_mmap.flush()?;
        self.wal_mmap.flush()?;
        Ok(())
    }

    // Helper to resize a single memory-mapped file
    fn resize_mmap(mmap: &mut MmapMut, path: &Path, new_size: u64) -> Result<()> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)?;

        file.set_len(new_size)?;

        // Remap the file
        *mmap = unsafe { MmapMut::map_mut(&file).map_err(|e| anyhow!("Failed to remap file {}: {}", path.display(), e))? };
        Ok(())
    }

    pub fn resize_nodes(&mut self, new_size: u64) -> Result<()> {
        let nodes_path = self.base_path.join("nodes.dat");
        Self::resize_mmap(&mut self.nodes_mmap, &nodes_path, new_size)
    }

    pub fn resize_edges(&mut self, new_size: u64) -> Result<()> {
        let edges_path = self.base_path.join("edges.csr");
        Self::resize_mmap(&mut self.edges_mmap, &edges_path, new_size)
    }

    pub fn resize_octree(&mut self, new_size: u64) -> Result<()> {
        let octree_path = self.base_path.join("octree.idx");
        Self::resize_mmap(&mut self.octree_mmap, &octree_path, new_size)
    }

    pub fn resize_wal(&mut self, new_size: u64) -> Result<()> {
        let wal_path = self.base_path.join("store.wal");
        Self::resize_mmap(&mut self.wal_mmap, &wal_path, new_size)
    }

    pub fn compact(&mut self) -> Result<()> {
        println!("Starting basic compaction...");

        // For prototype: just clear the WAL for now.
        // In a real implementation, this would involve reading WAL, applying changes,
        // rewriting nodes.dat/edges.csr, and then clearing WAL.
        self.resize_wal(0)?; // Clear WAL by resizing to 0

        println!("Basic compaction finished: WAL cleared.");
        Ok(())
    }
}