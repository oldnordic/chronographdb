# Changelog

All notable changes to this internal crate.

## [0.1.0] - 2026-03-11

### Added

- Extracted spatial substrate from GeoMetriDB into private internal crate
- Chunk-based 3D spatial partitioning (`ChunkId`, `ChunkIndex`)
- Cache-efficient physical layout (`ChunkPhysicalLayout`)
- Node-data colocation for hot-path access (`ChunkNodeData`, `NodeHotData`)
- Minimal `NodePoint` structure for spatial indexing
- Workspace integration with `publish = false`

### Performance

- Post-optimization reopen timings:
  - 10K nodes: 0.83 ms (was 16 ms pre-optimization)
  - 100K nodes: 7.7 ms (was 1.6 s pre-optimization)
  - Complexity: O(n²) → O(n)
- Chunk-local operations: <100 ns P95
- Neighborhood queries: <40 µs P99 @ 1M nodes

### Documentation

- `README.md` — Overview and usage
- `docs/API.md` — Public API surface
- `docs/ARCHITECTURE.md` — Design documentation
- `docs/INVARIANTS.md` — Behavioral guarantees
- `docs/BENCHMARKS.md` — Performance data
- `MANUAL.md` — Practical usage guide

### Security/Boundary

- Marked `publish = false` to prevent accidental publication
- Documented as internal-use-only

---

**Note**: This changelog covers the extracted crate only. For the full GeoMetriDB
history, see the parent project.
