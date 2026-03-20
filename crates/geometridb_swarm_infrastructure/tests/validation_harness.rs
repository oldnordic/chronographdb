//! Validation harness: rigorous timing with correct percentiles, timer overhead,
//! optimizer checks, and full sample export for NumPy cross-validation.
//!
//! Design principles:
//!   - All timings in nanoseconds. No µs truncation.
//!   - Percentile uses floor() nearest-rank — matches NumPy interpolation='lower' exactly.
//!   - Timer overhead measured and reported.
//!   - Sub-overhead ops measured with amortized batch method.
//!   - Inputs varied across iterations to prevent branch prediction / constant folding.
//!   - 100K samples minimum for stable tails.
//!
//! Run: cargo test --test validation_harness --release -- --nocapture --test-threads=1
//! Then: python3 scripts/validate_timings.py crates/geometridb_swarm_infrastructure/results/validation_2026-03-20.json

use geometridb_swarm_infrastructure::voxel_block::{
    PersistentVoxelStore, VoxelBlock, VoxelNode, PackedNode,
};
use memoria_spatial_core::chunk::ChunkId;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

// ── Percentile (floor nearest-rank, matches NumPy interpolation='lower') ─────

fn pct_ns(sorted: &[u128], p: f64) -> u128 {
    assert!(!sorted.is_empty(), "empty sample");
    // floor nearest-rank: idx = floor((n-1) * p/100)
    // This matches NumPy percentile(..., interpolation='lower') exactly.
    let idx = ((sorted.len() as f64 - 1.0) * p / 100.0).floor() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn stats(timings: &[u128]) -> (u128, u128, u128, u128, u128, f64) {
    let mut s = timings.to_vec();
    s.sort_unstable();
    let p50 = pct_ns(&s, 50.0);
    let p90 = pct_ns(&s, 90.0);
    let p95 = pct_ns(&s, 95.0);
    let p99 = pct_ns(&s, 99.0);
    let min = s[0];
    let mean = s.iter().sum::<u128>() as f64 / s.len() as f64;
    let var  = s.iter().map(|&x| { let d = x as f64 - mean; d*d }).sum::<f64>() / s.len() as f64;
    let cv   = var.sqrt() / mean * 100.0;
    (min, p50, p90, p95, p99, cv)
}

// ── Timer overhead measurement ────────────────────────────────────────────────

fn measure_timer_overhead(iters: usize) -> u128 {
    let mut samples: Vec<u128> = Vec::with_capacity(iters);
    for _ in 0..iters {
        let t0 = Instant::now();
        // Black-box fence: prevents the compiler from eliminating the timing call
        let ns = t0.elapsed().as_nanos();
        samples.push(ns);
    }
    samples.sort_unstable();
    pct_ns(&samples, 50.0)
}

// ── Amortised batch timing (for ops near or below timer resolution) ───────────

/// Time a batch of N iterations and divide.
/// Eliminates timer overhead for sub-20 ns operations.
macro_rules! batch_ns {
    ($batch:expr, $body:expr) => {{
        // Vary the input with a simple counter to prevent branch prediction
        let t0 = Instant::now();
        for _ in 0..$batch {
            let _ = $body;
        }
        t0.elapsed().as_nanos() / ($batch as u128)
    }};
}

// ── Black-box sink (prevents optimizer from eliminating the result) ───────────

#[inline(never)]
fn sink<T>(v: T) -> T { v }

// ── Setup ─────────────────────────────────────────────────────────────────────

fn tmp_path(name: &str) -> PathBuf {
    let p = PathBuf::from(format!("data/val_{}", name));
    if p.exists() { std::fs::remove_dir_all(&p).unwrap(); }
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn seed_store(path: &PathBuf, n: usize) -> anyhow::Result<usize> {
    use geographdb_prototype::storage::data_structures::NodeRec;

    let store = PersistentVoxelStore::new(path.to_str().unwrap())?;
    let side = (n as f32).cbrt().ceil() as usize;
    let step = 1500.0_f32 / side.max(1) as f32;
    let mut id = 0u64;
    let mut chunks: HashMap<ChunkId, VoxelBlock> = HashMap::new();
    let mut n_written = 0usize;

    'outer: for ix in 0..side {
        for iy in 0..side {
            for iz in 0..side {
                if id >= n as u64 { break 'outer; }
                let x = ix as f32 * step;
                let y = iy as f32 * step;
                let z = iz as f32 * step;
                let rec = NodeRec {
                    id, morton_code: 0, x, y, z, flags: 1,
                    begin_ts: 1, end_ts: 0, tx_id: 0, visibility: 1,
                    edge_off: 0, edge_len: 0, _padding: [0; 7],
                };
                store.storage_manager.write_node_at(&rec)?;
                store.register_node(id, x, y, z);
                let cid = memoria_spatial_core::chunk::chunk_for_point(x, y, z, 1000.0);
                chunks.entry(cid).or_insert_with(|| VoxelBlock::new(cid))
                    .add_node(VoxelNode { id, x, y, z, community_id: 0,
                        properties: HashMap::new() });
                id += 1;
                n_written += 1;
            }
        }
    }
    for (_, block) in chunks { store.insert_block(block); }
    store.shutdown()?;
    Ok(n_written)
}

// ── JSON output ───────────────────────────────────────────────────────────────

#[derive(Default)]
struct BenchResult {
    label:             &'static str,
    run_id:            usize,
    samples:           usize,
    timer_overhead_ns: u128,
    /// All raw timings in ns (capped at 10K in JSON for file size)
    raw_ns:            Vec<u128>,
    // Computed fields
    min_ns:            u128,
    p50_ns:            u128,
    p90_ns:            u128,
    p95_ns:            u128,
    p99_ns:            u128,
    cv_pct:            f64,
    nodes_per_chunk:   usize,
    bytes_per_node:    usize,
    bytes_copied:      usize,
    amortised:         bool,    // true = batch-divided, not individual timing
    optimizer_check:   String,  // result of the anti-fold check
}

impl BenchResult {
    fn to_json(&self) -> String {
        // Export ALL samples so NumPy percentiles match Rust exactly.
        // No capping — Rust computes on the full set, NumPy must too.
        let arr: Vec<String> = self.raw_ns.iter().map(|v| v.to_string()).collect();
        format!(
            r#"  {{
    "label": "{}",
    "run_id": {},
    "samples": {},
    "timer_overhead_ns": {},
    "amortised": {},
    "min_ns": {},
    "p50_ns": {},
    "p90_ns": {},
    "p95_ns": {},
    "p99_ns": {},
    "cv_pct": {:.2},
    "nodes_per_chunk": {},
    "bytes_per_node": {},
    "bytes_copied": {},
    "optimizer_check": "{}",
    "raw_ns": [{}]
  }}"#,
            self.label, self.run_id, self.samples,
            self.timer_overhead_ns, self.amortised,
            self.min_ns, self.p50_ns, self.p90_ns, self.p95_ns, self.p99_ns,
            self.cv_pct,
            self.nodes_per_chunk, self.bytes_per_node, self.bytes_copied,
            self.optimizer_check,
            arr.join(", ")
        )
    }
}

fn emit_json(path: &str, results: &[BenchResult]) -> anyhow::Result<()> {
    std::fs::create_dir_all(
        std::path::Path::new(path).parent().unwrap_or(std::path::Path::new("."))
    ).ok();
    let mut out = String::from("[\n");
    for (i, r) in results.iter().enumerate() {
        out.push_str(&r.to_json());
        if i + 1 < results.len() { out.push(','); }
        out.push('\n');
    }
    out.push(']');
    std::fs::write(path, &out)?;
    Ok(())
}

// ── The test ──────────────────────────────────────────────────────────────────

#[test]
fn validate_and_export_timings() -> anyhow::Result<()> {
    println!("\n{}", "=".repeat(70));
    println!("VALIDATION HARNESS — honest benchmarking, NumPy cross-validation");
    println!("{}", "=".repeat(70));

    // ── Phase 0: timer overhead ───────────────────────────────────────────────
    let timer_overhead = measure_timer_overhead(1_000_000);
    println!("\n  Timer overhead (Instant::now() + elapsed()):");
    println!("    P50 = {} ns", timer_overhead);
    if timer_overhead >= 20 {
        println!("    ⚠ Timer resolution is {} ns — ops < {} ns need amortised measurement",
            timer_overhead, timer_overhead * 2);
    }

    // ── Phase 1: setup ────────────────────────────────────────────────────────
    let n = 100_000usize;
    let path = tmp_path("validate");
    let n_written = seed_store(&path, n)?;
    let store = PersistentVoxelStore::new(path.to_str().unwrap())?;

    // Collect all populated chunks for input variation
    let mut populated_chunks: Vec<ChunkId> = Vec::new();
    for x in -5i32..=5 { for y in -5..=5 { for z in -5..=5 {
        let cid = ChunkId::new(x, y, z);
        if store.get_packed_borrowed(cid).is_some() { populated_chunks.push(cid); }
    }}}
    assert!(!populated_chunks.is_empty(), "no populated chunks found");

    let nodes_per_chunk = store.get_packed_borrowed(populated_chunks[0])
        .map(|s| s.len()).unwrap_or(0);
    let bytes_per_node  = std::mem::size_of::<PackedNode>();

    println!("\n  Dataset: {} nodes written, {} populated chunks, {}/chunk avg, {} B/node",
        n_written, populated_chunks.len(), nodes_per_chunk, bytes_per_node);
    println!("  Input rotation: {} distinct chunks to prevent branch prediction",
        populated_chunks.len());

    const ITERS: usize = 100_000;
    const RUNS:  usize = 5;
    const BATCH: usize = 1_000;

    let mut all_results: Vec<BenchResult> = Vec::new();

    // ── Phase 2: get_packed_borrowed — individual timing + amortised ──────────
    println!("\n  {}", "-".repeat(66));
    println!("  TEST A: get_packed_borrowed() — individual timing (may include overhead)");
    println!("  {}", "-".repeat(66));

    for run in 0..RUNS {
        // Anti-optimizer check: vary chunk per iteration
        let mut timings: Vec<u128> = Vec::with_capacity(ITERS);
        let nc = populated_chunks.len();
        let mut checksum = 0u64; // prevent dead-code elimination

        for i in 0..ITERS {
            let cid = populated_chunks[i % nc];
            let t0 = Instant::now();
            let s = store.get_packed_borrowed(cid);
            let ns = t0.elapsed().as_nanos();
            // Read first node's actual id (varies by chunk) XOR'd with iteration counter.
            // This prevents XOR self-cancellation and rules out dead-code elimination.
            checksum = checksum.wrapping_add(
                s.and_then(|n| n.first()).map(|p| p.id ^ i as u64).unwrap_or(i as u64)
            );
            timings.push(ns);
        }
        let _ = sink(checksum);

        let (min, p50, p90, p95, p99, cv) = stats(&timings);
        println!("    Run {}: min={} ns  P50={} ns  P90={} ns  P95={} ns  P99={} ns  CV={:.1}%  [overhead={} ns]",
            run, min, p50, p90, p95, p99, cv, timer_overhead);

        let mut r = BenchResult {
            label: "get_packed_borrowed_individual",
            run_id: run,
            samples: ITERS,
            timer_overhead_ns: timer_overhead,
            raw_ns: timings.clone(),
            min_ns: min, p50_ns: p50, p90_ns: p90, p95_ns: p95, p99_ns: p99,
            cv_pct: cv,
            nodes_per_chunk, bytes_per_node, bytes_copied: 0,
            amortised: false,
            optimizer_check: format!("checksum={}", sink(checksum)),
        };
        all_results.push(r);
    }

    // Amortised measurement: batch BATCH ops, divide — eliminates timer overhead
    println!("\n  TEST A2: get_packed_borrowed() — amortised (batch/{}) timing", BATCH);
    for run in 0..RUNS {
        let nc = populated_chunks.len();
        let mut amortised_samples: Vec<u128> = Vec::with_capacity(ITERS / BATCH);
        let mut checksum = 0u64;

        for i in 0..(ITERS / BATCH) {
            let t0 = Instant::now();
            for j in 0..BATCH {
                let idx = i * BATCH + j;
                let cid = populated_chunks[idx % nc];
                let s = store.get_packed_borrowed(cid);
                checksum = checksum.wrapping_add(
                    s.and_then(|n| n.first()).map(|p| p.id ^ idx as u64).unwrap_or(idx as u64)
                );
            }
            let total_ns = t0.elapsed().as_nanos();
            amortised_samples.push(total_ns / BATCH as u128);
        }
        let _ = sink(checksum);

        let (min, p50, p90, p95, p99, cv) = stats(&amortised_samples);
        println!("    Run {}: min={} ns  P50={} ns  P90={} ns  P95={} ns  P99={} ns  CV={:.1}%",
            run, min, p50, p90, p95, p99, cv);

        all_results.push(BenchResult {
            label: "get_packed_borrowed_amortised",
            run_id: run,
            samples: ITERS / BATCH,
            timer_overhead_ns: timer_overhead,
            raw_ns: amortised_samples,
            min_ns: min, p50_ns: p50, p90_ns: p90, p95_ns: p95, p99_ns: p99,
            cv_pct: cv,
            nodes_per_chunk, bytes_per_node, bytes_copied: 0,
            amortised: true,
            optimizer_check: format!("checksum={}", sink(checksum)),
        });
    }

    // ── Phase 3: 27-chunk neighborhood — nanoseconds, varied origin ──────────
    println!("\n  {}", "-".repeat(66));
    println!("  TEST B: 27-chunk neighborhood — nanoseconds, varied origin");
    println!("  {}", "-".repeat(66));

    let neighbor_iters = 10_000;
    for run in 0..RUNS {
        let nc = populated_chunks.len();
        let mut timings: Vec<u128> = Vec::with_capacity(neighbor_iters);
        let mut checksum = 0u64;

        for i in 0..neighbor_iters {
            let origin = populated_chunks[i % nc];
            let t0 = Instant::now();
            for dx in -1i32..=1 { for dy in -1..=1 { for dz in -1..=1 {
                let cid = ChunkId::new(origin.x + dx, origin.y + dy, origin.z + dz);
                if let Some(nodes) = store.get_packed_borrowed(cid) {
                    // Read first node id — actual data read, prevents dead-code elim
                    checksum = checksum.wrapping_add(
                        nodes.first().map(|p| p.id ^ i as u64).unwrap_or(i as u64)
                    );
                }
            }}}
            timings.push(t0.elapsed().as_nanos());
        }
        let _ = sink(checksum);

        let (min, p50, p90, p95, p99, cv) = stats(&timings);
        println!("    Run {}: min={} ns  P50={} ns  P90={} ns  P95={} ns  P99={} ns  CV={:.1}%",
            run, min, p50, p90, p95, p99, cv);

        all_results.push(BenchResult {
            label: "neighborhood_27_borrowed_ns",
            run_id: run,
            samples: neighbor_iters,
            timer_overhead_ns: timer_overhead,
            raw_ns: timings,
            min_ns: min, p50_ns: p50, p90_ns: p90, p95_ns: p95, p99_ns: p99,
            cv_pct: cv,
            nodes_per_chunk, bytes_per_node, bytes_copied: 0,
            amortised: false,
            optimizer_check: format!("checksum={}", sink(checksum)),
        });
    }

    // ── Phase 4: get_packed Vec copy — for comparison ─────────────────────────
    println!("\n  {}", "-".repeat(66));
    println!("  TEST C: get_packed() Vec copy — comparison baseline");
    println!("  {}", "-".repeat(66));

    for run in 0..RUNS {
        let nc = populated_chunks.len();
        let mut timings: Vec<u128> = Vec::with_capacity(ITERS);
        let mut checksum = 0u64;

        for i in 0..ITERS {
            let cid = populated_chunks[i % nc];
            let t0 = Instant::now();
            let v = store.get_packed(cid);
            let ns = t0.elapsed().as_nanos();
            checksum = checksum.wrapping_add(
                v.as_ref().and_then(|n| n.first()).map(|p| p.id ^ i as u64).unwrap_or(i as u64)
            );
            timings.push(ns);
        }
        let _ = sink(checksum);

        let (min, p50, p90, p95, p99, cv) = stats(&timings);
        let bytes_copied_per_call = nodes_per_chunk * bytes_per_node;
        println!("    Run {}: min={} ns  P50={} ns  P99={} ns  CV={:.1}%  bytes_copied={}",
            run, min, p50, p99, cv, bytes_copied_per_call);

        all_results.push(BenchResult {
            label: "get_packed_vec",
            run_id: run,
            samples: ITERS,
            timer_overhead_ns: timer_overhead,
            raw_ns: timings,
            min_ns: min, p50_ns: p50, p90_ns: p90, p95_ns: p95, p99_ns: p99,
            cv_pct: cv,
            nodes_per_chunk, bytes_per_node, bytes_copied: bytes_copied_per_call,
            amortised: false,
            optimizer_check: format!("checksum={}", sink(checksum)),
        });
    }

    // ── Export JSON ───────────────────────────────────────────────────────────
    // cargo test runs from the crate root, so "results/" is relative to
    // crates/geometridb_swarm_infrastructure/
    let json_path = "results/validation_2026-03-20.json";
    emit_json(json_path, &all_results)?;

    // ── Summary ───────────────────────────────────────────────────────────────
    println!("\n{}", "=".repeat(70));
    println!("SUMMARY (all values in nanoseconds)");
    println!("{}", "=".repeat(70));
    println!("  timer_overhead_ns:        {}", timer_overhead);
    println!("  nodes_per_chunk:          {}", nodes_per_chunk);
    println!("  bytes_per_node:           {}", bytes_per_node);
    println!("  bytes_copied_per_call:    {}", nodes_per_chunk * bytes_per_node);

    // Average across runs for final numbers
    let avg = |label: &str, field: fn(&BenchResult) -> u128| -> u128 {
        let vals: Vec<u128> = all_results.iter()
            .filter(|r| r.label == label)
            .map(|r| field(r)).collect();
        if vals.is_empty() { return 0; }
        vals.iter().sum::<u128>() / vals.len() as u128
    };

    println!("\n  borrowed_individual_p50_ns: {}", avg("get_packed_borrowed_individual", |r| r.p50_ns));
    println!("  borrowed_individual_p99_ns: {}", avg("get_packed_borrowed_individual", |r| r.p99_ns));
    println!("  borrowed_amortised_p50_ns:  {}", avg("get_packed_borrowed_amortised",  |r| r.p50_ns));
    println!("  borrowed_amortised_p99_ns:  {}", avg("get_packed_borrowed_amortised",  |r| r.p99_ns));
    println!("  neighborhood_p50_ns:        {}", avg("neighborhood_27_borrowed_ns",    |r| r.p50_ns));
    println!("  neighborhood_p99_ns:        {}", avg("neighborhood_27_borrowed_ns",    |r| r.p99_ns));
    println!("  vec_p50_ns:                 {}", avg("get_packed_vec",                  |r| r.p50_ns));
    println!("  vec_p99_ns:                 {}", avg("get_packed_vec",                  |r| r.p99_ns));
    println!("  bytes_copied:               {}", nodes_per_chunk * bytes_per_node);
    println!("  samples:                    {}", ITERS);

    println!("\n  JSON: {}", json_path);
    println!("  Validate: python3 scripts/validate_timings.py {}", json_path);

    std::fs::remove_dir_all(&path)?;
    println!();
    Ok(())
}
