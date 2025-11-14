# ChronographDB - Experimental 3D Graph Database

**Status: Research Prototype / Early Development**

ChronographDB is an experimental graph database written in Rust that explores the integration of 3D spatial properties with graph connectivity. This is a solo research project investigating novel algorithms and architectural patterns.

## Project Status

This is **NOT production-ready software**. It is a research prototype exploring ideas around:
- Spatial-graph algorithms that leverage geometric properties
- GPU acceleration for graph operations (experimental)
- MVCC concurrency patterns for graph databases
- Formal verification approaches for database systems

### What Works
- Basic graph storage with memory-mapped files
- Octree-based 3D spatial indexing
- Simple pathfinding algorithms (A*, BFS variants)
- Basic MVCC infrastructure

### What's In Progress
- GPU acceleration exploration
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

# Run demo
cargo run --release --bin geographdb
```

## Architecture Overview

The database uses a layered architecture:
- **Storage Layer**: Memory-mapped files with WAL (Write-Ahead Logging)
- **Spatial Index**: Octree for 3D spatial queries
- **Graph Storage**: CSR (Compressed Sparse Row) format for edges
- **Concurrency**: Epoch-based MVCC (partially implemented)

## Hardware Requirements

### Minimum
- x86_64 CPU with AVX2 support
- 4GB RAM
- Linux (tested on Arch Linux)

## Development

This is a solo research project. Contributions are not currently being accepted as the architecture is still in flux and the codebase is experimental.

### Building

```bash
# Standard build
cargo build

# Run clippy
cargo clippy -- -D warnings

# Run tests
cargo test
```

## Research Goals

This project explores:
1. **Spatial-Graph Duality**: Treating spatial and graph properties as equally important
2. **GPU Acceleration**: Exploring GPU use for graph operations
3. **Novel Algorithms**: Geometric optimizations for graph traversal
4. **Formal Verification**: Integration with verification tools (exploratory)

## License

MIT License - See LICENSE file for details

## Disclaimer

This is experimental research software. Do not use in production. No warranties or support provided.

---

**Note**: This README reflects the actual state of the project as of November 2025. Previous documentation may have been overly optimistic about implementation status.
