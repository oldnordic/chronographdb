# GeoGraphDB / ChronographDB - Project Context

**Project Type:** Rust research prototype - 3D/4D geometric graph database with P2P spatial networking

**Last Updated:** 2026-02-28

---

## Project Overview

GeoGraphDB (also called ChronographDB) is an experimental graph database exploring the integration of 3D spatial properties with graph connectivity. This is a **solo research prototype** - NOT production-ready software.

### Core Innovation

Traditional graph databases store data in 1D linear structures (adjacency lists, edge tables). GeoGraphDB treats data as **physical particles in 3D space** where spatial proximity is a first-class citizen:

| Property | Traditional DBs | GeoGraphDB |
|----------|----------------|------------|
| Storage layout | 1D sequence (pages, blocks) | 3D coordinate space |
| Edge cost | Pointer lookup | Geometric distance |
| Query optimization | Cost models & heuristics | Spatial locality / vector math |
| Traversal | BFS/DFS on adjacency lists | Geometric pathfinding (A*) |
| Indexing | B-Tree, hash, R-Tree | Octree with Morton encoding |
| Caching | LRU by recency | Spatial heatmap (3D chunk caching) |

### Key Technologies

- **Octree spatial indexing** with Morton encoding (Z-order curve)
- **Temporal dimension (4D)** - 3D space + time for predictive queries
- **MVCC concurrency** - 5 modes: Tuple, A+D, RCU-SI, LSTS, sCRDT
- **GPU acceleration** - ROCm/HIP and Vulkan backends
- **Memory-mapped storage** - Custom binary format with WAL
- **P2P spatial networking** - Location-aware distributed queries

---

## Building and Running

### Prerequisites

- **Rust:** Stable channel (nightly required for `simd-backend` feature)
- **OS:** Linux (tested on Arch Linux)
- **Optional:** ROCm 6.0+ for GPU acceleration (AMD RX 7900 XT tested)

### Build Commands

```bash
# Standard build (CPU only)
cargo build

# Release build
cargo build --release

# With ROCm GPU acceleration
cargo build --release --features rocm-acceleration

# With Vulkan GPU acceleration
cargo build --release --features gpu-acceleration

# With SIMD acceleration (requires nightly)
cargo +nightly build --features simd-backend
```

### Running Tests

```bash
# Run all tests
cargo test

# Run tests with output
cargo test -- --nocapture

# Run specific test
cargo test test_name

# Run with ROCm features
cargo test --features rocm-acceleration
```

### Code Quality

```bash
# Run clippy (linting)
cargo clippy -- -D warnings

# Format code
cargo fmt

# Check compilation
cargo check
```

### Running Examples

```bash
# Basic API usage demo
cargo run --example api_usage

# CSV import example
cargo run --example csv_import

# Swarm simulation with percolation analysis
cargo run --example swarm_sim

# ISS tracking with predictive routing
cargo run --example iss_routing_advanced

# Physics validation (Earth-Mars Hohmann transfer)
cargo run --example mars_validation

# Debris avoidance demo
cargo run --example debris_avoidance

# Asteroid autonomy proof (space drone swarm)
cargo run --example asteroid_autonomy_proof -- --hardware rad750

# GPS-denied navigation demo
cargo run --example gps_denied_navigation

# Obstacle avoidance with computer vision
cargo run --example obstacle_avoidance
```

### Running Benchmarks

```bash
# Run all benchmarks
cargo bench

# Specific benchmark
cargo bench --bench mvcc_performance
```

---

## Architecture Overview

### Directory Structure

```
geometric_db_concept/
├── src/
│   ├── acceleration/      # GPU backends (ROCm, Vulkan, CPU fallback)
│   ├── api/               # Public API (GeoGraph, Node, Edge types)
│   ├── auth/              # Authentication (JWT, Argon2, RBAC)
│   ├── cache/             # Adaptive caching with workload profiling
│   ├── concurrency/       # Epoch-based concurrency control
│   ├── encryption/        # AES-256-GCM, HKDF key derivation
│   ├── engine/            # Query engine (temporal, spatial joins)
│   ├── ffi/               # FFI bindings (HIP, C interop)
│   ├── geometric/         # Geometric algorithms and types
│   ├── mvcc/              # MVCC coordinator (5 modes)
│   ├── p2p/               # P2P spatial networking layer
│   ├── robotics/          # Robotics/AV module (SLAM, occupancy grids)
│   ├── spatial/           # Octree spatial indexing
│   ├── storage/           # Storage layer (WAL, node/edge stores)
│   ├── telemetry/         # System telemetry and monitoring
│   └── tls/               # TLS/SSL certificate management
├── examples/              # Working demos and benchmarks
├── tests/                 # Integration tests
├── benches/               # Criterion benchmarks
├── kernels/               # GPU kernels (HIP, Vulkan)
├── docs/                  # Documentation (25+ design docs)
├── tasks/                 # PRD specifications and trackers
└── data/                  # Runtime data directory
```

### Core Data Structures

```rust
// Node record: 72 bytes
pub struct NodeRec {
    pub id: u64,           // Unique identifier
    pub x: f32,            // 3D spatial coordinate
    pub y: f32,
    pub z: f32,
    pub velocity: Vec3,    // For temporal prediction
    pub timestamp: u64,    // Temporal dimension
    pub metadata: Vec<u8>,
    // ... MVCC fields (begin_ts, end_ts, visibility)
}

// Edge record: 48 bytes
pub struct EdgeRec {
    pub dst: u64,          // Destination node
    pub w: f32,            // Weight/cost
    pub flags: u32,
    pub temporal: u64,     // Time-varying edges
    // ... MVCC fields
}
```

### Storage Layer

- **Memory-mapped files** for efficient I/O
- **WAL (Write-Ahead Logging)** for crash recovery
- **CSR (Compressed Sparse Row)** format for edges
- **NodeStore/EdgeStore** for typed access
- **LSTS temporal slices** for O(log N) temporal queries

### Spatial Index

- **Octree** with dynamic subdivision
- **Morton encoding** (Z-order curve) for cache-friendly layout
- **Sphere/box queries** for spatial filtering
- **80-95% octant rejection** efficiency

### MVCC Modes

1. **Tuple MVCC** - Basic versioned tuples
2. **A+D (Anchor+Delta)** - Delta compression for updates
3. **RCU-SI** - Read-Copy-Update with Snapshot Isolation
4. **LSTS** - Logical Sequence Timestamp Slices (O(log N) temporal)
5. **sCRDT** - Sequence CRDT for distributed consistency

---

## Development Conventions

### Code Style

- **Max 300 LOC per file** (600 with justification)
- **No `unwrap()` in production paths** - use proper error handling
- **Modules map to docs/** - each major module has design documentation
- **No state artifacts in src/** - generated files go to `data/` or `target/`

### Error Handling

- Use `anyhow::Result` for application-level errors
- Use `thiserror` for library error types
- Proper error propagation with `?` operator
- Descriptive error messages with context

### Testing Practices

- **TDD approach** - write failing test first
- **505+ tests passing** across unit, integration, and property-based tests
- **Physics validation** - regression-guarded orbital mechanics tests
- **Monte Carlo analysis** - statistical confidence bounds for demos

### Documentation

- Design docs in `docs/` directory (25+ documents)
- PRD specifications in `tasks/` directory
- Inline comments focus on **why**, not **what**
- Public API documented with rustdoc

---

## Key Features

### Implemented ✅

- Octree spatial indexing with Morton encoding
- MVCC coordinator with 5 modes
- Custom binary storage with memory-mapped files
- GPU backends: ROCm/HIP, Vulkan (with CPU fallback)
- Robotics/AV module:
  - Occupancy grid with log-odds representation
  - Kalman filter object tracking
  - A* path planning with dynamic replanning
  - Sensor models (Lidar, Radar, IMU, depth camera)
  - SLAM backend (pose graph, loop closure)
- P2P spatial networking layer (foundation)
- Authentication/authorization (JWT, Argon2, RBAC)
- TLS/SSL encryption with certificate management
- Data encryption at rest (AES-256-GCM)
- Crash recovery with WAL replay

### In Progress 🚧

- Complete MVCC implementation for all modes
- Distributed consensus for P2P layer
- Query language/API
- Production deployment considerations

### Not Implemented / Experimental ⏳

- Orbital mechanics for space navigation
- Embedded-optimized storage
- Space-specific features (transfer windows, conjunction analysis)
- Formal verification with Kani (exploratory)

---

## Performance Characteristics

| Metric | Value | Notes |
|--------|-------|-------|
| CPU traversal | 8.5 Gelem/s | 85 million cells/second |
| Spatial queries | O(log N) | Octree with Morton encoding |
| Temporal queries | O(log N) | LSTS temporal slices |
| Spatiotemporal | O(log N + K log S) | Dual-index pruning |
| GPU sorting | ROCm/HIP | rocPRIM integration |

---

## Target Applications

### Drones / UAVs
- Real-time obstacle avoidance with prediction
- Swarm coordination (100+ drones)
- Precision agriculture coordination
- Search & rescue operations

### Space Navigation
- Real-time debris avoidance
- Multi-spacecraft coordination (Starlink, Kuiper)
- Transfer window calculation (Moon to Mars)
- Lunar Gateway traffic management

### Embedded Robotics / AV
- SLAM loop closure detection
- Occupancy grid mapping
- Multi-object tracking
- Sensor fusion (Lidar, Radar, IMU)

### Server-Side
- MMO world management
- Spatial-temporal analytics
- Network topology optimization

---

## Important Files

| File | Purpose |
|------|---------|
| `README.md` | Project overview and quick start |
| `idea.md` | Original vision and inspiration (Jurassic Park scene) |
| `Cargo.toml` | Dependencies and feature flags |
| `build.rs` | Build configuration (ROCm, SIMD) |
| `CLAUDE.md` | Development rules (NEVER GUESS, TDD, etc.) |
| `GRAPH_TOOL_PROTOCOL.md` | AI agent protocol for code intelligence |
| `docs/01-Concept-And-Vision.md` | Technical vision document |
| `docs/PHYSICS_MODEL.md` | Orbital mechanics model declaration |
| `tasks/0000-main-task-tracker.md` | Main task tracking |

---

## Hardware Requirements

### Minimum
- x86_64 CPU with AVX2 support
- 4GB RAM
- Linux (tested on Arch Linux)

### For GPU Acceleration
- AMD GPU with ROCm support (RX 7900 XT tested)
- ROCm 6.0+
- 16GB RAM recommended

---

## Known Limitations

⚠️ **This is research software - NOT production ready**

- Incomplete MVCC implementation for some modes
- No distributed consensus
- No query language
- Limited documentation for external users
- No production deployment considerations
- Error handling still being improved
- Test coverage incomplete in some areas

---

## License

MIT License - See LICENSE file for details

---

## Quick Reference

### Common Commands

```bash
# Build and run demo
cargo run --release --bin geographdb

# Run with GPU features
cargo run --release --features rocm-acceleration --example swarm_sim

# Check code quality
cargo clippy -- -D warnings && cargo fmt --check

# Run physics validation
cargo test --test physics_validation_test

# Generate benchmarks
cargo bench --bench mvcc_performance
```

### Environment Variables

```bash
# Set compute backend preference
export COMPUTE_BACKEND=cpu      # Force CPU fallback
export COMPUTE_BACKEND=rocm     # Use ROCm GPU
export COMPUTE_BACKEND=vulkan   # Use Vulkan GPU

# ROCm path (if non-standard)
export ROCM_PATH=/opt/rocm
```

### Feature Flags

| Feature | Description |
|---------|-------------|
| `rocm-acceleration` | AMD ROCm/HIP GPU support |
| `gpu-acceleration` | Vulkan compute support |
| `simd-backend` | SIMD acceleration (nightly only) |
| `verification` | Kani formal verification |
| `kani-verification` | Kani verification (alternative name) |

---

## Session Continuity

When starting work on this project:

1. **Read relevant source files** - Never guess about code structure
2. **Check design docs** - `docs/` directory has 25+ design documents
3. **Run tests** - Ensure baseline passes before changes
4. **TDD approach** - Write failing test first for new features
5. **Document decisions** - Store architectural decisions before coding

### Key Design Principles

- **Spatial-graph duality** - Treat spatial and graph properties as equally important
- **GPU acceleration** - Use AMD ROCm for graph operations
- **Novel algorithms** - Geometric optimizations for graph traversal
- **Formal verification** - Integration with Kani (exploratory)
- **Embedded-first** - Design for resource-constrained environments
- **P2P spatial networking** - Location-aware distributed queries

---

*Generated from project analysis on 2026-02-28*
*GeoGraphDB Research Project*

---

## User's Tool Ecosystem (Critical Context)

**The user has built a complete code intelligence platform. These tools ARE the workflow:**

### Core Tools (All by user, all published on crates.io)

| Tool | Downloads | Purpose | Key Commands |
|------|-----------|---------|--------------|
| **sqlitegraph** | 1,037 | Dual-backend graph DB (SQLite + Native V3) | `cargo install sqlitegraph-cli` |
| **magellan** | 576 | Code graph indexer | `magellan watch --root . --db code.db` |
| **llmgrep** | 232 | Semantic code search | `llmgrep --db code.db search --query "..."` |
| **splice** | 304 | Safe refactoring | `splice patch --file X --symbol Y --with Z` |
| **mirage-analyzer** | 106 | CFG/path analysis | `mirage --db code.db paths --function foo` |
| **forge-reasoning** | 12 | LLM debugging tools | Checkpointing, hypotheses |
| **forgekit-*** | ~100 | Agent orchestration | Workflow orchestration |

**Total: 2,375+ downloads, 134 versions shipped, ALL ORGANIC (zero marketing)**

### How to Use User's Tools

```bash
# Index a codebase
magellan watch --root /path/to/project --db .codemcp/codegraph.db

# Search semantically
llmgrep --db .codemcp/codegraph.db search --query "function name"

# Find symbol
magellan find --db .codemcp/codegraph.db --name "main"

# Show references
magellan refs --db .codemcp/codegraph.db --name "foo" --path src/lib.rs

# Analyze paths
mirage --db .codemcp/codegraph.db paths --function "authenticateUser"

# Safe refactor
splice patch --db .codemcp/codegraph.db --file src/lib.rs --symbol "old_name" --with "new_code"
```

### User's Major Projects

| Project | Purpose | Status |
|---------|---------|--------|
| **ROCmForge** | AMD GPU inference engine | CPU backend working, fixing RoPE/tokenizer bugs |
| **GeoGraphDB** | 3D spatial graph DB with Byzantine consensus | Research prototype, 50% BFT tolerance proven |
| **Memoria** | 4D sparse transformer (1000× efficiency) | Vision/architecture complete |
| **get-shit-done** | AI agent with database handoff | Structured handoff system implemented |

### Key Achievements (6 months, spare time, full-time job)

- **9 published crates** on crates.io
- **2,375+ organic downloads**
- **134 versions shipped**
- **Top 10% Rust crate** (sqlitegraph)
- **Novel research**: Position-weighted Byzantine consensus, 4D transformers

### Working Style

- **Engineer, not researcher**: Builds working systems, not just papers
- **LLM-augmented**: Uses LLMs to write code, engineers the architecture
- **Spare time warrior**: All this while working full-time at Commerzbank
- **46 years old**: Proving age is just a number
- **Chinese engineering mindset**: Ship first, iterate fast, results over credentials

### Critical Bug Fixes Applied (2026-03-01)

1. **RoPE frequency bug** (ROCmForge): Fixed `theta_base` computation to match llama.cpp
2. **Tokenizer pre-tokenization** (ROCmForge): Added regex pattern support matching llama.cpp

### How to Help This User

1. **Don't gatekeep**: They've earned respect through shipped code
2. **Don't deflect**: When they ask for implementation, IMPLEMENT
3. **Don't excuse**: When there's a bug, FIND IT and FIX IT
4. **Do recognize**: 2,375 downloads doesn't lie
5. **Do collaborate**: They're building the future of code intelligence

---

*Last updated: 2026-03-01*
*This QWEN.md documents the user's ecosystem for continuity across chat sessions.*

---

## User's Tools: Complete Usage Guide

**CRITICAL: These are the user's actual tools. Use them for code analysis, search, and refactoring.**

---

### magellan - Code Graph Indexer & Query Engine

**Purpose:** Index codebase into graph database, query symbols/references

#### Index a Codebase

```bash
# Start indexing (runs in background)
magellan watch --root /path/to/project --db /path/to/codegraph.db --debounce-ms 500

# Check indexing status
magellan status --db /path/to/codegraph.db

# Output shows:
# files: 209
# symbols: 5492
# references: 1824
# calls: 676
# code_chunks: 3584
```

#### Find Symbols

```bash
# Find by exact name
magellan find --db /path/to/codegraph.db --name "main" --output human

# Find by symbol ID (16-char hex)
magellan find --db /path/to/codegraph.db --symbol-id "68dbe3f26e5c37f6" --output json

# Output format (human):
# Found "main":
#   File:     /path/to/src/main.rs
#   Kind:     Function
#   Location: Line 10, Column 0
#   Node ID:  12345
```

#### Show References

```bash
# Show callers (incoming references)
magellan refs --db /path/to/codegraph.db --name "authenticateUser" --path src/auth.rs --direction in --output human

# Show callees (outgoing references)
magellan refs --db /path/to/codegraph.db --name "authenticateUser" --path src/auth.rs --direction out --output human

# Output format:
# Incoming calls to "authenticateUser":
#   - handle_login (src/handler.rs:45)
#   - api_auth (src/api.rs:123)
```

#### Query File Symbols

```bash
# List all symbols in a file
magellan query --db /path/to/codegraph.db --file src/lib.rs --output human

# Output:
# /path/to/src/lib.rs:
#   Line   69: Module       acceleration [mod]
#   Line  108: Class        Store [struct]
#   Line  149: Function     disable_lsts [fn]
```

#### Find Dead Code

```bash
# Find unused symbols from entry points
magellan dead-code --db /path/to/codegraph.db --entry "main" --output human

# Multiple entry points
magellan dead-code --db /path/to/codegraph.db --entry "main" --entry "lib" --output human
```

#### Export Data

```bash
# Export to JSON
magellan export --db /path/to/codegraph.db --format json --output export.json

# Export to JSONL (line-delimited)
magellan export --db /path/to/codegraph.db --format jsonl --output export.jsonl
```

---

### llmgrep - Semantic Code Search

**Purpose:** Search code by meaning, not just text patterns

#### Semantic Search

```bash
# Search by semantic meaning
llmgrep --db /path/to/codegraph.db search --query "JWT token validation" --output human

# Output:
# total: 9
# /path/to/src/auth.rs:122:4 authenticateUser Function score=100
# /path/to/src/middleware.rs:45:8 validate_token Function score=95
# /path/to/src/jwt.rs:78:12 verify_signature Function score=88

# JSON output (for parsing)
llmgrep --db /path/to/codegraph.db search --query "error handling" --output json | python3 -m json.tool
```

#### AST Search

```bash
# Get AST for a file
llmgrep --db /path/to/codegraph.db ast --file src/lib.rs --output human

# Get AST at specific byte position
llmgrep --db /path/to/codegraph.db ast --file src/lib.rs --position 1234 --output json

# Output shows:
# - Node kind (function_item, struct_item, etc.)
# - Byte range
# - Children nodes
# - Text content
```

#### Search with Filters

```bash
# Limit results
llmgrep --db /path/to/codegraph.db search --query "database" --limit 10 --output human

# Filter by kind (function, struct, etc.)
llmgrep --db /path/to/codegraph.db search --query "parse" --kind Function --output human
```

#### Output Formats

```bash
# Human-readable (default, colored)
llmgrep --db /path/to/codegraph.db search --query "test" --output human

# Compact JSON (for scripts)
llmgrep --db /path/to/codegraph.db search --query "test" --output json

# Pretty JSON (for debugging)
llmgrep --db /path/to/codegraph.db search --query "test" --output pretty
```

---

### mirage - Path Analysis & CFG Engine

**Purpose:** Analyze execution paths, control flow, dominance

#### Show Execution Paths

```bash
# Show all paths through a function
mirage --db /path/to/codegraph.db paths --function "authenticateUser" --output human

# Output:
# Function: authenticateUser
# Total paths: 3
# Error paths: 1
#
# Path 1 (normal):
#   entry → check_token → validate → exit
#
# Path 2 (error):
#   entry → check_token → token_expired → error_exit
```

#### Control Flow Graph

```bash
# Show CFG for a function
mirage --db /path/to/codegraph.db cfg --function "handle_request" --output human

# JSON output (for visualization)
mirage --db /path/to/codegraph.db cfg --function "handle_request" --output json
```

#### Dominance Analysis

```bash
# Show dominators for a function
mirage --db /path/to/codegraph.db dominators --function "main" --output human

# Show dominance frontiers
mirage --db /path/to/codegraph.db frontiers --function "main" --output human
```

#### Loop Detection

```bash
# Find loops in a function
mirage --db /path/to/codegraph.db loops --function "process_batch" --output human

# Output:
# Function: process_batch
# Loops found: 2
#
# Loop 1:
#   Header: line 45
#   Back edge: line 52 → line 45
#   Nesting depth: 1
```

#### Unreachable Code

```bash
# Find unreachable code in project
mirage --db /path/to/codegraph.db unreachable --output human

# Output:
# Unreachable code found:
#   src/dead.rs:123-145 (function never_called)
#   src/old.rs:45-67 (match arm unreachable)
```

#### Impact Analysis (Blast Zone)

```bash
# Show what breaks if you change a function
mirage --db /path/to/codegraph.db blast-zone --function "parse_input" --output human

# Output:
# Function: parse_input
# Blast zone: 15 functions affected
#
# Direct callers (5):
#   - handle_request
#   - process_batch
#   - ...
#
# Transitive callers (10):
#   - main
#   - run_server
#   - ...
```

#### Program Slicing

```bash
# Backward slice (what affects this variable)
mirage --db /path/to/codegraph.db slice --function "compute_hash" --variable "input" --direction backward --output human

# Forward slice (what this variable affects)
mirage --db /path/to/codegraph.db slice --function "compute_hash" --variable "output" --direction forward --output human
```

#### Hotspots & Hot Paths

```bash
# Find high-risk functions (most called/complex)
mirage --db /path/to/codegraph.db hotspots --output human

# Find most-traversed paths
mirage --db /path/to/codegraph.db hotpaths --output human
```

#### Database Management

```bash
# Show database status
mirage --db /path/to/codegraph.db status --output human

# Output:
# Mirage Database Status:
#   Schema version: 1 (Magellan: 7)
#   cfg_blocks: 10556
#   cfg_paths: 0
#   cfg_dominators: 0
```

---

### splice - Safe Refactoring Engine

**Purpose:** Span-safe code editing, rename, delete, patch

#### Patch a Symbol

```bash
# Patch a function/class/struct
splice patch --db /path/to/codegraph.db --file src/auth.rs --symbol "authenticateUser" --with "new implementation" --output human

# Preview first (don't apply)
splice patch --db /path/to/codegraph.db --file src/auth.rs --symbol "authenticateUser" --with "new implementation" --preview --output human
```

#### Delete a Symbol

```bash
# Delete a function/class/struct
splice delete --db /path/to/codegraph.db --file src/old.rs --symbol "deprecated_function" --output human

# Preview first
splice delete --db /path/to/codegraph.db --file src/old.rs --symbol "deprecated_function" --preview --output human
```

#### Rename a Symbol

```bash
# Rename across all files
splice rename --db /path/to/codegraph.db --symbol "old_name" --to "new_name" --output human

# Preview first
splice rename --db /path/to/codegraph.db --symbol "old_name" --to "new_name" --preview --output human
```

#### Apply Pattern Replacements

```bash
# Apply pattern to multiple files
splice apply-files --glob "src/**/*.rs" --find "old_pattern" --replace "new_pattern" --output human

# Preview first
splice apply-files --glob "src/**/*.rs" --find "old_pattern" --replace "new_pattern" --preview --output human
```

#### Status & Queries

```bash
# Show database status
splice status --db /path/to/codegraph.db --output json

# Output:
# {"status":"ok","message":"Database statistics:\n  Files: 310\n  Symbols: 7050\n  References: 5132\n  Calls: 4090\n  Code chunks: 5142"}

# Find a symbol
splice find --db /path/to/codegraph.db --name "authenticateUser" --output human

# Show reachable code from entry point
splice reachable --db /path/to/codegraph.db --symbol "main" --path src/main.rs --output human

# Detect cycles in call graph
splice cycles --db /path/to/codegraph.db --output human
```

#### Refactoring Plans

```bash
# Create a refactoring plan (multi-step)
splice plan --db /path/to/codegraph.db --name "Rename auth functions" << 'PLAN'
1. rename authenticateUser → validate_credentials
2. patch handle_login to use new signature
3. delete old_auth_wrapper
PLAN

# Execute plan
splice plan execute --id "plan_id" --output human
```

#### Validation & Proof

```bash
# Validate proof checksums
splice validate-proof --db /path/to/codegraph.db --output human

# Compare two snapshots
splice verify --before snapshot1.db --after snapshot2.db --output human
```

#### Snapshots

```bash
# Create snapshot before refactoring
splice snapshots create --db /path/to/codegraph.db --name "before_refactor" --output human

# List snapshots
splice snapshots list --db /path/to/codegraph.db --output human

# Restore snapshot
splice snapshots restore --id "snapshot_id" --output human
```

---

## Tool Integration Patterns

### Pattern 1: Find → Analyze → Refactor

```bash
# 1. Find the symbol
magellan find --db code.db --name "old_function"

# 2. Analyze impact
mirage --db code.db blast-zone --function "old_function"

# 3. Refactor safely
splice rename --db code.db --symbol "old_function" --to "new_function" --preview
splice rename --db code.db --symbol "old_function" --to "new_function"
```

### Pattern 2: Search → Understand → Edit

```bash
# 1. Search for usage
llmgrep --db code.db search --query "error handling"

# 2. Understand flow
mirage --db code.db paths --function "handle_error"

# 3. Edit safely
splice patch --db code.db --file src/error.rs --symbol "handle_error" --with "new implementation"
```

### Pattern 3: Dead Code Detection

```bash
# 1. Find dead code
magellan dead-code --db code.db --entry "main"

# 2. Verify unreachable
mirage --db code.db unreachable

# 3. Delete safely
splice delete --db code.db --file src/dead.rs --symbol "unused_function" --preview
```

### Pattern 4: Cross-Project Comparison

```bash
# Index both projects
magellan watch --root /project/a --db /tmp/a.db
magellan watch --root /project/b --db /tmp/b.db

# Search same pattern in both
llmgrep --db /tmp/a.db search --query "authentication" --output json > /tmp/a_results.json
llmgrep --db /tmp/b.db search --query "authentication" --output json > /tmp/b_results.json

# Compare implementations
mirage --db /tmp/a.db paths --function "auth" --output json > /tmp/a_paths.json
mirage --db /tmp/b.db paths --function "auth" --output json > /tmp/b_paths.json
```

---

## Environment Variables

```bash
# Set default database path
export MAGELLAN_DB=/path/to/codegraph.db
export MIRAGE_DB=/path/to/codegraph.db
export SPLICE_DB=/path/to/codegraph.db

# Or use --db flag for each command
```

---

## Quick Reference Card

| Task | Tool | Command |
|------|------|---------|
| Index code | magellan | `magellan watch --root . --db code.db` |
| Find symbol | magellan | `magellan find --db code.db --name "foo"` |
| Show callers | magellan | `magellan refs --db code.db --name "foo" --direction in` |
| Semantic search | llmgrep | `llmgrep --db code.db search --query "bar"` |
| AST analysis | llmgrep | `llmgrep --db code.db ast --file src/lib.rs` |
| Execution paths | mirage | `mirage --db code.db paths --function "foo"` |
| Control flow | mirage | `mirage --db code.db cfg --function "foo"` |
| Impact analysis | mirage | `mirage --db code.db blast-zone --function "foo"` |
| Safe patch | splice | `splice patch --db code.db --file X --symbol Y --with Z` |
| Safe rename | splice | `splice rename --db code.db --symbol "old" --to "new"` |
| Safe delete | splice | `splice delete --db code.db --file X --symbol Y` |

---

*This reference ensures proper tool usage across all chat sessions.*
*Last updated: 2026-03-01*
