//! GeoMetriDB Storage Extensions
//!
//! Hot/cold storage split for Memoria inference workloads:
//! - Hot path: block allocator, paged KV cache, sequence block maps
//! - Cold path: blob storage for docs/text/source/properties
//! - Side systems: property side-table, symbol storage/index
//! - Observability: CFG debug dump, CFG telemetry, Criterion benches
//! - Configuration: StorageConfig for tunable behavior
//!
//! # Layered Block Architecture
//!
//! This module implements a **layered family** of block-related concepts, NOT a
//! universal block contract. The layers are:
//!
//! ## Layer 1: Foundation (Block Allocator)
//! - [`BlockId`](block_allocator::BlockId), [`DEFAULT_BLOCK_SIZE`](block_allocator::DEFAULT_BLOCK_SIZE)
//! - 4KB fixed-size allocation units for persistence
//! - Owned by: [`block_allocator`]
//!
//! ## Layer 2: Domain-Specific Block Systems
//! Each system builds on Layer 1 but remains independent:
//!
//! ### KV Cache (`kv_store`)
//! - [`KvBlockRec`](kv_store::KvBlockRec): Transformer-specific metadata (layer, head, tokens)
//! - Uses Layer 1 blocks for payload storage
//! - Features: prefix sharing, fork, pin/unpin, quantization
//! - NOT a generic tensor pager - transformer-specific only
//!
//! ### Blob Store (`blob_store`)
//! - [`BlobRec`](blob_store::BlobRec): Content-addressed, variable-size
//! - Uses Layer 1 blocks for payload (implementation detail)
//! - Features: SHA-256 dedup, ZSTD compression
//! - NOT a paged system - whole-value storage
//!
//! ### Geometric Spatial (separate crate: `memoria_spatial_core`)
//! - `ChunkId`, `DEFAULT_CHUNK_SIZE` (64 units)
//! - Spatial indexing substrate - completely separate from storage blocks
//! - Do NOT confuse with KV blocks or storage blocks
//!
//! ## What This Module Does NOT Provide
//!
//! - No sparse FFN subsystem
//! - No prefill batching subsystem
//! - No general hot/warm/cold memory tier system
//! - No universal tensor paging contract
//!
//! ## Design Principle
//!
//! These block systems are intentionally NOT unified. They serve different
//! purposes with legitimate differences. Do not introduce forced abstractions
//! that merge them "for consistency".

// Phase 1: Node side table (COMPLETE)
pub mod node_side_table;

// Phase 2: Block allocator (COMPLETE)
pub mod block_allocator;

// Phase 3: KV cache store (COMPLETE)
pub mod kv_store;

// Phase 4: Blob store (COMPLETE)
pub mod blob_store;

// Phase 5: Property store (COMPLETE)
pub mod property_store;

// Phase 5b: Property format (BINARY FORMAT)
pub mod property_format;

// Phase 6: Symbol store (COMPLETE)
pub mod symbol_store;

// Phase 7: CFG Telemetry (COMPLETE)
pub mod cfg_telemetry;

// Phase 8: Configuration (NEW)
pub mod config;

// Phase 10: Spatial Page (OCTREE-NATIVE)
pub mod spatial_page;

// Phase 11: Dual Octree
pub mod spatial_octree;

// Phase 9: Hardening Tests
#[cfg(test)]
pub mod hardening_tests;

// Re-exports for Phase 1
pub use node_side_table::{NodeSideTable, NodeStorageRef};

// Re-exports for Phase 2
pub use block_allocator::{
    AllocatorMetrics, BitmapAllocator, BlockAllocator, BlockId, DEFAULT_BLOCK_SIZE,
};

// Re-exports for Phase 3
pub use kv_store::{
    KvAppendMeta, KvBlockRec, KvCacheStore, KvDType, KvQueryResult, LockContentionSnapshot,
    KV_BLOCK_PINNED, KV_BLOCK_SHARED,
};

// Re-exports for Phase 4
pub use blob_store::{
    BlobGcReport, BlobRec, BlobReferenceProvider, BlobStore, BlobStoreMetrics,
    BLOB_FLAG_COMPRESSED, BLOB_FLAG_TEXT,
};

// Re-exports for Phase 5
pub use property_store::{PropertyStore, PropertyStoreMetrics};

// Re-exports for Phase 6
pub use symbol_store::{
    hash_symbol_name, SymbolKind, SymbolRec, SymbolStore, SymbolStoreMetrics, Visibility,
};

// Re-exports for Phase 7
pub use cfg_telemetry::{
    global_cfg_telemetry, CfgBlockInfo, CfgFunctionInfo, CfgMetrics, CfgMetricsSnapshot,
    CfgTelemetry,
};

use std::io::Write;
use std::path::Path;

/// Write `data` to `path` atomically: create temp file, then rename.
/// This ensures readers never see a partially-written file.
pub fn write_file_atomic(path: impl AsRef<Path>, data: &[u8]) -> anyhow::Result<()> {
    let path = path.as_ref();
    let tmp = path.with_extension("tmp");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&tmp)?;
    file.write_all(data)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(tmp, path)?;
    Ok(())
}

// Re-exports for Phase 8
pub use config::StorageConfig;

// Re-exports for Phase 11
pub use spatial_octree::OctreePageStore;
