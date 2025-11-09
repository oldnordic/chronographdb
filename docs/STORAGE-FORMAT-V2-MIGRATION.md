# Storage Format V2 Migration Guide

**Date**: 2025-11-07
**Version**: V2 (WAL-MVCC Integration - Phase 1)
**Status**: Schema Change - Backward Incompatible

---

## Schema Changes

### NodeRec Structure
**V1 (56 bytes)** → **V2 (72 bytes)**

Added fields:
- `tx_id: u64` - Transaction ID that created this version (0 = system/bootstrap)
- `visibility: u8` - VERSION_UNCOMMITTED(0), VERSION_COMMITTED(1), VERSION_ABORTED(2)
- `_padding: [u8; 7]` - Alignment padding for Pod trait

### EdgeRec Structure
**V1 (32 bytes)** → **V2 (48 bytes)**

Added fields:
- `tx_id: u64` - Transaction ID that created this version (0 = system/bootstrap)
- `visibility: u8` - VERSION_UNCOMMITTED(0), VERSION_COMMITTED(1), VERSION_ABORTED(2)
- `_padding: [u8; 7]` - Alignment padding for Pod trait

---

## Migration Strategy

### For Development (Current Approach)
**Use database reset** when switching to V2 format:

```bash
# Clean existing data files
GEODB_RESET=1 cargo run

# Or manually
rm -rf data/*
rm -rf bench_data/*
```

### For Production (Future Implementation)
When production data exists, implement:

1. **Version Detection**: Check manifest format version
2. **Automatic Migration**: Read V1 records, write V2 with defaults
3. **Rollback Support**: Keep V1 backup during migration

**Default Values for Migrated Records**:
- `tx_id: 0` (system/bootstrap transaction)
- `visibility: 1` (VERSION_COMMITTED)
- `_padding: [0; 7]` (zero-initialized)

---

## Backward Compatibility

### Reading Old Format
**NOT SUPPORTED** - V1 (56-byte NodeRec) cannot be read as V2 (72-byte NodeRec) due to memory-mapped file fixed-size records.

### Writing New Format
All new code writes V2 format with transaction tracking fields.

### Detection
Check `std::mem::size_of::<NodeRec>()`:
- V1: 56 bytes
- V2: 72 bytes

---

## Code Impact

### Files Updated (22 locations across 9 files)
1. src/acceleration/ad_mvcc.rs
2. src/acceleration/rcu_si.rs
3. src/acceleration/scrdt_mvcc.rs
4. src/concurrency/snapshot.rs
5. src/concurrency/transaction_manager.rs
6. src/lib.rs
7. src/mvcc/coordinator.rs
8. src/storage/edge_store.rs
9. src/storage/manager.rs

All NodeRec/EdgeRec constructions now include:
```rust
tx_id: 0,           // System transaction
visibility: 1,       // VERSION_COMMITTED
_padding: [0; 7],   // Alignment
```

---

## Testing

### Format Validation Tests
Located in: `tests/storage_format_transaction_tracking.rs`

Run with:
```bash
cargo test --test storage_format_transaction_tracking
```

**Test Coverage**:
- ✅ NodeRec has tx_id and visibility fields
- ✅ NodeRec size is 72 bytes
- ✅ EdgeRec has tx_id and visibility fields
- ✅ EdgeRec size is 48 bytes
- ✅ Visibility state constants exist
- ✅ Default visibility is VERSION_COMMITTED
- ✅ Pod and Zeroable traits work correctly

---

## Rollout Plan

### Phase 1: Development (Current - 2025-11-07)
- ✅ Extend data structures
- ✅ Update all code locations
- ✅ Add tests
- ✅ Document migration approach

### Phase 2: MVCC Coordinator Integration (Next)
- Implement create_version_uncommitted()
- Implement publish() / rollback()
- Use visibility field for snapshot isolation

### Phase 3: Production Migration (Future)
- Implement manifest version check
- Add automatic V1→V2 migration
- Test migration with large datasets
- Add rollback support

---

## Manifest Version Tracking

### Current Implementation
No version tracking yet in manifest.

### Recommended Addition
Add to ManifestHeader:
```rust
pub schema_version: u32,  // 1 = V1 (56-byte NodeRec), 2 = V2 (72-byte)
```

On open:
```rust
if manifest.schema_version != CURRENT_SCHEMA_VERSION {
    // Trigger migration or error
}
```

---

## Performance Impact

### Memory Overhead
- **NodeRec**: +28% size increase (56→72 bytes)
- **EdgeRec**: +50% size increase (32→48 bytes)
- **Total**: +16 bytes per record for transaction tracking

### Disk Space
For 1M nodes + 10M edges:
- **V1**: 56MB + 320MB = 376MB
- **V2**: 72MB + 480MB = 552MB
- **Increase**: 176MB (+47%)

### Access Performance
**No change** - memory-mapped files provide same O(1) access regardless of record size.

---

## Troubleshooting

### Error: "Invalid record size" or "Corrupt data file"
**Cause**: Trying to read V1 format with V2 code

**Solution**: Reset database
```bash
GEODB_RESET=1 cargo run
```

### Error: "Missing field" compilation errors
**Cause**: Not all NodeRec/EdgeRec constructions updated

**Solution**: Add the three new fields to struct initialization:
```rust
NodeRec {
    // ... existing fields ...
    tx_id: 0,
    visibility: 1,
    _padding: [0; 7],
}
```

---

## Related Documentation

- [WAL-MVCC-INTEGRATION-ANALYSIS.md](./WAL-MVCC-INTEGRATION-ANALYSIS.md) - Full integration plan
- [WAL-MVCC-IMPLEMENTATION-ROADMAP.md](./WAL-MVCC-IMPLEMENTATION-ROADMAP.md) - Implementation tasks
- [data_structures.rs](../src/storage/data_structures.rs) - Structure definitions

---

**Document Version**: 1.0
**Last Updated**: 2025-11-07
**Task**: 38 (Phase 1: Extend Storage Format)
