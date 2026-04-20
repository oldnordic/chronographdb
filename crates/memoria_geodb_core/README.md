# memoria_geodb_core

**PRIVATE INTERNAL CRATE — NOT FOR PUBLIC RELEASE**

Internal database substrate for Memoria. Provides persistence, reopen, and retrieval capabilities over GeoMetriDB storage.

## Status

- `publish = false` — internal use only
- Path dependency only — not on crates.io
- Intended consumer: Memoria and related internal projects

## What This Crate Provides

This crate wraps `geographdb_prototype` with a focused Memoria-facing API:

| Capability | Source | Notes |
|------------|--------|-------|
| Database create/open/reopen | `MemoriaDb` | Thin wrapper over `geographdb_prototype::build_store` |
| Node/edge counts | `MemoriaDb::node_count/edge_count` | Delegates to underlying `Store` |
| Spatial chunking | Re-exported from `geographdb_prototype::spatial` | `ChunkIndex`, `ChunkId`, `ChunkConfig` |
| Physical layout | Re-exported from `geographdb_prototype::spatial` | `ChunkPhysicalLayout` |
| Node data colocation | Re-exported from `geographdb_prototype::spatial` | `ChunkNodeData`, `NodeHotData` |
| MVCC primitives | Re-exported from `geographdb_prototype::concurrency` | `Epoch`, `EpochManager` |
| Storage access | Re-exported module `storage` | Full `geographdb_prototype::storage` API |

## What This Crate Deliberately Does NOT Provide

- **Not** a forked storage engine — single source of truth remains in `geographdb_prototype`
- **Not** a public API — breaking changes expected without notice
- **Not** production-hardened for external use — internal testing only
- **Not** a replacement for `geographdb_prototype` — thin wrapper only

## Relationship to `memoria_spatial_core`

| Crate | Purpose | Persistence | Status |
|-------|---------|-------------|--------|
| `memoria_geodb_core` (this crate) | Full DB substrate for Memoria | ✅ Yes | **Active** |
| `memoria_spatial_core` | RAM-only spatial helpers | ❌ No | Deprecated |

`memoria_spatial_core` was the first extraction attempt but lacked persistence and reopen capabilities. This crate is the corrected approach.

## Usage

Add as a path dependency in your `Cargo.toml`:

```toml
[dependencies]
memoria_geodb_core = { path = "../path/to/crates/memoria_geodb_core" }
```

Basic usage:

```rust
use memoria_geodb_core::{MemoriaDb, OpenMode, ChunkConfig};

// Create new database
let db = MemoriaDb::create("/path/to/db")?;

// Or open existing
let db = MemoriaDb::open("/path/to/db", OpenMode::OpenExisting)?;

// Build spatial chunk index
let chunk_index = db.build_chunk_index(ChunkConfig::default());
```

## Documentation

- [`MANUAL.md`](MANUAL.md) — Practical usage guide for Memoria integration
- [`docs/API.md`](docs/API.md) — Exact public API surface
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — Data flow and design
- [`docs/INVARIANTS.md`](docs/INVARIANTS.md) — Engineering invariants (read carefully)
- [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md) — Measured performance evidence
- [`CHANGELOG.md`](CHANGELOG.md) — Change history

## License

Private / Internal Use Only
