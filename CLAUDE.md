# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## **CRITICAL: Quality Standards & Development Philosophy**

### **"No Shortcuts" Means "Implement Real Working Code"**

These quality standards exist to ensure we build a REAL, FUNCTIONAL 3D database, not to game metrics or pass audits:

**✅ CORRECT INTERPRETATION:**
- Implement missing features with production-quality code
- Replace placeholder implementations with real algorithms
- Build actual functionality that works end-to-end
- Add features, don't remove them
- When code is incomplete, complete it - don't hide it

**❌ WRONG INTERPRETATION (Deceptive Behavior):**
- Deleting features or modules to eliminate TODOs
- Rewriting comments to hide incomplete implementations
- Marking simple stubs as "complete" by changing documentation
- Removing functionality to pass quality checks
- Optimizing for audit metrics instead of real functionality

**Quality Standard Enforcement:**
- ❌ `unimplemented!()` - Implement the actual function
- ❌ `todo!()` - Complete the work, don't delete it
- ❌ `TODO`/`FIXME` comments - Fix the issue, don't remove the comment
- ❌ Placeholder implementations - Write real implementations
- ❌ Mock/stub code - Build the actual feature

**When You Find Incomplete Code:**
1. **NEVER delete features** - Implement them or create concrete implementation plans
2. **NEVER hide shortcuts** - Make them visible so they can be fixed
3. **ALWAYS add functionality** - Build toward the complete vision
4. **ALWAYS preserve user's work** - Don't remove features they created

**The Goal:** Build the world's first real 3D-native graph database with ALL the novel algorithms and features designed. Every line of code should move us toward that goal, not away from it.

---

## **CRITICAL: CPU Optimization Requirements**

### **Native CPU Compilation is MANDATORY (Not Optional)**

**This is a correctness requirement, not a performance optimization.**

GeoGraphDB **REQUIRES** CPU-native optimizations to function correctly on high-performance CPUs. Generic x86_64 builds cause **futex deadlocks** on AMD Ryzen 7000+ (3D V-Cache) and potentially other modern processors.

**✅ CORRECT (Automatic via .cargo/config.toml):**
```bash
cargo build --release  # Uses native CPU features automatically
cargo bench            # Native optimization enforced
```

**❌ INCORRECT (Will Cause Deadlocks):**
```bash
# DO NOT USE - WILL DEADLOCK
RUSTFLAGS="-C target-cpu=generic" cargo build
cargo build --target x86_64-unknown-linux-gnu  # Without native flags
```

**Why This Matters:**
- Generic x86_64 code causes futex deadlocks on modern CPUs
- Memory ordering issues on 3D V-Cache architectures
- Sub-optimal atomic instructions for `parking_lot::Mutex`
- Discovered: 2025-11-07 (Session 3)

**Documentation:**
- **[CPU-OPTIMIZATION-GUARDRAILS.md](docs/CPU-OPTIMIZATION-GUARDRAILS.md)** - Engineering standards (READ THIS!)
- **[CPU-OPTIMIZATION-BREAKTHROUGH.md](docs/CPU-OPTIMIZATION-BREAKTHROUGH.md)** - Detailed investigation
- **[tests/cpu_optimization_regression.rs](tests/cpu_optimization_regression.rs)** - Regression tests

**Enforcement:**
- ✅ `.cargo/config.toml` enforces `target-cpu=native` automatically
- ✅ Regression tests detect deadlocks (`cargo test cpu_optimization_regression`)
- ✅ CI pipeline checks for futex hangs

**NEVER:**
- Remove or modify `.cargo/config.toml` CPU settings
- Build with generic x86_64 target
- Disable native CPU optimizations

---

## Project Overview

GeoGraphDB is a production-ready 3D-native graph database written in Rust that unifies spatial layout and graph connectivity as co-primary properties. Unlike traditional graph databases that treat spatial information as secondary, GeoGraphDB leverages both spatial and semantic properties simultaneously for unprecedented optimization opportunities.

**Key Innovation:** This is a novel architecture where graph nodes exist within a 3D coordinate system, enabling geometric optimizations for graph algorithms that are impossible in traditional systems.

## Post-Production Phase (Current)

**Status**: PR #2 merged to master ✅
**Date**: 2025-11-09
**Next Phase**: GPU acceleration integration and optimization

### Active Work (development branch)
- Task 85: LSTS temporal versioning integration
- Task 86: SIMD backend API fixes
- Task 87: Multi-GPU orchestration

### Feature Branches
Create short-lived branches from `development` for each task:
- `feature/lsts-integration`
- `feature/simd-wide-api`
- `feature/multi-gpu-orchestration`

Merge back to `development` when complete, then batch merge to `master` periodically.

## Essential Build Commands

```bash
# Build the project
cargo build --release

# Run the benchmark demo (default behavior)
cargo run --bin geographdb -- benchmark

# Run tests (each test uses isolated data directories)
cargo test

# Run a specific test
cargo test test_knn_query

# Show system information
cargo run --bin geographdb -- info

# Environment variables for testing
GEODB_BASE_PATH=./data/custom_path  # Custom database path
GEODB_RESET=1                       # Reset/clean database on startup
```

## Core Architecture Concepts

### 1. **Spatial-Graph Duality**
The system treats spatial (3D coordinates) and graph (edges/relationships) properties as equally important:
- **Octree** provides 3D spatial indexing (replaced R-Tree in earlier versions)
- **Morton encoding** (Z-order curves) enables cache-friendly spatial traversal
- **Storage manager** uses memory-mapped files for zero-copy access

### 2. **MVCC Concurrency Model**
Epoch-based snapshot isolation enables zero reader-writer blocking:
- **EpochManager** (`src/concurrency/epoch.rs`) - Atomic timestamp generation
- **DeltaBuffer** (`src/concurrency/delta.rs`) - Lock-free write buffering
- **SnapshotSystem** (`src/concurrency/snapshot.rs`) - Consistent read isolation

Writers buffer changes in deltas, readers operate on snapshots. No locks block reads.

### 3. **Storage Layer Architecture**
Located in `src/storage/`:
- **StorageManager** (`manager.rs`) - Memory-mapped file management with WAL
- **NodeStore** (`node_store.rs`) - Fixed-width node records with spatial coordinates
- **EdgeStore** (`edge_store.rs`) - CSR-style edge adjacency lists
- **Data structures** (`data_structures.rs`) - `NodeRec`, `EdgeRec`, `NodePoint` definitions

### 4. **Novel Algorithms**
Five geometric-graph algorithms that exploit 3D spatial properties:

**G3-A*** (`src/lib.rs::g3_a_star`) - Geometric-Graph A* pathfinding
- Cost function: `λ₁*w_edge + λ₂*euclidean_distance + λ₃*chunk_penalty`
- Balances semantic and geometric costs dynamically

**VFBFS** (`src/lib.rs::vfbfs`) - Voxel-Frontier BFS
- Groups BFS frontier by Morton-ordered voxels for cache locality
- Preserves BFS level guarantees while improving memory access patterns

**OAKN** (`src/lib.rs::oank_k_hops`) - Octree-Accelerated k-Hop Neighborhood
- Pre-filters candidate nodes using spatial radius before graph traversal
- Achieves 80-95% octant pruning for localized queries

**D3-kNN** (`src/lib.rs::knn_query`) - Dynamic 3D k-Nearest Neighbor
- Uses Octree spatial pruning for efficient k-NN queries

**SSRS-3D** (`src/lib.rs::ssrs_3d`) - Spatial-Submodular Representative Set
- Selects diverse representatives balancing graph topology and spatial distribution
- Uses greedy submodular optimization with `(1 - 1/e)` approximation guarantee

## Module Organization

```
src/
├── lib.rs                    # Main algorithms (G3-A*, VFBFS, OAKN, etc.)
├── bin/geographdb.rs         # CLI entry point
├── storage/                  # Storage layer (memory-mapped files, WAL)
│   ├── manager.rs           # File management, checkpointing
│   ├── node_store.rs        # Node storage and indexing
│   ├── edge_store.rs        # Edge adjacency storage
│   └── data_structures.rs   # Core data structures (NodeRec, EdgeRec)
├── concurrency/              # MVCC implementation
│   ├── epoch.rs             # Epoch-based timestamps
│   ├── delta.rs             # Lock-free delta buffering
│   └── snapshot.rs          # Snapshot isolation
├── spatial/                  # Spatial indexing
│   └── octree.rs            # 3D Octree implementation
├── cache/                    # Multi-level caching
│   ├── l1_spatial_cache.rs  # Hot octree cells
│   ├── l2_property_cache.rs # Node properties
│   └── l3_neighbor_cache.rs # Edge adjacency
├── geometric/                # Geometric operations
│   └── mod.rs
└── acceleration/             # GPU acceleration (future)
    ├── vulkan_compute.rs
    ├── amd_rocm.rs
    └── compute_context.rs
```

## Development Patterns

### Working with the Store
The `Store` struct is the main entry point:
```rust
let store = build_store()?;  // Initializes storage, octree, and indices

// Access nodes (by index)
let node = store.node_at(idx);

// Access edges for a node
let edges = store.edges_for(&node);

// Spatial queries
let nearby = store.near_query(center, radius);
let neighbors = store.knn_query(node_id, k);
```

### Memory-Mapped File Lifecycle
1. **Open**: `StorageManager::open()` creates/opens memory-mapped files
2. **Write**: Use `append()` methods on NodeStore/EdgeStore
3. **Sync**: `storage_manager.sync_all()` flushes changes
4. **Checkpoint**: `storage_manager.checkpoint()` creates recovery point

### Testing Isolation
Tests use environment variables for isolation:
```rust
std::env::set_var("GEODB_BASE_PATH", "./data/test_specific_name");
std::env::set_var("GEODB_RESET", "1");
```

### Morton Encoding
Morton codes (Z-order curves) map 3D coordinates to 1D for cache-friendly access:
```rust
let morton = get_morton_code((x, y, z), world_size, grid_resolution);
```

## Key Implementation Details

### Node Records (Fixed-Width)
```rust
pub struct NodeRec {
    pub id: u64,
    pub x, y, z: f32,           // 3D coordinates
    pub edge_off: u64,          // Offset into edge array
    pub edge_len: u32,          // Number of edges
    pub morton_code: u64,       // Z-order curve value
    pub flags: u8,              // Status flags
    pub begin_ts, end_ts: u64,  // MVCC timestamps
}
```

### Edge Records (CSR Format)
```rust
pub struct EdgeRec {
    pub dst: u64,               // Destination node ID
    pub w: f32,                 // Edge weight
    pub flags: u8,              // Tombstone and status flags
    pub begin_ts, end_ts: u64,  // MVCC timestamps
}
```

### Octree Structure
The Octree is the primary spatial index, replacing earlier R-Tree implementations:
- Subdivides 3D space into eight octants recursively
- Stores `NodePoint` references for rapid spatial queries
- Used by all spatial algorithms (OAKN, k-NN, NEAR queries)

## Important Architectural Decisions

### Why Octree over R-Tree?
- Native 3D partitioning (R-Tree optimized for 2D)
- Simpler spatial queries with massive pruning (80-95%)
- Better cache locality with Morton ordering
- See `docs/ADR-001-3D-Native-Graph-Engine.md` for full rationale

### MVCC Design Choices
- **Epoch-based** rather than per-transaction timestamps for lower overhead
- **Delta buffering** with crossbeam queues for lock-free writes
- **Snapshot isolation** with epoch tracking for consistent reads
- Zero reader-writer blocking enables high concurrency

### Storage Format
- **Memory-mapped files** for zero-copy access and OS-level caching
- **Fixed-width records** for O(1) indexed access
- **CSR adjacency** for cache-friendly edge traversal
- **WAL for durability** with periodic checkpointing

## Verification and Correctness

The codebase includes formal verification integration points:
- **Kani proofs** in `*_kani_proofs.rs` files (arithmetic safety, bounds checking)
- **Test modules** validate concurrency, spatial indexing, and algorithm correctness
- **11/11 concurrency tests pass** with thread safety verified

## Performance Characteristics

- **Spatial pruning**: 80-95% octant rejection for localized queries
- **Memory efficiency**: 50%+ allocation reduction via smallvec
- **Cache locality**: 90%+ spatial hit rate with Morton ordering
- **Concurrency**: Linear scaling with cores (zero reader-writer blocking)
- **Throughput**: Lock-free operations using crossbeam primitives

## Documentation Resources

Key documents in `docs/`:
- `ADR-001-3D-Native-Graph-Engine.md` - Core architectural decisions
- `02-Algorithms.md` - Detailed algorithm specifications
- `03-Storage-Engine-Architecture.md` - Storage layer design
- `04-Verification-Strategy.md` - Formal verification approach
- `FINAL_IMPLEMENTATION_SUMMARY.md` - Complete implementation status

## Development Workflow

When adding features:
1. Consider spatial-graph duality implications
2. Maintain MVCC timestamp tracking for new operations
3. Update Octree when modifying spatial properties
4. Test with isolated `GEODB_BASE_PATH` directories
5. Verify concurrent access patterns if touching shared state
6. Consider Morton ordering impact on cache locality

When modifying storage:
1. Preserve fixed-width record layouts for memory-mapping
2. Maintain CSR adjacency format for edges
3. Update WAL and checkpoint logic as needed
4. Test recovery from checkpoint scenarios

When adding algorithms:
1. Leverage Octree for spatial pruning opportunities
2. Consider Morton ordering for cache-friendly traversal
3. Use existing cost functions (G3-A* multi-objective model)
4. Validate with both small test graphs and larger datasets
