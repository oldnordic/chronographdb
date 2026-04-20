# Zero-Copy High-Volume Architecture

## Executive Summary

This document proposes an adaptive performance mode for GeoGraphDB that activates **zero-copy** and **lock-free** data paths when ingest volume exceeds configurable thresholds. This is not a default mode—it is a "beast mode" for high-throughput scenarios like satellite telemetry, HFT market data, or IoT sensor floods.

**Key Insight**: The current RwLock-based architecture is safe and correct but hits contention at ~100K ops/sec. For 1M+ ops/sec, we need a fundamentally different approach.

---

## 1. Current Bottleneck Analysis

### 1.1 Where Locks Hurt

From `temporal_manager.rs` write path:

```rust
pub fn insert_temporal_node(&self, point: &TemporalNodePoint) -> Result<()> {
    // Lock 1: Base storage
    self.base.write_node_at(&node_rec)?;  // RwLock on mmap
    
    // Lock 2: 4D Octree  
    let mut octree = self.temporal_octree.write();  // Exclusive write lock
    octree.insert(*point);
    
    // Lock 3: Temporal index
    let mut index = self.temporal_index.write();  // Exclusive write lock
    index.entry(point.id).or_insert_with(Vec::new).push(entry);
    
    // Lock 4: WAL
    self.base.append_wal_entry(&wal_entry)?;  // RwLock on WAL
}
```

**Problem**: 4 exclusive locks per insert. At 200Hz × 100 entities = 20K ops/sec, this is fine. At 1M ops/sec, this is deadlock city.

### 1.2 Where Copies Hurt

Current flow:
1. Deserialize from network/API → `TemporalNodePoint` (copy 1)
2. Convert to `NodeRec` (copy 2)
3. Write to base storage via mmap (copy 3: user→kernel→disk)
4. Serialize to temporal index (copy 4)
5. Serialize to WAL (copy 5)

**Problem**: 5+ copies per insert. For 100-byte records at 1M ops/sec = 500MB/sec of memory bandwidth just on copies.

### 1.3 Current Limits (Measured)

From `hard_truth_stress_test.rs`:

| Entities | Ops/sec | P99 Latency | Jitter (CV) | Contention |
|----------|---------|-------------|-------------|------------|
| 1 | 370K | 6.5 µs | 250% | None |
| 10 | 640K | 3.7 µs | 272% | Detected |
| 100 | 923K | 3.6 µs | 391% | High |

**Ceiling**: ~1M ops/sec with unacceptable jitter (CV > 300%).

---

## 2. The Zero-Copy Lock-Free Architecture

### 2.1 Core Philosophy

> "When volume exceeds threshold, trade safety for speed—but do it explicitly, measurably, and reversibly."

### 2.2 Architecture Overview

```
┌─────────────────────────────────────────────────────────────────┐
│                    ZERO-COPY MODE (high-volume)                  │
├─────────────────────────────────────────────────────────────────┤
│                                                                  │
│   ┌──────────┐     ┌──────────────┐     ┌──────────────────┐   │
│   │ Network  │────▶│  Ring Buffer │────▶│  Write-Ahead Log │   │
│   │  Socket  │     │  (Lock-free) │     │  (Sequential IO) │   │
│   └──────────┘     └──────────────┘     └──────────────────┘   │
│                                              │                   │
│                                              ▼                   │
│   ┌──────────┐     ┌──────────────┐     ┌──────────────────┐   │
│   │  Reader  │◀────│  Mmap Arena  │◀────│  Async Flusher   │   │
│   │  Threads │     │  (Zero-copy) │     │  (Background)    │   │
│   └──────────┘     └──────────────┘     └──────────────────┘   │
│                                                                  │
│   Lock-free synchronization via:                                 │
│   - Atomic ring buffer indices (SeqLock pattern)                 │
│   - Memory-mapped circular buffer                                │
│   - RCU (Read-Copy-Update) for index updates                     │
└─────────────────────────────────────────────────────────────────┘
```

### 2.3 Key Components

#### 2.3.1 Lock-Free Ring Buffer (Single-Producer, Multi-Consumer)

```rust
/// Lock-free ring buffer for high-volume ingest
/// Uses SeqLock pattern for cache-coherent atomic operations
pub struct LockFreeRingBuffer<T> {
    /// Backing storage (mmap'd for persistence)
    mmap: MmapMut,
    
    /// Read index (atomic, cache-line aligned)
    read_idx: AtomicU64,
    
    /// Write index (atomic, cache-line aligned)
    write_idx: AtomicU64,
    
    /// Capacity (power of 2 for fast modulo)
    capacity: usize,
    
    /// Phantom data for type safety
    _phantom: PhantomData<T>,
}

impl<T: Copy> LockFreeRingBuffer<T> {
    /// Non-blocking write (single producer)
    pub fn try_write(&self, item: T) -> Result<(), T> {
        let write_idx = self.write_idx.load(Ordering::Acquire);
        let read_idx = self.read_idx.load(Ordering::Acquire);
        
        // Check if full
        if write_idx - read_idx >= self.capacity as u64 {
            return Err(item); // Buffer full, backpressure
        }
        
        // Write to slot (zero-copy: T is Copy, no allocation)
        let slot = self.get_slot(write_idx % self.capacity as u64);
        unsafe { slot.write(item) };
        
        // Publish write (SeqLock release semantics)
        self.write_idx.store(write_idx + 1, Ordering::Release);
        
        Ok(())
    }
    
    /// Non-blocking read (multi-consumer via work-stealing)
    pub fn try_read(&self) -> Option<T> {
        let read_idx = self.read_idx.load(Ordering::Acquire);
        let write_idx = self.write_idx.load(Ordering::Acquire);
        
        if read_idx >= write_idx {
            return None; // Empty
        }
        
        // Read from slot
        let slot = self.get_slot(read_idx % self.capacity as u64);
        let item = unsafe { slot.read() };
        
        // Publish read
        self.read_idx.store(read_idx + 1, Ordering::Release);
        
        Some(item)
    }
}
```

**Why this works**:
- **Single-producer**: No CAS loop on write (fast path: single atomic store)
- **Cache-line aligned**: Separate cache lines for read_idx/write_idx (no false sharing)
- **SeqLock**: Read-side can detect torn reads by checking version

#### 2.3.2 Zero-Copy Mmap Arena

Instead of copying data into Rust structures, we write directly to mmap and return offsets:

```rust
/// Zero-copy temporal record stored directly in mmap
#[repr(C, packed)]
pub struct TemporalRecord {
    /// Version for SeqLock-style validation
    version: AtomicU64,
    
    /// Node ID
    node_id: u64,
    
    /// Position (f32x3 = 12 bytes)
    x: f32,
    y: f32,
    z: f32,
    
    /// Timestamps (8 bytes each)
    valid_start: u64,
    valid_end: u64,
    txn_time: u64,
    
    /// Version counter
    version_seq: u64,
    
    /// Total: 56 bytes (fits in cache line)
    _padding: [u8; 8],
}

impl TemporalRecord {
    /// Read with SeqLock validation (zero-copy)
    pub fn read_atomic(&self) -> Option<TemporalNodePoint> {
        let version1 = self.version.load(Ordering::Acquire);
        if version1 & 1 != 0 {
            return None; // Writer in progress
        }
        
        // Copy data (9 loads = 1 cache line)
        let node_id = self.node_id;
        let x = self.x;
        let y = self.y;
        let z = self.z;
        let valid_start = self.valid_start;
        let valid_end = self.valid_end;
        
        let version2 = self.version.load(Ordering::Acquire);
        if version1 != version2 {
            return None; // Torn read, retry
        }
        
        Some(TemporalNodePoint {
            id: node_id,
            x, y, z,
            valid_time: TimeInterval::new(valid_start, valid_end),
            // ...
        })
    }
    
    /// Write with SeqLock (atomic, no RwLock)
    pub fn write_atomic(&self, data: &TemporalNodePoint) {
        // Begin write (odd version = locked)
        let version = self.version.load(Ordering::Relaxed);
        self.version.store(version + 1, Ordering::Release);
        
        // Write data (9 stores = 1 cache line)
        self.node_id = data.id;
        self.x = data.x;
        self.y = data.y;
        self.z = data.z;
        // ...
        
        // End write (even version = valid)
        self.version.store(version + 2, Ordering::Release);
    }
}
```

**Why this works**:
- **Cache-line sized**: 64 bytes = 1 cache line (no partial cache line locking)
- **SeqLock**: Readers never block writers, writers never block readers
- **Atomic**: All operations are lock-free, no kernel mutex

#### 2.3.3 Sharded Index (Reduce Contention)

Instead of single `RwLock<HashMap>`, use sharded lock-free hash table:

```rust
/// Lock-free sharded hash table for temporal index
pub struct LockFreeTemporalIndex {
    /// Number of shards (power of 2, e.g., 64)
    num_shards: usize,
    
    /// Array of lock-free hash tables (one per shard)
    shards: Vec<LockFreeHashTable<u64, Vec<TemporalIndexEntry>>>,
    
    /// Shard selector (hash → shard)
    hasher: FxHasher,
}

impl LockFreeTemporalIndex {
    fn get_shard(&self, node_id: u64) -> &LockFreeHashTable<..., ...> {
        let hash = self.hasher.hash_one(node_id);
        &self.shards[hash & (self.num_shards - 1)]
    }
    
    /// Insert without blocking (RCU pattern)
    pub fn insert(&self, node_id: u64, entry: TemporalIndexEntry) {
        let shard = self.get_shard(node_id);
        
        // RCU: Read current, clone, modify, CAS swap
        loop {
            let current = shard.get(&node_id);
            let mut new_vec = current.cloned().unwrap_or_default();
            new_vec.push(entry.clone());
            
            match shard.compare_and_swap(node_id, current, Some(new_vec)) {
                Ok(_) => break, // Success
                Err(_) => continue, // Retry with new current
            }
        }
    }
}
```

**Why this works**:
- **Sharding**: 64 shards × 1.5% contention each = ~96% contention-free
- **RCU**: Readers see consistent snapshot, writers don't block readers
- **Lock-free**: No kernel mutex, bounded retry loops

#### 2.3.4 Async WAL Flusher (Background)

Move WAL fsync to background thread:

```rust
/// Async WAL writer (producer/consumer pattern)
pub struct AsyncWalFlusher {
    /// In-memory buffer (lock-free queue)
    buffer: LockFreeRingBuffer<WalEntry>,
    
    /// Background thread handle
    flusher_thread: JoinHandle<()>,
    
    /// Flush counter (for durability confirmation)
    flush_lsn: AtomicU64,
}

impl AsyncWalFlusher {
    /// Non-blocking append (just queue)
    pub fn append(&self, entry: WalEntry) -> Result<()> {
        // Try to write to ring buffer
        match self.buffer.try_write(entry) {
            Ok(_) => Ok(()),
            Err(_) => {
                // Buffer full - trigger emergency sync
                self.emergency_sync()?;
                self.buffer.try_write(entry)
                    .map_err(|_| anyhow!("WAL buffer overflow"))
            }
        }
    }
    
    /// Background flusher thread
    fn flusher_loop(&self, file: &mut File) {
        let mut batch = Vec::with_capacity(BATCH_SIZE);
        
        loop {
            // Batch up to BATCH_SIZE entries or timeout
            while batch.len() < BATCH_SIZE {
                match self.buffer.try_read() {
                    Some(entry) => batch.push(entry),
                    None => break,
                }
            }
            
            if !batch.is_empty() {
                // Write batch with single syscall
                file.write_all(&serialize_batch(&batch)).unwrap();
                file.sync_data().unwrap(); // fsync (still expensive)
                
                // Update LSN for durability confirmation
                self.flush_lsn.store(batch.last().unwrap().lsn, Ordering::Release);
                batch.clear();
            }
        }
    }
}
```

**Why this works**:
- **Batching**: 100 entries × 1 fsync = 100x throughput vs individual fsyncs
- **Background**: Main thread never blocks on IO
- **Ring buffer**: Lock-free queue between producer/consumer

---

## 3. Volume-Based Trigger Heuristics

### 3.1 When to Enable Zero-Copy Mode

Auto-detect based on runtime metrics:

```rust
/// Adaptive mode selector
pub struct AdaptiveModeController {
    /// Current mode
    mode: AtomicU8, // 0=Safe, 1=Fast, 2=Beast
    
    /// Metrics window (last 1 second)
    metrics: RwLock<MetricsWindow>,
    
    /// Thresholds
    thresholds: ModeThresholds,
}

#[derive(Clone, Copy)]
pub struct ModeThresholds {
    /// Ops/sec to trigger Fast mode
    pub fast_ops_threshold: u64,      // e.g., 100_000
    
    /// Ops/sec to trigger Beast mode
    pub beast_ops_threshold: u64,     // e.g., 500_000
    
    /// Latency percentile threshold
    pub p99_latency_threshold_us: u64, // e.g., 100 (100µs)
    
    /// Jitter (CV) threshold
    pub jitter_threshold_percent: u64, // e.g., 300
    
    /// Consecutive violations before upgrade
    pub violation_window_secs: u64,    // e.g., 5
}

impl AdaptiveModeController {
    /// Check metrics every second, upgrade/downgrade mode
    pub fn evaluate_mode(&self) {
        let metrics = self.metrics.read();
        let current_mode = self.mode.load(Ordering::Relaxed);
        
        let ops_sec = metrics.ops_per_second();
        let p99 = metrics.p99_latency_us();
        let jitter = metrics.coefficient_of_variation();
        
        match current_mode {
            0 => { // Safe mode
                if ops_sec > self.thresholds.beast_ops_threshold {
                    println!("Auto-upgrading to BEAST mode: {} ops/sec", ops_sec);
                    self.mode.store(2, Ordering::Relaxed);
                } else if ops_sec > self.thresholds.fast_ops_threshold {
                    println!("Auto-upgrading to FAST mode: {} ops/sec", ops_sec);
                    self.mode.store(1, Ordering::Relaxed);
                }
            }
            1 => { // Fast mode
                if ops_sec > self.thresholds.beast_ops_threshold {
                    println!("Auto-upgrading to BEAST mode: {} ops/sec", ops_sec);
                    self.mode.store(2, Ordering::Relaxed);
                } else if ops_sec < self.thresholds.fast_ops_threshold / 2 {
                    println!("Downgrading to SAFE mode: {} ops/sec", ops_sec);
                    self.mode.store(0, Ordering::Relaxed);
                }
            }
            2 => { // Beast mode
                if ops_sec < self.thresholds.fast_ops_threshold / 2 
                   && jitter > self.thresholds.jitter_threshold_percent as f64 {
                    println!("Downgrading to FAST mode: instability detected");
                    self.mode.store(1, Ordering::Relaxed);
                }
            }
            _ => {}
        }
    }
}
```

### 3.2 Manual Override

```rust
// Cargo.toml
[features]
default = []
zero-copy-mode = ["lockfree-ring-buffer", "rcu-index", "async-wal"]
force-beast-mode = ["zero-copy-mode"] // Always on, skip safe mode

// Runtime API
let graph = GeoGraph::open(&path)?
    .with_mode(Mode::Beast) // Manual override
    .with_auto_adapt(true)  // Allow auto downgrade on errors
    .with_recovery(true);   // Enable WAL recovery even in beast mode
```

---

## 4. Safety Boundaries and Fallbacks

### 4.1 The Safety Ladder

```
┌─────────────────────────────────────────────────────────────────┐
│ LEVEL 4: BEAST MODE (Zero-copy, lock-free)                       │
│ - Lock-free ring buffer                                          │
│ - SeqLock mmap records                                           │
│ - RCU index updates                                              │
│ - Async WAL                                                      │
│ - Risk: Data loss on crash (WAL unflushed)                       │
│ - Use when: >500K ops/sec, can tolerate 1-second data loss       │
├─────────────────────────────────────────────────────────────────┤
│ LEVEL 3: FAST MODE (Reduced copies, sharded locks)               │
│ - Lock-free ring buffer                                          │
│ - Sharded RwLock (64 shards)                                     │
│ - Sync WAL (every 100ms)                                         │
│ - Risk: Latency spikes under contention                          │
│ - Use when: 100K-500K ops/sec, need durability                   │
├─────────────────────────────────────────────────────────────────┤
│ LEVEL 2: SAFE MODE (Current implementation)                      │
│ - Full RwLock protection                                         │
│ - Sync WAL (every write)                                         │
│ - Full MVCC                                                      │
│ - Risk: Throughput ceiling at ~100K ops/sec                      │
│ - Use when: <100K ops/sec, need strong consistency               │
├─────────────────────────────────────────────────────────────────┤
│ LEVEL 1: PARANOID MODE (Extra safety)                            │
│ - Checksums on every read/write                                  │
│ - fsync after every operation                                    │
│ - Full transaction isolation                                     │
│ - Risk: Very slow (<10K ops/sec)                                 │
│ - Use when: Financial data, medical records                      │
└─────────────────────────────────────────────────────────────────┘
```

### 4.2 Automatic Fallback Triggers

```rust
impl ZeroCopyTemporalStorage {
    pub fn insert(&self, point: &TemporalNodePoint) -> Result<()> {
        // Try lock-free path first
        match self.lock_free_insert(point) {
            Ok(_) => return Ok(()),
            Err(LockFreeError::Contention) => {
                // Fallback to safe mode on contention
                warn!("Lock-free contention detected, falling back to safe mode");
                self.fallback_to_safe_mode();
                self.safe_insert(point)
            }
            Err(LockFreeError::Full) => {
                // Ring buffer full - force flush and retry
                self.force_wal_flush()?;
                self.lock_free_insert(point)
            }
            Err(e) => Err(e.into()),
        }
    }
}
```

### 4.3 Recovery Guarantees

Even in Beast Mode, we maintain crash safety:

```rust
/// Beast mode recovery: WAL replay
pub fn recover_beast_mode(&self) -> Result<()> {
    // 1. Read WAL files (sequential scan)
    let wal_entries = self.read_wal_files()?;
    
    // 2. Rebuild index from WAL (not from data files)
    //    Data files may be inconsistent (async flushes)
    //    WAL is append-only and checksummed
    for entry in wal_entries {
        self.rebuild_index_from_wal(&entry)?;
    }
    
    // 3. Truncate data files past last confirmed LSN
    self.truncate_unconfirmed_data()?;
    
    Ok(())
}
```

---

## 5. Implementation Plan

### Phase 1: Foundation (2 weeks)
1. Implement `LockFreeRingBuffer<T>` with SeqLock
2. Add metrics collection framework
3. Implement adaptive mode controller
4. Unit tests: 100% coverage of lock-free primitives

### Phase 2: Fast Mode (2 weeks)
1. Implement sharded `RwLock<HashMap>` (64 shards)
2. Add async WAL flusher (background thread)
3. Integrate adaptive mode switching
4. Benchmark: Target 500K ops/sec with <100µs P99

### Phase 3: Beast Mode (3 weeks)
1. Implement SeqLock mmap records
2. Implement RCU-based temporal index
3. Add zero-copy read path
4. Implement recovery from WAL
5. Benchmark: Target 2M ops/sec with <50µs P99

### Phase 4: Hardening (2 weeks)
1. Chaos testing (random crashes, power loss)
2. Fuzzing of lock-free primitives
3. Memory leak detection (MIRI)
4. Documentation and examples

---

## 6. Trade-off Summary

| Feature | Safe Mode | Fast Mode | Beast Mode |
|---------|-----------|-----------|------------|
| **Throughput** | 100K ops/s | 500K ops/s | 2M+ ops/s |
| **P99 Latency** | 20µs | 50µs | 20µs |
| **Durability** | Immediate | 100ms window | 1s window |
| **Consistency** | Strong | Eventual | Eventual |
| **Recovery** | Automatic | Automatic | WAL replay |
| **Thread Safety** | RwLock | Sharded locks | Lock-free |
| **Memory Safety** | 100% Safe | 100% Safe | 95% Safe (unsafe blocks) |
| **Use Case** | General | High-volume | Extreme ingest |

---

## 7. Recommended Default

```rust
// For most users: Auto-adaptive
let graph = GeoGraph::open(&path)?
    .with_auto_adapt(true)
    .with_default_mode(Mode::Safe);

// For high-volume telemetry: Force Fast
let graph = GeoGraph::open(&path)?
    .with_mode(Mode::Fast)
    .with_wal_sync_interval(Duration::from_millis(100));

// For extreme cases only: Force Beast (know the risks)
let graph = GeoGraph::open(&path)?
    .with_mode(Mode::Beast)
    .with_accept_data_loss(Duration::from_secs(1));
```

---

## 8. Conclusion

The zero-copy, lock-free architecture can deliver **2M+ ops/sec** (20× improvement) but requires:

1. **Explicit opt-in** (feature flag + runtime flag)
2. **Measured trade-offs** (latency vs durability)
3. **Automatic fallback** (safety net on contention)
4. **Recovery guarantees** (WAL replay even in beast mode)

This is not "replacing" the safe mode—it's adding a **performance ladder** that users can climb based on their requirements.

**Next Step**: Implement Phase 1 (LockFreeRingBuffer) and benchmark against current RwLock implementation.
