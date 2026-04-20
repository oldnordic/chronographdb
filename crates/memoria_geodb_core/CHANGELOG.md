# Changelog

All notable changes to `memoria_geodb_core`.

## [Unreleased]

### Added
- Initial extraction of `memoria_geodb_core` as corrected Memoria DB substrate
- `MemoriaDb` handle providing create/open/reopen API
- `OpenMode` enum with `CreateNew`, `OpenExisting`, `OpenOrCreate` variants
- Thin-wrapper design over `geographdb_prototype`
- Re-export of all spatial types: `ChunkId`, `ChunkIndex`, `ChunkConfig`, `ChunkPhysicalLayout`, `ChunkNodeData`, `NodeHotData`
- Re-export of concurrency types: `Epoch`, `EpochManager`, `TransactionBuilder`, `ReadSnapshot`
- Re-export of storage types: `NodePoint`, `NodeRec`, `EdgeRec`, `StorageManager`
- `MemoriaDb::build_chunk_index()` — O(n) chunk index construction
- `MemoriaDb::build_physical_layout()` — cache-efficient layout generation
- `MemoriaDb::build_node_data()` — hot-data colocation construction
- Documentation: README, MANUAL, API, ARCHITECTURE, INVARIANTS, BENCHMARKS

### Design Decisions
- **Thin wrapper, not fork**: Single source of truth remains in `geographdb_prototype`
- **Re-export pattern**: Types delegated to underlying crate rather than copied
- **Private/internal only**: `publish = false` in Cargo.toml
- **Path dependency only**: No crates.io publication planned

### Performance Characteristics Established
- Reopen: 0.83ms @ 10K nodes, 7.7ms @ 100K nodes (O(n))
- Chunk index build: 0.84ms @ 10K nodes, 7.6ms @ 100K nodes
- Node data build: 0.17ms @ 10K nodes, 1.6ms @ 100K nodes

### Known Issues
- `MemoriaDb::sync()` is a no-op (underlying Store doesn't expose sync directly)
- `MemoriaDb::checkpoint()` is a no-op
- `get_all_node_points()` returns empty (Store iteration not exposed)
- Bootstrap data: 648 nodes created by `build_store()` on new databases

---

## Background: Why This Crate Exists

### Problem with `memoria_spatial_core`

An earlier extraction attempt created `crates/memoria_spatial_core/` which provided:
- Chunking logic
- Physical layout
- Node data colocation

**But critically lacked:**
- Persistence (cannot save to disk)
- Reopen capability (cannot reload from disk)
- WAL/crash recovery
- MVCC-based retrieval

This made it unsuitable as Memoria's actual DB substrate.

### Solution: `memoria_geodb_core`

This crate is the corrected approach:
- Wraps the full `geographdb_prototype` storage engine
- Provides persistence and reopen
- Retains spatial chunking as derived structures
- Is the actual DB substrate Memoria should use

### Status of `memoria_spatial_core`

Deprecated. Use `memoria_geodb_core` for all new work.

---

## Migration Notes

From `memoria_spatial_core` to `memoria_geodb_core`:

| Old (`memoria_spatial_core`) | New (`memoria_geodb_core`) |
|------------------------------|----------------------------|
| `ChunkIndex::from_nodes()` | `db.build_chunk_index()` |
| `ChunkPhysicalLayout::from_chunk_index()` | `db.build_physical_layout()` |
| `ChunkNodeData::from_nodes()` | `db.build_node_data()` |
| No persistence | `MemoriaDb::create/open()` |

---

*Changelog format based on [Keep a Changelog](https://keepachangelog.com/).*
*This crate is private/internal — no version tags published.*
