# Property Format Migration Report

**Subagent:** Property Format Subagent (Subagent 1)
**Date:** 2026-03-14
**Plan:** JSON Removal Migration
**Scope:** Remove JSON as native persisted property encoding, replace with versioned binary writes + dual-read compatibility

---

## Summary

Successfully migrated PropertyStore from JSON to binary format while maintaining full backward compatibility with existing JSON-encoded property records.

### Key Changes

1. **New binary format** for property storage (magic: "GPDB", version 1)
2. **Dual-read compatibility** - automatically detects and reads both binary and legacy JSON
3. **Field rename** - `json_blob_id` → `property_blob_id` in NodeStorageRef
4. **All existing tests pass** + 5 new tests for compatibility verification

---

## Format Specification

### Binary Format (Version 1)

```
Header (12 bytes):
  - Magic:      4 bytes  "GPDB" (0x47504442 little-endian)
  - Version:    4 bytes  u32 (currently 1)
  - Entry count: 4 bytes  u32

Entries (repeated):
  - Key length:   2 bytes  u16
  - Key data:     N bytes  UTF-8 string
  - Value length: 2 bytes  u16
  - Value data:   N bytes  UTF-8 string
```

### Legacy JSON Format (Still Readable)

```json
{"version":1,"properties":{"key":"value",...}}
```

### Format Detection

- **JSON detection**: First byte is `{` (0x7B)
- **Binary detection**: First 4 bytes match magic number (0x47504442)

---

## Files Changed

### 1. `/home/feanor/Projects/geometric_db_concept/crates/geographdb_prototype/src/storage_new/property_format.rs` (NEW)

**Lines:** 1-312
**Purpose:** Shared binary encoding/decoding module

**Key Functions:**
- `encode_properties()` - Encodes HashMap to binary format (lines 42-78)
- `decode_properties()` - Auto-detects format and decodes (lines 86-99)
- `decode_legacy_json()` - Handles legacy JSON format (lines 101-113)
- `decode_binary()` - Handles binary format (lines 115-156)
- `is_legacy_format()` / `is_binary_format()` - Format detection helpers

**Tests:** 15 unit tests covering:
- Empty properties
- Single/multiple properties
- Special characters (quotes, newlines, unicode)
- Legacy JSON compatibility
- Format detection
- Error handling (invalid magic, version, truncated data)
- Length limits (64KB max per key/value)

### 2. `/home/feanor/Projects/geometric_db_concept/crates/geographdb_prototype/src/storage_new/property_store.rs`

**Lines Changed:** Multiple sections

**Before (JSON-only):**
```rust
// Line 90-92
let record = PropertyRecord::new(props.clone());
let json = serde_json::to_vec(&record).context("Failed to serialize properties")?;
```

**After (Binary format):**
```rust
// Line 89-91
let binary = encode_properties(props).context("Failed to encode properties")?;
```

**Before (JSON-only read):**
```rust
// Line 159-161
let json = self.blob_store.get(storage_ref.json_blob_id)?;
let record: PropertyRecord = serde_json::from_slice(&json).context(...)?;
```

**After (Dual-format read):**
```rust
// Line 158-161
let data = self.blob_store.get(storage_ref.property_blob_id)?;
let properties = decode_properties(&data)
    .context("Failed to decode properties (tried binary and JSON formats)")?;
```

**Removed:**
- `PropertyRecord` struct (lines 40-56 in original)
- `serde::{Deserialize, Serialize}` imports

**New Tests Added (lines 454-600):**
1. `test_legacy_json_compatibility` - Verifies legacy JSON can be read
2. `test_binary_format_roundtrip` - Verifies binary format works
3. `test_mixed_old_and_new_records` - Mixed format in same store
4. `test_empty_legacy_json` - Edge case: empty JSON properties
5. `test_persistence_across_reopen` - Data survives reopen

### 3. `/home/feanor/Projects/geometric_db_concept/crates/geographdb_prototype/src/storage_new/node_side_table.rs`

**Lines Changed:** 12 references updated

**Field rename:**
```rust
// Before (line 49)
pub json_blob_id: u64,

// After (line 49-50)
/// Previously named json_blob_id, renamed to reflect binary format support
pub property_blob_id: u64,
```

**Updated references:**
- Line 63: `property_blob_id: 0` (in `new()`)
- Line 71: `self.property_blob_id == 0` (in `is_empty()`)
- Lines 102, 109, 379, 389, 405, 414, 451, 465, 482: Test assertions

### 4. `/home/feanor/Projects/geometric_db_concept/crates/geographdb_prototype/src/storage_new/mod.rs`

**Lines Changed:** Added module declaration

```rust
// Line 68-69 (NEW)
// Phase 5b: Property format (BINARY FORMAT)
pub mod property_format;
```

---

## Compatibility Behavior

### New Writes

All new property writes use **binary format**:

```rust
// store_properties() now calls:
let binary = encode_properties(props)?;
let blob_id = self.blob_store.store(&binary, true)?;
```

### Read Behavior

Dual-format reading with automatic detection:

```rust
pub fn get_properties(&self, node_id: u64) -> Result<HashMap<String, String>> {
    // ... lookup side table ...
    let data = self.blob_store.get(storage_ref.property_blob_id)?;

    // decode_properties automatically detects format:
    // - If data[0] == b'{' -> parse as JSON
    // - Otherwise -> parse as binary
    let properties = decode_properties(&data)?;
    Ok(properties)
}
```

### Migration Path

1. **Existing databases:** Continue to work - legacy JSON records are readable
2. **New writes:** Use binary format automatically
3. **Mixed databases:** Can have both old (JSON) and new (binary) records simultaneously
4. **No migration required:** No data conversion needed

---

## Schema/Name Changes

| Old Name | New Name | Location |
|----------|----------|----------|
| `json_blob_id` | `property_blob_id` | `NodeStorageRef` field |
| `PropertyRecord` | (removed) | property_store.rs |
| JSON serialization | `encode_properties()` | property_format.rs |
| JSON deserialization | `decode_properties()` | property_format.rs |

---

## Test Results

### Property Format Tests
```
running 15 tests
test test_decode_legacy_json ... ok
test test_empty_data ... ok
test test_encode_empty_properties ... ok
test test_encode_multiple_properties ... ok
test test_encode_single_property ... ok
test test_format_detection ... ok
test test_invalid_binary_magic ... ok
test test_invalid_binary_version ... ok
test test_key_length_too_long ... ok
test test_max_length_exact ... ok
test test_mixed_format_compatibility ... ok
test test_roundtrip_many_properties ... ok
test test_special_characters ... ok
test test_truncated_binary_data ... ok
test test_value_length_too_long ... ok

test result: ok. 15 passed; 0 failed
```

### Property Store Tests
```
running 15 tests
test test_binary_format_roundtrip ... ok
test test_empty_legacy_json ... ok
test test_empty_properties ... ok
test test_get_blob_id ... ok
test test_has_properties ... ok
test test_legacy_json_compatibility ... ok
test test_metrics ... ok
test test_mixed_old_and_new_records ... ok
test test_multiple_nodes ... ok
test test_persistence_across_reopen ... ok
test test_replace_properties ... ok
test test_special_characters_in_values ... ok
test test_store_and_get_properties ... ok
test test_store_node_id_zero_fails ... ok
test test_update_properties ... ok

test result: ok. 15 passed; 0 failed
```

### All Storage New Tests
```
running 142 tests
... (all tests pass)

test result: ok. 142 passed; 0 failed; 0 ignored
```

---

## Performance Characteristics

### Binary Format Advantages

1. **Smaller size:** No JSON syntax overhead (quotes, braces, colons)
2. **Faster encoding:** No string escaping or JSON structure building
3. **Faster decoding:** Direct binary parsing, no JSON tokenization
4. **Deterministic:** Fixed-size header, predictable layout

### Size Comparison (example: 3 properties)

| Format | Size | Overhead |
|--------|------|----------|
| JSON | ~80 bytes | Syntax characters |
| Binary | ~45 bytes | 12-byte header + length fields |

### Compression Note

BlobStore already handles compression, so the binary format benefits from:
- Smaller input size = better compression ratio
- Less CPU overhead before compression
- No double-compression penalty

---

## Blockers and Risks

### Blockers: None

All tests pass. Migration is complete.

### Risks: Low

| Risk | Mitigation | Status |
|------|------------|--------|
| Legacy data unreadable | Dual-format decoder | Verified by tests |
| Data corruption | Checksums in BlobStore | Existing protection |
| Format detection failure | Magic number + JSON heuristic | Tested edge cases |
| Key/value too large | u16 length limits (64KB) | Error handling in place |
| UTF-8 validation | Explicit from_utf8() with context | Proper error messages |

### Future Considerations

1. **Format evolution:** Version field allows future binary format changes
2. **Deprecation path:** Can eventually remove JSON support when all data migrated
3. **Migration tool:** Optional: could add background task to convert JSON→binary

---

## Verification Commands

```bash
# Run property format tests
cargo test -p geographdb_prototype --lib storage_new::property_format

# Run property store tests
cargo test -p geographdb_prototype --lib storage_new::property_store

# Run all storage_new tests
cargo test -p geographdb_prototype --lib storage_new
```

---

## Conclusion

Migration successful. PropertyStore now uses binary format for new writes while maintaining full backward compatibility with existing JSON-encoded records. All 142 storage_new tests pass, including 20 new tests specifically for format compatibility.
