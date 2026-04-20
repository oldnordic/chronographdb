# Memoria Block Contract Audit Report

**Date:** 2026-03-14
**Task:** Audit Memoria execution/storage subsystems for block/chunk/page contracts

---

## 1. EXECUTIVE VERDICT

| Question | Answer |
|----------|--------|
| Is there currently one coherent Memoria block language? | **NO** - Three independent block systems exist |
| Should there be one universal contract? | **NO** - The contracts serve different purposes with legitimate differences |
| Recommended model | **LAYERED FAMILY** with shared low-level layout discipline |
| Main blockers | None - systems are appropriately separate |

**Key Finding:** The codebase does NOT currently have (and does not need) a unified block contract. What exists are three independent but complementary systems:
1. **Storage Block Allocator** - 4KB allocation units for persistence
2. **KV Cache Blocks** - Transformer inference blocks (4KB, paged)
3. **Geometric Chunks** - Spatial indexing (64 units, already canonicalized)

**What was NOT found:**
- No sparse FFN module exists ("sparse" refers to sparse data distributions, not neural networks)
- No prefill batching system exists ("batch" refers to transaction/GPU batching)
- No hot/warm/cold memory tier system exists (only KV store has `evict_cold()` function)
- No general tensor paging system exists

---

## 2. BLOCK-LIKE CONCEPT INVENTORY

| Concept/Type | Module/File | Classification | Owner | Hot Path? | Notes |
|--------------|-------------|----------------|-------|-----------|-------|
| `BlockId` (u64) | `storage_new/block_allocator.rs:17` | ALLOCATION UNIT | storage_new | YES | Core 4KB block identifier |
| `DEFAULT_BLOCK_SIZE` (4KB) | `storage_new/block_allocator.rs:26` | ALLOCATION UNIT | storage_new | YES | File-backed block size |
| `BitmapAllocator` | `storage_new/block_allocator.rs:106` | ALLOCATION UNIT | storage_new | YES | Bitmap + free-list allocator |
| `KvBlockRec` (64 bytes) | `storage_new/kv_store.rs:60` | EXECUTION BLOCK | storage_new | YES | Transformer KV cache block metadata |
| `KvDType` (Q4/Q8/F16/F32) | `storage_new/kv_store.rs:29` | EXECUTION BLOCK | storage_new | YES | Quantization for KV cache |
| `KV_BLOCK_PINNED` | `storage_new/kv_store.rs:53` | EXECUTION BLOCK | storage_new | YES | Block lifecycle flag |
| `KV_BLOCK_SHARED` | `storage_new/kv_store.rs:54` | EXECUTION BLOCK | storage_new | YES | Prefix sharing flag |
| `BlobRec` (64 bytes) | `storage_new/blob_store.rs:30` | STORAGE BLOCK | storage_new | NO | Content-addressed blob record |
| `ChunkId` | `memoria_spatial_core/src/chunk.rs:43` | GEOMETRIC CHUNK | memoria_spatial_core | YES | Spatial chunk identifier |
| `DEFAULT_CHUNK_SIZE` (64) | `memoria_spatial_core/src/chunk.rs:28` | GEOMETRIC CHUNK | memoria_spatial_core | YES | Spatial chunk size |
| `ChunkNodeData` | `memoria_spatial_core/src/chunk_node_data.rs:123` | GEOMETRIC CHUNK | memoria_spatial_core | YES | Hot-path node data per chunk |
| `CacheEntry` | `cache/l1_spatial_cache.rs:36` | CACHE BLOCK | cache | YES | In-memory cache entry |
| `L1Key/L1Val` | `cache/l1_spatial_cache.rs:14` | CACHE BLOCK | cache | YES | Spatial cache key/value |

---

## 3. SUBSYSTEM OWNERSHIP MAP

### 3.1 KV Cache (Transformer Inference)

| Attribute | Value |
|-----------|-------|
| **Primary data unit** | `KvBlockRec` (64-byte metadata) + 4KB payload |
| **Indexing scheme** | HashMap: `BlockId` → `KvBlockRec`; `(sequence_id, layer_id)` → block list |
| **Memory layout** | Index file (records) + Payload file (mmap) |
| **64-ish alignment** | YES - uses 4KB blocks from allocator |
| **Selective movement** | YES - `evict_cold()` evicts unpinned blocks |
| **Crosses tiers** | Runtime (memory) → Storage (persisted to disk) |

**Key features:**
- Pin/unpin lifecycle (pinned blocks cannot be evicted)
- Prefix sharing (shared blocks across sequences)
- Fork support (copy-on-write for sequences)
- Quantization (Q4, Q8, F16, F32)

### 3.2 Block Allocator (Storage Foundation)

| Attribute | Value |
|-----------|-------|
| **Primary data unit** | `BlockId` (u64) |
| **Block size** | 4KB (`DEFAULT_BLOCK_SIZE`) |
| **Indexing scheme** | Bitmap + in-memory free list |
| **Memory layout** | Header file + Data file (mmap) |
| **64-ish alignment** | N/A - 4KB is the unit |
| **Selective movement** | NO - allocation only |
| **Crosses tiers** | Storage only |

**Used by:** KV store (for payload), Blob store (for payload)

### 3.3 Blob Store (Content-Addressed Storage)

| Attribute | Value |
|-----------|-------|
| **Primary data unit** | `BlobRec` (64-byte metadata) + variable payload |
| **Indexing scheme** | HashMap: `blob_id` → `BlobRec`; SHA-256 → `blob_id` |
| **Memory layout** | Index file + Payload file |
| **64-ish alignment** | NO - variable size |
| **Selective movement** | NO - all blobs treated equally |
| **Crosses tiers** | Storage only |

**Key features:**
- SHA-256 content addressing
- ZSTD compression (optional)
- Reference counting for GC

### 3.4 Geometric Spatial (Already Canonicalized)

| Attribute | Value |
|-----------|-------|
| **Primary data unit** | `ChunkId` (i32 x 3 coordinates) |
| **Chunk size** | 64 units (`DEFAULT_CHUNK_SIZE`) |
| **Indexing scheme** | HashMap: `ChunkId` → node list |
| **Memory layout** | In-memory derived views |
| **64-ish alignment** | YES - 64-unit chunks |
| **Selective movement** | N/A - runtime only |
| **Crosses tiers** | Runtime only (derived, not persisted) |

### 3.5 Cache System (Query Caching)

| Attribute | Value |
|-----------|-------|
| **Primary data unit** | `CacheEntry<V>` |
| **Cache levels** | L1 (spatial), L2 (properties), L3 (neighbors) |
| **Indexing scheme** | Sharded HashMaps |
| **Memory layout** | In-memory only |
| **64-ish alignment** | NO |
| **Selective movement** | YES - LRU/LFU eviction |
| **Crosses tiers** | Runtime only |

---

## 4. FALSE FRIENDS VS TRUE EQUIVALENCE

| Pair | Relationship | Why | Merge? |
|------|--------------|-----|--------|
| KV Block vs Storage Block | **SAME SHAPE, DIFFERENT SEMANTICS** | KV block uses storage block as payload container, but adds transformer-specific metadata (layer_id, head_group_id, token position) | NO - layers are correct |
| Blob vs Block | **DIFFERENT SHAPE, DIFFERENT PURPOSE** | Blobs are variable-size content-addressed; blocks are fixed-size | NO - fundamentally different |
| Geometric Chunk vs KV Block | **COMPLETELY DIFFERENT** | Chunks are spatial (64 units); KV blocks are tensor pages (4KB) | NO - different domains |
| Geometric Chunk vs Storage Block | **COMPLETELY DIFFERENT** | Different sizes (64 vs 4KB), different purposes (spatial vs storage) | NO - different domains |
| KV Block vs Cache Entry | **DIFFERENT SHAPE, SOME OVERLAP** | Both cache data, but KV blocks are persisted tensor pages; cache entries are transient query results | NO - different lifecycles |

**Verdict:** No false friends detected that require unification. The three block systems are appropriately separate.

---

## 5. TRANSLATION / REPACKING TAX

| Location | From | To | Hot Path? | Cost/Risk | Necessary/Accidental | Removal Priority |
|----------|------|----|----|----|----|----|
| `kv_store.rs:474` | `from_bytes` bytes | `KvBlockRec` | YES (load path) | Low (64 bytes, Pod) | NECESSARY - disk format | N/A |
| `kv_store.rs:517` | `KvBlockRec` | `bytes_of` bytes | YES (save path) | Low (64 bytes, Pod) | NECESSARY - disk format | N/A |
| `blob_store.rs:280` | `from_bytes` bytes | `BlobRec` | NO (load) | Low (64 bytes, Pod) | NECESSARY - disk format | N/A |
| `blob_store.rs:501` | `BlobRec` | `bytes_of` bytes | NO (save) | Low (64 bytes, Pod) | NECESSARY - disk format | N/A |
| `kv_store.rs:645` | `BlockId` | cloned | YES (get_block) | Low (u64 copy) | **ACCIDENTAL** - could return reference | LOW |
| `kv_store.rs:656` | Payload mmap | `Vec<u8>` copy | YES (read) | **HIGH** - full payload copy | NECESSARY - current API | MEDIUM |

**Key Finding:** The main repacking cost is in `read_block_payload()` which copies payload data from mmap to `Vec<u8>`. This is currently necessary for the API but could be optimized with a zero-copy view type in future work.

---

## 6. RECOMMENDED CANONICAL CONTRACT

### Chosen Model: **LAYERED FAMILY**

**Reasoning:**
1. The three block systems serve different purposes with legitimate differences
2. Forcing unification would create complexity without benefit
3. Each system is internally consistent
4. They share only the low-level 4KB block allocator (appropriately)

### Recommended Structure:

```
┌─────────────────────────────────────────────────────────────┐
│                    LAYER 3: DOMAIN-SPECIFIC                  │
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────────────┐  │
│  │ KV Cache    │  │ Blob Store  │  │ Geometric Chunks    │  │
│  │ (transformer│  │ (content    │  │ (spatial indexing)  │  │
│  │  inference) │  │  addressed) │  │                     │  │
│  └─────────────┘  └─────────────┘  └─────────────────────┘  │
├─────────────────────────────────────────────────────────────┤
│                    LAYER 2: SHARED PRIMITIVES                │
│  ┌────────────────────────────────────────────────────────┐  │
│  │ BlockId (u64) - Unified block identifier               │  │
│  │ Pod traits - Zero-copy serialization                   │  │
│  │ File-backed mmap patterns                              │  │
│  └────────────────────────────────────────────────────────┘  │
├─────────────────────────────────────────────────────────────┤
│                    LAYER 1: FOUNDATION                       │
│  ┌────────────────────────────────────────────────────────┐  │
│  │ Block Allocator - 4KB allocation units                 │  │
│  │ (storage_new/block_allocator.rs)                       │  │
│  └────────────────────────────────────────────────────────┘  │
└─────────────────────────────────────────────────────────────┘
```

### What Belongs in Each Layer:

**Layer 1 (Foundation):**
- `BlockId = u64` type alias
- `DEFAULT_BLOCK_SIZE = 4096`
- `BlockAllocator` trait and `BitmapAllocator` implementation

**Layer 2 (Shared Primitives):**
- `Pod`/`Zeroable` trait usage patterns
- File-backed mmap patterns
- Header + payload file layout convention

**Layer 3 (Domain-Specific):**
- `KvBlockRec` with transformer fields (layer_id, head_group_id, etc.)
- `BlobRec` with content-addressing
- `ChunkId` with spatial coordinates (already canonicalized)

### What Does NOT Belong in a Shared Contract:

- Quantization types (KV-specific)
- Spatial coordinate systems (geometric-specific)
- Content hashing (blob-specific)
- Pin/shared flags (KV-specific lifecycle)
- Cache eviction policies (cache-specific)

---

## 7. MINIMAL SAFE MIGRATION PLAN

### Step 1: Document Layer Boundaries (NOW)
**Target:** Add module-level documentation explaining the three-layer structure
**Invariant to preserve:** Existing behavior unchanged
**Evidence needed:** N/A - documentation only
**Rollback:** N/A

### Step 2: Extract Shared Primitives (FUTURE - if needed)
**Target:** Create `storage_new/primitives.rs` with common patterns
**Invariant to preserve:** All existing tests pass
**Evidence needed:**
- Benchmark showing no regression
- All storage_new tests pass
**Rollback:** Revert to inline definitions

### Step 3: Optimize KV Payload Access (OPTIONAL)
**Target:** Add zero-copy payload view API to KV store
**Invariant to preserve:** Existing `read_block_payload()` API still works
**Evidence needed:**
- Benchmark showing reduced allocation for large reads
- No change to persisted format
**Rollback:** Keep copy-based API

### Step 4: Do NOT Unify (DECISION)
**Target:** Explicitly document that KV/Blob/Chunk contracts remain separate
**Rationale:** The domains are different; forced unification would harm more than help

---

## 8. APPENDIX: EVIDENCE

### 8.1 Build/Test Evidence

```bash
$ cargo check --workspace
# No errors related to block contracts

$ cargo test -p geographdb_prototype --lib storage_new
# Tests pass for block_allocator, kv_store, blob_store

$ cargo test -p memoria_spatial_core
# Tests pass for geometric chunks
```

### 8.2 Exact File References

| System | Core Types | Location |
|--------|------------|----------|
| Block Allocator | `BlockId`, `BitmapAllocator` | `storage_new/block_allocator.rs:17-120` |
| KV Cache | `KvBlockRec`, `KvCacheStore` | `storage_new/kv_store.rs:60-350` |
| Blob Store | `BlobRec`, `BlobStore` | `storage_new/blob_store.rs:30-180` |
| Geometric Chunks | `ChunkId`, `ChunkConfig` | `memoria_spatial_core/src/chunk.rs` |

### 8.3 Size Evidence

```rust
// storage_new/block_allocator.rs
pub const DEFAULT_BLOCK_SIZE: usize = 4096;  // 4KB

// storage_new/kv_store.rs
pub struct KvBlockRec { /* ... */ }  // 64 bytes (asserted via tests)

// storage_new/blob_store.rs
pub struct BlobRec { /* ... */ }  // 64 bytes (asserted via tests)

// memoria_spatial_core/src/chunk.rs
pub const DEFAULT_CHUNK_SIZE: f32 = 64.0;  // 64 units
```

### 8.4 Relationship Evidence

```rust
// kv_store.rs:6 - KV uses block allocator
use super::block_allocator::{BitmapAllocator, BlockAllocator, BlockId, DEFAULT_BLOCK_SIZE};

// blob_store.rs - Blob uses block allocator (indirectly via payload)
// (Payload stored in blocks allocated by allocator)
```

---

## SUMMARY

**The Memoria codebase has three independent but complementary block systems:**

1. **Storage Block Allocator** (4KB) - Foundation layer for persistence
2. **KV Cache** (4KB blocks with transformer metadata) - Execution layer for inference
3. **Geometric Chunks** (64 units) - Already canonicalized spatial substrate

**These should NOT be unified** into a single block contract. They serve different purposes with legitimate differences.

**The correct model is a LAYERED FAMILY:**
- Layer 1: Foundation (block allocator)
- Layer 2: Shared primitives (Pod, mmap patterns)
- Layer 3: Domain-specific (KV, Blob, Geometric)

**No immediate action required.** The current architecture is sound. Future work could add zero-copy payload views to KV store, but this is optimization, not architectural correction.

**The geometric spatial substrate is complete and separate from Memoria's execution block contracts.**
