//! Cold-start and hot-path benchmark for PersistentVoxelStore.
//!
//! Tests the VoxelStore path ONLY — no GeoGraph::open() overhead.
//! This is the path that achieves the 100µs cold start via manifest lazy loading.
//!
//! Run with: cargo test cold_start -- --nocapture --test-threads=1

use geometridb_swarm_infrastructure::voxel_block::{PersistentVoxelStore, VoxelNode};
use geometridb_swarm_infrastructure::voxel_block::persistent_store::ChunkManifest;
use geographdb_prototype::storage::data_structures::NodeRec;
use memoria_spatial_core::chunk::ChunkId;
use std::path::PathBuf;
use std::time::Instant;

// ── helpers ───────────────────────────────────────────────────────────────────

fn tmp_path(name: &str) -> PathBuf {
    let p = PathBuf::from(format!("data/bench_{}", name));
    if p.exists() { std::fs::remove_dir_all(&p).unwrap(); }
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn make_node(id: u64, x: f32, y: f32, z: f32) -> NodeRec {
    NodeRec {
        id,
        morton_code: 0,
        x, y, z,
        flags: 1,
        begin_ts: 1,
        end_ts: 0,
        tx_id: 0,
        visibility: 1,
        edge_off: 0,
        edge_len: 0,
        _padding: [0; 7],
    }
}

/// Seed a fresh store with `n` nodes spread across a 3D grid.
/// Populates the chunk index, the block store (fast path), and shuts down.
fn seed_store(path: &PathBuf, n: usize) -> anyhow::Result<()> {
    use geometridb_swarm_infrastructure::voxel_block::{VoxelBlock, VoxelNode};
    use std::collections::HashMap;

    let store = PersistentVoxelStore::new(path.to_str().unwrap())?;
    let side = (n as f32).cbrt().ceil() as usize;
    // step > 1000 ensures nodes spread across multiple distinct voxel chunks (chunk_size = 1000)
    let step = 1500.0 / side.max(1) as f32;
    let mut id = 0u64;

    // Group nodes by chunk so we can build VoxelBlocks
    let mut chunks: HashMap<ChunkId, VoxelBlock> = HashMap::new();

    'outer: for ix in 0..side {
        for iy in 0..side {
            for iz in 0..side {
                if id >= n as u64 { break 'outer; }
                let x = ix as f32 * step;
                let y = iy as f32 * step;
                let z = iz as f32 * step;

                // Write to raw storage
                let node = make_node(id, x, y, z);
                store.storage_manager.write_node_at(&node)?;
                store.register_node(id, x, y, z);

                // Also group into VoxelBlock for the block store
                let cid = memoria_spatial_core::chunk::chunk_for_point(x, y, z, 1000.0);
                chunks.entry(cid).or_insert_with(|| VoxelBlock::new(cid))
                    .add_node(VoxelNode { id, x, y, z, community_id: 0, properties: HashMap::new() });

                id += 1;
            }
        }
    }

    // Stage all blocks so shutdown() writes them to the block store file
    for (_, block) in chunks {
        store.insert_block(block);
    }

    store.shutdown()?;
    Ok(())
}

fn percentile(sorted: &[u128], p: f64) -> u128 {
    if sorted.is_empty() { return 0; }
    let idx = ((sorted.len() as f64 - 1.0) * p / 100.0).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

// ── tests ─────────────────────────────────────────────────────────────────────

/// COLD START: measure how long PersistentVoxelStore::new() takes
/// when the manifest exists (fast path) vs when it must be built (slow path).
#[test]
fn test_cold_start_with_and_without_manifest() -> anyhow::Result<()> {
    println!("\n{}", "=".repeat(70));
    println!("COLD START: manifest path vs rebuild path");
    println!("{}", "=".repeat(70));

    let sizes = [1_000usize, 10_000, 100_000];

    for &n in &sizes {
        let path = tmp_path(&format!("cold_{}", n));
        seed_store(&path, n)?;

        let manifest_path = path.join(ChunkManifest::FILENAME);
        assert!(manifest_path.exists(), "manifest must exist after seed");

        // --- FAST PATH (manifest exists) ---
        let start = Instant::now();
        let _store = PersistentVoxelStore::new(path.to_str().unwrap())?;
        let fast_us = start.elapsed().as_micros();

        // --- SLOW PATH (delete manifest, force rebuild) ---
        std::fs::remove_file(&manifest_path)?;
        let start = Instant::now();
        let _store2 = PersistentVoxelStore::new(path.to_str().unwrap())?;
        let slow_ms = start.elapsed().as_millis();

        println!(
            "  {:>7} nodes │ fast (manifest): {:>6} µs │ slow (rebuild): {:>4} ms │ speedup: {:.0}x",
            n,
            fast_us,
            slow_ms,
            slow_ms as f64 * 1000.0 / fast_us.max(1) as f64
        );

        std::fs::remove_dir_all(&path)?;
    }

    println!();
    Ok(())
}

/// HOT PATH: once open, how fast is a single chunk lookup?
/// Measures P50/P95/P99 over 10,000 iterations.
#[test]
fn test_hot_path_chunk_lookup_percentiles() -> anyhow::Result<()> {
    println!("\n{}", "=".repeat(70));
    println!("HOT PATH: chunk lookup latency percentiles");
    println!("{}", "=".repeat(70));

    let n = 100_000usize;
    let path = tmp_path("hot_lookup");
    seed_store(&path, n)?;

    let store = PersistentVoxelStore::new(path.to_str().unwrap())?;
    let iterations = 10_000;

    // Warm up
    for _ in 0..100 {
        let _ = store.load_voxel_block(ChunkId::new(0, 0, 0));
    }

    // Measure occupied chunk — via get_packed (zero-alloc, returns &[PackedNode] copy)
    let mut times_ns: Vec<u128> = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let start = Instant::now();
        let _ = store.get_packed(ChunkId::new(0, 0, 0));
        times_ns.push(start.elapsed().as_nanos());
    }
    times_ns.sort_unstable();

    println!("\n  Occupied chunk lookup — get_packed() ({} iterations, {} nodes total):", iterations, n);
    println!(
        "    P50: {:>6} ns │ P90: {:>6} ns │ P95: {:>6} ns │ P99: {:>6} ns",
        percentile(&times_ns, 50.0),
        percentile(&times_ns, 90.0),
        percentile(&times_ns, 95.0),
        percentile(&times_ns, 99.0),
    );

    // Also measure full load_voxel_block (includes VoxelNode allocation) for comparison
    let mut times_full: Vec<u128> = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let start = Instant::now();
        let _ = store.load_voxel_block(ChunkId::new(0, 0, 0));
        times_full.push(start.elapsed().as_nanos());
    }
    times_full.sort_unstable();

    println!("\n  Occupied chunk lookup — load_voxel_block() [includes VoxelNode alloc]:");
    println!(
        "    P50: {:>6} ns │ P90: {:>6} ns │ P95: {:>6} ns │ P99: {:>6} ns",
        percentile(&times_full, 50.0),
        percentile(&times_full, 90.0),
        percentile(&times_full, 95.0),
        percentile(&times_full, 99.0),
    );

    // Measure empty chunk (not in index — O(1) miss path)
    let mut miss_times: Vec<u128> = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let start = Instant::now();
        let _ = store.load_voxel_block(ChunkId::new(9999, 9999, 9999));
        miss_times.push(start.elapsed().as_nanos());
    }
    miss_times.sort_unstable();

    println!("\n  Empty chunk (miss) lookup ({} iterations):", iterations);
    println!(
        "    P50: {:>6} ns │ P90: {:>6} ns │ P95: {:>6} ns │ P99: {:>6} ns",
        percentile(&miss_times, 50.0),
        percentile(&miss_times, 90.0),
        percentile(&miss_times, 95.0),
        percentile(&miss_times, 99.0),
    );

    std::fs::remove_dir_all(&path)?;
    println!();
    Ok(())
}

/// NEIGHBORHOOD: 27-chunk (3×3×3) demand-load pattern — the G3-A* hot loop.
/// Measures P50/P95/P99 simulating a drone at a fixed position querying neighbors.
#[test]
fn test_neighborhood_27chunk_latency() -> anyhow::Result<()> {
    println!("\n{}", "=".repeat(70));
    println!("NEIGHBORHOOD: 27-chunk (3×3×3) demand-load latency");
    println!("{}", "=".repeat(70));

    let n = 100_000usize;
    let path = tmp_path("neighborhood");
    seed_store(&path, n)?;

    let store = PersistentVoxelStore::new(path.to_str().unwrap())?;
    let iterations = 1_000;

    // Warm up
    for _ in 0..50 {
        for dx in -1i32..=1 { for dy in -1..=1 { for dz in -1..=1 {
            let _ = store.load_voxel_block(ChunkId::new(dx, dy, dz));
        }}}
    }

    let mut times_us: Vec<u128> = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let start = Instant::now();
        let mut count = 0usize;
        for dx in -1i32..=1 { for dy in -1..=1 { for dz in -1..=1 {
            if let Ok(b) = store.load_voxel_block(ChunkId::new(dx, dy, dz)) {
                count += b.nodes.len();
            }
        }}}
        times_us.push(start.elapsed().as_micros());
        let _ = count; // prevent optimizer from dropping
    }
    times_us.sort_unstable();

    println!("\n  27-chunk neighborhood query ({} iterations, {} nodes total):", iterations, n);
    println!(
        "    P50: {:>5} µs │ P90: {:>5} µs │ P95: {:>5} µs │ P99: {:>5} µs",
        percentile(&times_us, 50.0),
        percentile(&times_us, 90.0),
        percentile(&times_us, 95.0),
        percentile(&times_us, 99.0),
    );

    std::fs::remove_dir_all(&path)?;
    println!();
    Ok(())
}

/// TRUE ZERO-COPY: get_packed_borrowed() — no Vec, no allocation, lifetime tied to mmap.
/// Measures raw pointer-math cost: HashMap index lookup + slice bounds check.
#[test]
fn test_get_packed_borrowed_latency() -> anyhow::Result<()> {
    println!("\n{}", "=".repeat(70));
    println!("TRUE ZERO-COPY: get_packed_borrowed() — no allocation, lifetime = &self");
    println!("{}", "=".repeat(70));

    let n = 100_000usize;
    let path = tmp_path("borrowed");
    seed_store(&path, n)?;

    let store = PersistentVoxelStore::new(path.to_str().unwrap())?;
    let iterations = 100_000usize;

    // Warm up
    for _ in 0..1_000 {
        let _ = store.get_packed_borrowed(ChunkId::new(0, 0, 0));
    }

    // --- get_packed_borrowed: true zero-copy ---
    let mut borrowed_ns: Vec<u128> = Vec::with_capacity(iterations);
    let mut total_nodes_seen = 0usize;
    for _ in 0..iterations {
        let start = Instant::now();
        if let Some(nodes) = store.get_packed_borrowed(ChunkId::new(0, 0, 0)) {
            total_nodes_seen += nodes.len(); // force use, prevent optimizer drop
        }
        borrowed_ns.push(start.elapsed().as_nanos());
    }
    borrowed_ns.sort_unstable();
    let bytes_per_node = std::mem::size_of::<geometridb_swarm_infrastructure::voxel_block::PackedNode>();

    println!("\n  get_packed_borrowed() — HashMap + slice, zero copy:");
    println!(
        "    P50: {:>5} ns │ P90: {:>5} ns │ P95: {:>5} ns │ P99: {:>5} ns",
        percentile(&borrowed_ns, 50.0),
        percentile(&borrowed_ns, 90.0),
        percentile(&borrowed_ns, 95.0),
        percentile(&borrowed_ns, 99.0),
    );
    let nodes_per_chunk = total_nodes_seen / iterations;
    println!(
        "    Nodes/chunk: {}  │  Bytes that would copy if Vec: {} B  │  Actual copies: 0",
        nodes_per_chunk,
        nodes_per_chunk * bytes_per_node,
    );

    // --- get_packed (Vec copy) for comparison ---
    let mut copy_ns: Vec<u128> = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let start = Instant::now();
        let _ = store.get_packed(ChunkId::new(0, 0, 0));
        copy_ns.push(start.elapsed().as_nanos());
    }
    copy_ns.sort_unstable();

    println!("\n  get_packed() — same + Vec<PackedNode> allocation (for comparison):");
    println!(
        "    P50: {:>5} ns │ P90: {:>5} ns │ P95: {:>5} ns │ P99: {:>5} ns",
        percentile(&copy_ns, 50.0),
        percentile(&copy_ns, 90.0),
        percentile(&copy_ns, 95.0),
        percentile(&copy_ns, 99.0),
    );
    println!(
        "    Bytes copied per call: {}  │  Over {} iterations: {} MB",
        nodes_per_chunk * bytes_per_node,
        iterations,
        nodes_per_chunk * bytes_per_node * iterations / 1_048_576,
    );

    println!("\n  Speedup (borrowed vs copy): {:.1}x",
        percentile(&copy_ns, 50.0) as f64 / percentile(&borrowed_ns, 50.0).max(1) as f64);

    std::fs::remove_dir_all(&path)?;
    println!();
    Ok(())
}

/// 27-CHUNK NEIGHBORHOOD using get_packed_borrowed: true zero-copy pass.
/// Reports P50/P90/P95/P99 and total bytes that would have been copied with Vec.
#[test]
fn test_neighborhood_27chunk_borrowed() -> anyhow::Result<()> {
    println!("\n{}", "=".repeat(70));
    println!("27-CHUNK NEIGHBORHOOD — borrowed slices, zero allocation");
    println!("{}", "=".repeat(70));

    let n = 100_000usize;
    let path = tmp_path("neighborhood_borrowed");
    seed_store(&path, n)?;

    let store = PersistentVoxelStore::new(path.to_str().unwrap())?;
    let iterations = 10_000;
    let bytes_per_node = std::mem::size_of::<geometridb_swarm_infrastructure::voxel_block::PackedNode>();

    // Warm up
    for _ in 0..100 {
        for dx in -1i32..=1 { for dy in -1..=1 { for dz in -1..=1 {
            let _ = store.get_packed_borrowed(ChunkId::new(dx, dy, dz));
        }}}
    }

    // --- Borrowed path: 27 × get_packed_borrowed ---
    let mut borrowed_us: Vec<u128> = Vec::with_capacity(iterations);
    let mut total_nodes = 0usize;
    for _ in 0..iterations {
        let start = Instant::now();
        let mut count = 0usize;
        for dx in -1i32..=1 { for dy in -1..=1 { for dz in -1..=1 {
            if let Some(nodes) = store.get_packed_borrowed(ChunkId::new(dx, dy, dz)) {
                // Simulate minimal in-place processing (prevent optimizer drop)
                count += nodes.len();
            }
        }}}
        borrowed_us.push(start.elapsed().as_micros());
        total_nodes += count;
    }
    borrowed_us.sort_unstable();
    let avg_nodes_per_query = total_nodes / iterations;
    let bytes_would_copy = avg_nodes_per_query * bytes_per_node;

    println!("\n  27-chunk neighborhood with get_packed_borrowed() ({} iterations, {} nodes):",
        iterations, n);
    println!(
        "    P50: {:>5} µs │ P90: {:>5} µs │ P95: {:>5} µs │ P99: {:>5} µs",
        percentile(&borrowed_us, 50.0),
        percentile(&borrowed_us, 90.0),
        percentile(&borrowed_us, 95.0),
        percentile(&borrowed_us, 99.0),
    );
    println!("    Nodes per 27-chunk query: {}  │  Bytes avoided per query: {} B  │  Copies: 0",
        avg_nodes_per_query, bytes_would_copy);

    // --- Vec path for comparison ---
    let mut vec_us: Vec<u128> = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let start = Instant::now();
        let mut count = 0usize;
        for dx in -1i32..=1 { for dy in -1..=1 { for dz in -1..=1 {
            if let Some(nodes) = store.get_packed(ChunkId::new(dx, dy, dz)) {
                count += nodes.len();
            }
        }}}
        vec_us.push(start.elapsed().as_micros());
        let _ = count;
    }
    vec_us.sort_unstable();

    println!("\n  27-chunk neighborhood with get_packed() — Vec copy (comparison):");
    println!(
        "    P50: {:>5} µs │ P90: {:>5} µs │ P95: {:>5} µs │ P99: {:>5} µs",
        percentile(&vec_us, 50.0),
        percentile(&vec_us, 90.0),
        percentile(&vec_us, 95.0),
        percentile(&vec_us, 99.0),
    );
    println!("    Bytes copied per query: {} B  │  Over {} iterations: {} MB total",
        bytes_would_copy, iterations, bytes_would_copy * iterations / 1_048_576);

    println!("\n  Speedup (borrowed vs copy): {:.1}x",
        percentile(&vec_us, 50.0) as f64 / percentile(&borrowed_us, 50.0).max(1) as f64);

    let throughput_per_sec = 1_000_000 / percentile(&borrowed_us, 50.0).max(1);
    println!("  Throughput: {} neighborhood queries/sec P50", throughput_per_sec);
    println!("  For 20 tok/s LLM with 27-chunk lookup per token: {:.0}x headroom",
        throughput_per_sec as f64 / 20.0);

    std::fs::remove_dir_all(&path)?;
    println!();
    Ok(())
}

/// MANIFEST SIZE: verify manifest is compact at different scales.
#[test]
fn test_manifest_size_at_scale() -> anyhow::Result<()> {
    println!("\n{}", "=".repeat(70));
    println!("MANIFEST SIZE at scale");
    println!("{}", "=".repeat(70));
    println!("\n  {:>8}  {:>12}  {:>14}  {:>12}", "Nodes", "Manifest", "Bytes/node", "Load time");
    println!("  {}", "-".repeat(52));

    for &n in &[1_000usize, 10_000, 100_000] {
        let path = tmp_path(&format!("manifest_size_{}", n));
        seed_store(&path, n)?;

        let manifest_path = path.join(ChunkManifest::FILENAME);
        let size_bytes = std::fs::metadata(&manifest_path)?.len();

        let start = Instant::now();
        let _manifest = ChunkManifest::load_from(&manifest_path)?;
        let load_us = start.elapsed().as_micros();

        println!(
            "  {:>8}  {:>9} KB  {:>11.1} B  {:>9} µs",
            n,
            size_bytes / 1024,
            size_bytes as f64 / n as f64,
            load_us,
        );

        std::fs::remove_dir_all(&path)?;
    }

    println!();
    Ok(())
}
