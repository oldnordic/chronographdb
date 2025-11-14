# ChronographDB - Experimental 3D Graph Database

**Status: Research Prototype / Early Development**

ChronographDB is an experimental graph database written in Rust that explores the integration of 3D spatial properties with graph connectivity. This is a solo research project investigating novel algorithms and architectural patterns.

## Project Status

This is **NOT production-ready software**. It is a research prototype exploring ideas around:
- Spatial-graph algorithms that leverage geometric properties
- GPU acceleration for graph operations (ROCm/HIP integration in progress)
- MVCC concurrency patterns for graph databases
- Formal verification approaches for database systems

### What Works
- Basic graph storage with memory-mapped files
- Octree-based 3D spatial indexing
- Simple pathfinding algorithms (A*, BFS variants)
- ROCm/HIP FFI bindings (CPU fallback available)
- Basic MVCC infrastructure

### What's In Progress
- GPU-accelerated sorting via rocPRIM
- Comprehensive test coverage
- Production-grade error handling
- Performance benchmarking

### What's Missing
- Complete MVCC implementation
- Distributed consensus
- Query language/API
- Documentation for users
- Production deployment considerations

## Quick Start

```bash
# Build the project
cargo build --release

# Run tests
cargo test

# Run with ROCm GPU acceleration (requires ROCm installed)
cargo build --release --features rocm-acceleration

# Run demo
cargo run --release --bin geographdb
```

## Architecture Overview

The database uses a layered architecture:
- **Storage Layer**: Memory-mapped files with WAL (Write-Ahead Logging)
- **Spatial Index**: Octree for 3D spatial queries
- **Graph Storage**: CSR (Compressed Sparse Row) format for edges
- **Concurrency**: Epoch-based MVCC (partially implemented)
- **Acceleration**: Optional GPU support via ROCm/HIP

## Hardware Requirements

### Minimum
- x86_64 CPU with AVX2 support
- 4GB RAM
- Linux (tested on Arch Linux)

### For GPU Acceleration
- AMD GPU with ROCm support (tested on RX 7900 XT)
- ROCm 6.0+
- 16GB RAM recommended

## Development

This is a solo research project. Contributions are not currently being accepted as the architecture is still in flux and the codebase is experimental.

### Building

```bash
# Standard build (CPU only)
cargo build

# With ROCm GPU acceleration
cargo build --features rocm-acceleration

# Run clippy
cargo clippy -- -D warnings

# Run tests
cargo test
```

## Research Goals

This project explores:
1. **Spatial-Graph Duality**: Treating spatial and graph properties as equally important
2. **GPU Acceleration**: Using AMD ROCm for graph operations
3. **Novel Algorithms**: Geometric optimizations for graph traversal
4. **Formal Verification**: Integration with Kani, Dafny, Lean (exploratory)

## License

MIT License - See LICENSE file for details

## Disclaimer

This is experimental research software. Do not use in production. No warranties or support provided.

---

**Note**: This README reflects the actual state of the project as of November 2025. Previous documentation may have been overly optimistic about implementation status.
