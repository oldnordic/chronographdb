# Gemini Code Assistant Context: GeoGraphDB Prototype

This document provides the necessary context for an AI assistant to understand and contribute to the GeoGraphDB project.

## 1. Project Overview

**Project Name:** GeoGraphDB

**Core Concept:** GeoGraphDB is a Rust-based research prototype for a novel **"3D-Native Graph Database."** The fundamental idea is to treat graph data not as abstract nodes and edges in a 1D list, but as physical particles in a 3D coordinate space. This makes **spatial proximity a first-class citizen** of the database engine.

**Key Analogy:** Think **Minecraft (voxel space) + Neo4j (graph relationships) + Milvus (vector search)**.

**Core Technologies:**
*   **Language:** Rust
*   **Storage:** Memory-mapped files (`memmap2`) for high-performance I/O. The architecture includes a Write-Ahead Log (WAL) and is designed for Multi-Version Concurrency Control (MVCC).
*   **Spatial Indexing:** An Octree (`spatial/octree.rs`) is used for efficient 3D spatial queries (k-NN, radius search). The `rstar` crate was also used previously.
*   **Geometric Types:** The `glam` crate is used for 3D vector types (`Vec3`).
*   **Concurrency:** `crossbeam` and `parking_lot` are used for building concurrent data structures and synchronization.
*   **Verification:** The project has a strong emphasis on correctness, with plans to use:
    *   **Kani (`kani-verifier`):** For formal verification and model-checking of the Rust implementation.
    *   **Unit & Integration Tests:** Standard Rust tests are used to validate functionality.

## 2. Building and Running

The project is a standard Rust crate.

**Primary Commands:**
*   **Build:** `cargo build --release`
*   **Run Benchmark:** `cargo run --release` (This executes the main function in `src/lib.rs`, which runs a series of benchmarks for the core algorithms).
*   **Run Tests:** `cargo test`
*   **Check Code:** `cargo check`

**Environment Variables:**
*   `GEODB_BASE_PATH`: Overrides the default directory (`./data`) for storing database files. This is useful for isolating test runs.
*   `GEODB_RESET=1`: If set, the database directory will be deleted and recreated on startup. This is critical for ensuring clean test runs.

## 3. Development Conventions & Architecture

**Code Style:** The code follows standard Rust idioms with a focus on performance, memory efficiency, and safety. This includes the use of `unsafe` for memory-mapping, careful management of file handles, and a focus on low-level data layout.

**Architecture:**
*   **Layered Design:** The project is structured into several modules:
    *   `storage/`: Handles the low-level persistence layer, including memory-mapped node/edge stores and the WAL.
    *   `spatial/`: Contains spatial indexing structures like the Octree.
    *   `geometric/`: Provides geometric primitives and calculations.
    *   `concurrency/`: Implements MVCC and other concurrency primitives.
    *   `lib.rs`: The main library file that integrates the components and contains implementations of the core GeoGraphDB algorithms.
*   **Core Algorithms:** The prototype implements and benchmarks several novel, spatially-aware algorithms:
    *   **G3-A***: Multi-objective A* pathfinding.
    *   **VFBFS**: Voxel-Frontier BFS using Morton ordering for cache-friendly traversal.
    *   **OAKN**: Octree-Accelerated k-Hop Neighborhood search.
    *   **k-NN**: k-Nearest Neighbor search.
    *   **SSRS-3D**: Spatial Submodular Representative Set selection.
*   **Verification Focus:** The presence of `kani-verifier` and extensive documentation in the `research/` folder on formal verification indicates a strong desire for provably correct code. Contributions should maintain this high standard of quality.

## 4. Project Structure

```
/
├── Cargo.toml       # Project manifest, dependencies
├── GEMINI.md        # This file
├── src/
│   ├── lib.rs       # Main entry point, algorithm implementations, benchmarks
│   ├── storage/     # Memory-mapped file storage, WAL, MVCC
│   ├── spatial/     # Octree and other spatial structures
│   ├── geometric/   # Geometric calculations
│   └── concurrency/ # Concurrency control
├── data/            # Default directory for database files
├── docs/            # High-level documentation (vision, architecture)
└── research/        # Deep-dive research on Rust, performance, verification
```
