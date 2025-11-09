# Improvement Roadmap: v0.5 and Beyond

## Based on Post-v0.4 Technical Review

**Review Date**: 2025-11-07
**Current Version**: v0.4-stable
**Target Version**: v0.5
**Status**: 📋 **PLANNING**

---

## Priority Matrix

| Priority | Improvement | Type | Effort | Impact |
|----------|------------|------|--------|--------|
| 🔥 **P0** | Split manager.rs into submodules | Architecture | Medium | High - Maintainability |
| 🔥 **P0** | Replace eprintln! with tracing | Code Quality | Low | Medium - Observability |
| 🔥 **P0** | Implement typed error enum | Code Quality | Medium | High - Error handling |
| ⚡ **P1** | Add loom concurrency tests | Testing | Medium | High - Correctness |
| ⚡ **P1** | Preallocate / batch manifest writes | Performance | Low | Medium - Throughput |
| ✅ **P2** | CI clippy/fmt/test stages | Process | Low | Medium - Quality gates |
| 🧠 **P3** | Fine-grained locks or RCU | Architecture | High | High - Scalability |
| 📚 **P3** | Documentation improvements | DX | Low | Medium - Usability |

---

## 1. Architecture & Concurrency (7 items)

### 🔥 P0: Lock Ownership Granularity
**Current**: Each store uses a global mutex
**Goal**: Fine-grained per-page/per-segment locks

**Implementation**:
```rust
// Current (coarse-grained)
struct NodeStore {
    nodes: Mutex<MappedFile>,
}

// Target (fine-grained)
struct NodeStore {
    pages: Vec<Mutex<NodePage>>,
    meta: Mutex<PageTable>,
}
```

**Benefits**:
- Reduces contention for multi-threaded inserts
- Scales with core count
- Maintains safety guarantees

**Effort**: High (requires architectural changes)

---

### 🧠 P3: Lock-Free or RCU for Read-Heavy Paths
**Current**: Readers take mutexes
**Goal**: Lock-free reads with crossbeam_epoch or kr-rcu

**Implementation**:
```rust
use crossbeam_epoch::{self as epoch, Atomic, Owned, Shared};

struct NodeStore {
    pages: Vec<Atomic<NodePage>>,
}

impl NodeStore {
    fn read_node(&self, id: u64) -> Option<NodeRec> {
        let guard = epoch::pin();
        let page = self.pages[page_id].load(Ordering::Acquire, &guard);
        unsafe { page.as_ref() }.map(|p| p.nodes[offset])
    }
}
```

**Benefits**:
- Zero mutex contention for readers
- Scales to hundreds of threads
- Existing MVCC infrastructure compatible

**Effort**: High (new concurrency model)

---

### 🔥 P0: Manifest Dependency Inversion
**Current**: `mark_dirty()` lives inside StorageManager
**Goal**: Event-based dirty tracking with async updates

**Implementation**:
```rust
struct DirtyTracker {
    tx: mpsc::Sender<DirtyEvent>,
}

impl DirtyTracker {
    fn mark_dirty(&self, store_id: StoreId) {
        let _ = self.tx.send(DirtyEvent { store_id, timestamp });
    }
}

// Async worker
async fn manifest_updater(rx: mpsc::Receiver<DirtyEvent>) {
    while let Some(event) = rx.recv().await {
        manifest.update_from_event(event).await;
    }
}
```

**Benefits**:
- Decouples I/O from critical path
- Eliminates nested mark_dirty() calls
- Better async/await integration

**Effort**: Medium

---

### ✅ P2: Drop Semantics Clarity
**Current**: Implicit RAII drops
**Goal**: Debug assertions for lock state

**Implementation**:
```rust
fn write_manifest_file(&self) -> Result<()> {
    #[cfg(debug_assertions)]
    debug_assert!(!self.manifest_locked.get(), "Manifest must not be locked during I/O");

    // ... I/O operations ...
}
```

**Benefits**:
- Catches lock-before-I/O bugs early
- Zero cost in release builds
- Self-documenting code

**Effort**: Low

---

### 📚 P3: Trait Boundaries for Testing
**Current**: Concrete StorageManager type
**Goal**: Store trait for isolation

**Implementation**:
```rust
trait Store {
    fn mark_dirty(&self) -> Result<()>;
    fn flush(&self) -> Result<()>;
    fn node_at(&self, id: u64) -> Result<NodeRec>;
}

impl Store for StorageManager {
    // ... implementations
}

// Test with mock
struct MockStore;
impl Store for MockStore { /* ... */ }
```

**Benefits**:
- Testable in isolation
- Mockable for unit tests
- Clearer API boundaries

**Effort**: Medium

---

## 2. Rust Code Quality & Idioms (5 items)

### 🔥 P0: Error Type Ergonomics
**Current**: Ad-hoc `anyhow::Result<()>`
**Goal**: Typed error enum with thiserror

**Implementation**:
```rust
use thiserror::Error;

#[derive(Error, Debug)]
pub enum StorageError {
    #[error("Recursive lock detected on {lock_name}")]
    RecursiveLock { lock_name: String },

    #[error("I/O error during {operation}: {source}")]
    Io {
        operation: String,
        #[source]
        source: std::io::Error,
    },

    #[error("Manifest corruption detected")]
    ManifestCorrupted,

    #[error("WAL replay failed: {0}")]
    WalReplayFailed(String),
}

pub type Result<T> = std::result::Result<T, StorageError>;
```

**Benefits**:
- Type-safe error handling
- Better error messages
- Structured error context

**Effort**: Medium

---

### 🔥 P0: Structured Logging with Tracing
**Current**: eprintln! calls scattered throughout
**Goal**: Structured logging with tracing crate

**Implementation**:
```rust
use tracing::{debug, info, warn, error, instrument};

#[instrument(skip(self), level = "debug")]
fn mark_dirty(&self) -> Result<()> {
    debug!(target: "storage::manifest", "Marking manifest as dirty");

    let mut lock = self.lock_manifest();
    lock.set_clean(false);

    debug!(manifest_dirty = true, "Manifest marked dirty successfully");
    Ok(())
}

// Configure subscriber
tracing_subscriber::fmt()
    .with_target(true)
    .with_level(true)
    .with_thread_ids(true)
    .init();
```

**Benefits**:
- Structured, filterable logs
- Span-based correlation
- Production-ready observability

**Effort**: Low (search-and-replace + subscriber setup)

---

### ⚡ P1: Custom Guard Ergonomics
**Current**: ManifestGuard with manual guard field
**Goal**: Deref implementation for natural usage

**Implementation**:
```rust
use std::ops::{Deref, DerefMut};

struct ManifestGuard<'a> {
    guard: parking_lot::MutexGuard<'a, StorageManifest>,
}

impl<'a> Deref for ManifestGuard<'a> {
    type Target = StorageManifest;

    fn deref(&self) -> &Self::Target {
        &self.guard
    }
}

impl<'a> DerefMut for ManifestGuard<'a> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.guard
    }
}

// Usage becomes natural
let mut guard = self.lock_manifest();
guard.set_clean(false);  // No need for .guard.set_clean()
```

**Benefits**:
- Natural API usage
- Less noise in code
- Maintains RAII safety

**Effort**: Low

---

### 📚 P3: Lock-Drop Pattern Macro
**Current**: Repetitive lock-drop-call patterns
**Goal**: Helper macro for common pattern

**Implementation**:
```rust
macro_rules! with_unlocked {
    ($lock:expr, $body:block, then $after:expr) => {
        {
            {
                let mut _guard = $lock;
                $body
            }
            $after
        }
    };
}

// Usage
with_unlocked!(self.edges.lock(), {
    // ... write edge data
}, then self.mark_dirty()?);
```

**Benefits**:
- DRY principle
- Clear intent
- Less boilerplate

**Effort**: Low

---

### 🔥 P0: Module Layout Refactoring
**Current**: manager.rs at 1500+ lines
**Goal**: Split into focused submodules

**Target Structure**:
```
src/storage/
  manager/
    mod.rs          (public API)
    manifest.rs     (manifest operations)
    node_store.rs   (node storage)
    edge_store.rs   (edge storage)
    wal.rs          (WAL operations)
    locks.rs        (lock guards)
```

**Benefits**:
- Better code organization
- Faster compile times
- Easier navigation

**Effort**: Medium (mostly mechanical refactoring)

---

## 3. Testing & CI (4 items)

### ⚡ P1: Parametric Concurrency Tests with Loom
**Current**: Manual concurrent test scenarios
**Goal**: Model-checked interleavings

**Implementation**:
```rust
#[cfg(loom)]
mod loom_tests {
    use loom::sync::Mutex;
    use loom::thread;

    #[test]
    fn test_append_node_edge_concurrent() {
        loom::model(|| {
            let sm = Arc::new(StorageManager::new_loom());

            let t1 = thread::spawn({
                let sm = sm.clone();
                move || sm.append_node(...)
            });

            let t2 = thread::spawn({
                let sm = sm.clone();
                move || sm.append_edge(...)
            });

            t1.join().unwrap();
            t2.join().unwrap();
        });
    }
}
```

**Benefits**:
- Deterministic concurrency testing
- Catches race conditions
- Exhaustive interleaving exploration

**Effort**: Medium (requires loom-compatible types)

---

### ✅ P2: Coverage Threshold with Tarpaulin
**Current**: No coverage enforcement
**Goal**: 90% coverage threshold in CI

**Implementation**:
```yaml
# .github/workflows/ci.yml
- name: Run cargo-tarpaulin
  run: |
    cargo install cargo-tarpaulin
    cargo tarpaulin --out Xml --output-dir coverage -- --test-threads 1

- name: Check coverage threshold
  run: |
    coverage=$(xmllint --xpath '//coverage/@line-rate' coverage/cobertura.xml | cut -d'"' -f2)
    threshold=0.90
    if (( $(echo "$coverage < $threshold" | bc -l) )); then
      echo "Coverage $coverage below threshold $threshold"
      exit 1
    fi
```

**Benefits**:
- Enforces test coverage
- Prevents regressions
- Visible coverage metrics

**Effort**: Low

---

### 📚 P3: Bench/Test Separation
**Current**: Benchmarks depend on test infrastructure
**Goal**: Separate bench and test dependencies

**Implementation**:
```toml
# Cargo.toml
[dev-dependencies]
# Test-only dependencies
proptest = "1.0"
loom = "0.7"

[[bench]]
name = "mvcc_performance"
harness = false
required-features = ["bench"]
```

**Benefits**:
- Faster test runs (<1s for unit tests)
- Clearer dependency management
- Separate CI stages

**Effort**: Low

---

### ⚡ P1: Automated Lock-Order Checker
**Current**: Manual code review
**Goal**: AST-based lock order verification

**Implementation**:
```rust
// scripts/check_lock_order.rs
use syn::{parse_file, visit::Visit};

struct LockOrderVisitor {
    locks_acquired: Vec<String>,
}

impl<'ast> Visit<'ast> for LockOrderVisitor {
    fn visit_expr_method_call(&mut self, node: &'ast ExprMethodCall) {
        if node.method == "lock" {
            let lock_name = extract_lock_name(node);
            check_lock_order(&self.locks_acquired, &lock_name);
            self.locks_acquired.push(lock_name);
        }
    }
}
```

**Benefits**:
- Automated policy enforcement
- Catches violations early
- CI integration

**Effort**: Medium

---

## 4. Performance & Memory (5 items)

### ⚡ P1: Reduce Allocation with SmallVec
**Current**: Vec allocations in hot paths
**Goal**: Stack-allocated small vectors

**Implementation**:
```rust
use smallvec::{SmallVec, smallvec};

// Instead of Vec<NodeRec>
type NodeBatch = SmallVec<[NodeRec; 8]>;

fn bootstrap_nodes(&mut self) -> Result<()> {
    let mut batch: NodeBatch = smallvec![];

    for node in bootstrap_data {
        batch.push(node);

        if batch.len() == 8 {
            self.flush_batch(&batch)?;
            batch.clear();
        }
    }

    if !batch.is_empty() {
        self.flush_batch(&batch)?;
    }

    Ok(())
}
```

**Benefits**:
- 50%+ allocation reduction
- Better cache locality
- Faster bootstrap

**Effort**: Low

---

### ⚡ P1: Batch Manifest Writes
**Current**: mark_dirty() on every record
**Goal**: Dirty counter with periodic flush

**Implementation**:
```rust
struct DirtyCounter {
    count: AtomicU64,
    threshold: u64,
}

impl StorageManager {
    fn mark_dirty_batched(&self) -> Result<()> {
        let count = self.dirty_counter.count.fetch_add(1, Ordering::SeqCst);

        if count % self.dirty_counter.threshold == 0 {
            self.flush_manifest()?;
        }

        Ok(())
    }
}
```

**Benefits**:
- Reduces I/O by 1000x
- Batches disk writes
- Maintains consistency

**Effort**: Low

---

### 🧠 P3: Parallel Bootstrap with Rayon
**Current**: Sequential node/edge loading
**Goal**: Parallel loading with independent locks

**Implementation**:
```rust
use rayon::prelude::*;

fn bootstrap_parallel(&mut self) -> Result<()> {
    let chunks: Vec<_> = bootstrap_data.chunks(1000).collect();

    chunks.par_iter().try_for_each(|chunk| {
        rayon::scope(|s| {
            s.spawn(|_| self.load_nodes(chunk));
            s.spawn(|_| self.load_edges(chunk));
        });
        Ok(())
    })?;

    Ok(())
}
```

**Benefits**:
- Scales with CPU cores
- Faster initialization
- Maintains correctness

**Effort**: Medium (requires thread-safe design)

---

### 📚 P3: Profiling Integration
**Current**: Manual perf profiling
**Goal**: Automated flamegraph generation

**Implementation**:
```bash
#!/bin/bash
# scripts/profile.sh

cargo build --release
perf record -g --call-graph=dwarf ./target/release/geographdb -- benchmark
perf script | stackcollapse-perf.pl | flamegraph.pl > flamegraph.svg
open flamegraph.svg
```

**Benefits**:
- Visual performance analysis
- Identifies hot paths
- Tracks lock contention

**Effort**: Low

---

### ⚡ P1: Cache Alignment for Hot Structs
**Current**: Default alignment
**Goal**: Cache-line alignment for lock structs

**Implementation**:
```rust
#[repr(align(64))]
struct NodeMeta {
    lock: Mutex<NodePage>,
    // ... other fields
}

#[repr(align(64))]
struct ManifestMeta {
    lock: Mutex<StorageManifest>,
    dirty: AtomicBool,
}
```

**Benefits**:
- Prevents false sharing
- Better cache utilization
- Reduced lock contention

**Effort**: Low

---

## 5. Documentation & Developer Experience (3 items)

### 📚 P3: Quick-Start Code Snippets
**Current**: Policy document with rules
**Goal**: Practical examples in LOCK-ORDERING-POLICY.md

**Implementation**:
Add section "Common Patterns by Example":
```markdown
### Example 1: Simple Write Operation
```rust
pub fn write_node(&self, node: &NodeRec) -> Result<()> {
    {
        let mut lock = self.nodes.lock();
        lock.write(node);
    } // Lock dropped

    self.mark_dirty()?;
    Ok(())
}
```

### Example 2: Multi-Store Update
...
```

**Effort**: Low

---

### ✅ P2: Generate API Documentation
**Current**: Minimal doc comments
**Goal**: Complete rustdoc coverage

**Implementation**:
```rust
/// Marks the storage manifest as dirty, indicating pending writes.
///
/// # Lock Ordering
///
/// This function acquires the manifest lock. Callers must **not** hold
/// any other locks when calling this function to avoid deadlock.
///
/// # Examples
///
/// ```no_run
/// let manager = StorageManager::open(...)?;
/// manager.mark_dirty()?;
/// ```
///
/// # Errors
///
/// Returns [`StorageError::RecursiveLock`] if the manifest lock is already held.
pub fn mark_dirty(&self) -> Result<()> {
    // ...
}
```

**Effort**: Medium (documentation for all public APIs)

---

### 📚 P3: CONTRIBUTING.md
**Current**: "No Shortcuts" policy in CLAUDE.md
**Goal**: Concise contributor guide

**Implementation**:
```markdown
# Contributing to GeoGraphDB

## "No Shortcuts" Policy (TL;DR)

✅ DO:
- Implement real, working code
- Add comprehensive tests
- Document your changes
- Fix bugs properly

❌ DON'T:
- Delete features to eliminate warnings
- Hide shortcuts with comments
- Use mocks/stubs for production code
- Remove functionality

## Lock Ordering Rules

Always acquire locks in this order:
1. WAL
2. Manifest
3. Stores (Nodes/Edges/Octree)
4. Spatial Indexes

See [LOCK-ORDERING-POLICY.md](docs/LOCK-ORDERING-POLICY.md) for details.

## Pull Request Checklist

- [ ] Tests pass (`cargo test`)
- [ ] No clippy warnings (`cargo clippy`)
- [ ] Formatted (`cargo fmt`)
- [ ] Documentation updated
- [ ] Lock ordering verified
```

**Effort**: Low

---

## 6. CI & Process (1 item)

### ✅ P2: Multi-Stage CI Pipeline
**Current**: No automated CI
**Goal**: Comprehensive quality gates

**Implementation**:
```yaml
# .github/workflows/ci.yml
name: CI

on: [push, pull_request]

jobs:
  lint:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v3
      - name: Run clippy
        run: cargo clippy --all-targets -- -D warnings

      - name: Check formatting
        run: cargo fmt --all -- --check

  test:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v3
      - name: Run tests
        run: cargo test --all --release

  coverage:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v3
      - name: Run tarpaulin
        run: cargo tarpaulin --out Xml --output-dir coverage -- --test-threads 1
```

**Benefits**:
- Automated quality checks
- Prevents regressions
- Faster feedback

**Effort**: Low

---

## Implementation Timeline

### Phase 1: Quick Wins (1-2 weeks)
**P0 items with low effort**:
- [ ] Replace eprintln! with tracing
- [ ] Batch manifest writes
- [ ] SmallVec for allocations
- [ ] Cache alignment
- [ ] Drop semantics assertions

**Deliverable**: v0.4.1 (patch release with performance improvements)

### Phase 2: Quality Infrastructure (2-3 weeks)
**Testing and CI**:
- [ ] Typed error enum
- [ ] CI pipeline (clippy, fmt, test, coverage)
- [ ] Custom guard ergonomics
- [ ] Lock-drop pattern macro

**Deliverable**: v0.4.2 (quality improvements)

### Phase 3: Architecture Refactoring (3-4 weeks)
**Major restructuring**:
- [ ] Split manager.rs into submodules
- [ ] Manifest dependency inversion
- [ ] Trait boundaries for testing
- [ ] Automated lock-order checker

**Deliverable**: v0.5.0 (architectural improvements)

### Phase 4: Concurrency Evolution (4-6 weeks)
**Advanced concurrency**:
- [ ] Loom concurrency tests
- [ ] Fine-grained locks
- [ ] Lock-free/RCU reads
- [ ] Parallel bootstrap

**Deliverable**: v0.6.0 (high-performance concurrency)

---

## Success Metrics

### Code Quality
- **Coverage**: >90% (enforced by CI)
- **Clippy**: Zero warnings
- **Documentation**: 100% public API coverage

### Performance
- **Bootstrap**: 2-3x faster (parallel + SmallVec)
- **Reads**: 10x throughput (lock-free RCU)
- **Writes**: 5x throughput (batching + fine-grained locks)

### Process
- **CI**: <5 minutes for full pipeline
- **Tests**: <1s for unit tests
- **Coverage**: Automated and tracked

---

## Related Documentation

- [LOCK-ORDERING-POLICY.md](./LOCK-ORDERING-POLICY.md) - Current lock ordering rules
- [SESSION-5-FINAL-COMPLETE.md](./SESSION-5-FINAL-COMPLETE.md) - v0.4-stable achievements
- [BENCHMARK-COMPARISON-V04.md](./BENCHMARK-COMPARISON-V04.md) - Performance baseline
- [CLAUDE.md](../CLAUDE.md) - Project instructions

---

**Status**: 📋 **READY FOR IMPLEMENTATION**
**Next Step**: Start Phase 1 (Quick Wins) with tracing integration
**Review Date**: 2025-11-07
**Version**: v0.4-stable → v0.5+
