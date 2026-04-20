# Memoria Spatial Core

**⚠️ DEPRECATED — Use `memoria_geodb_core` instead**

**Private Internal Crate — Not for Public Release**

Spatial locality substrate extracted from GeoMetriDB for Memoria internal use only.

## Status

This crate provides **RAM-only spatial helpers** (chunking, layout) but lacks:
- ❌ Persistence (cannot save/reopen database)
- ❌ Storage safety (no WAL, no crash recovery)
- ❌ MVCC-based retrieval

For Memoria's actual DB substrate needs, use **`memoria_geodb_core`** which provides:
- ✅ Persistence and reopen
- ✅ Storage safety (WAL + recovery)
- ✅ MVCC-based retrieval
- ✅ All spatial functionality via re-export

## Purpose

Provides 3D spatial chunking and locality-aware data structures:

- **Chunking**: Minecraft-style 3D spatial partitioning
- **Physical Layout**: Cache-efficient chunk-local node access
- **Node Data Colocation**: Hot-path node data in contiguous memory

## Privacy

This crate is marked `publish = false` in `Cargo.toml`. It is intended solely for
internal Memoria development. Do not redistribute or publish to crates.io.

## Usage

Add to your `Cargo.toml`:

```toml
[dependencies]
memoria_spatial_core = { path = "../path/to/crates/memoria_spatial_core" }
```

## Documentation

- [`docs/API.md`](docs/API.md) — Public API surface
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — Design and data flow
- [`docs/INVARIANTS.md`](docs/INVARIANTS.md) — Critical behavioral guarantees
- [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md) — Performance characteristics
- [`MANUAL.md`](MANUAL.md) — Practical usage manual
- [`CHANGELOG.md`](CHANGELOG.md) — Change history

## Building

```bash
cargo check -p memoria_spatial_core
cargo test -p memoria_spatial_core
```

## Origin

Extracted from GeoMetriDB (geometric_db_concept) to provide Memoria with a
stable, minimal spatial substrate without dragging in the full database
implementation.

## License

Private / Internal Use Only
