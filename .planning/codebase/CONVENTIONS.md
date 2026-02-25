# Coding Conventions

**Analysis Date:** 2026-02-25

## Naming Patterns

**Files:**
- `snake_case.rs` for all Rust source files
- Module files follow directory structure (e.g., `src/concurrency/transaction_manager.rs`)
- Test files in `tests/` directory: `feature_category_tests.rs` (e.g., `mvcc_transaction_api.rs`, `spatial_join_properties.rs`)
- Integration tests use descriptive names: `full_stack_integration_test.rs`, `cross_mode_coordinator_integration_test.rs`
- Benchmark files in `benches/`: `feature_scaling.rs` (e.g., `spatial_join_scaling.rs`, `mvcc_performance.rs`)

**Functions:**
- `snake_case` for all functions
- Public API methods use descriptive verbs: `create_node`, `begin_transaction`, `publish`, `rollback`
- Getter/setter patterns: `node_count()`, `is_gpu_allowed()`, `add_node()`

**Types:**
- `PascalCase` for structs and enums
- `camelCase` for local variables
- Constants: `SCREAMING_SNAKE_CASE` (e.g., `VERSION_COMMITTED`, `WAL_ENTRY_NODE_CREATE`, `NODE_FLAG_TOMBSTONE`)

**Modules:**
- `snake_case` for module directories and files
- Re-exports at top of `mod.rs`: `pub use specific_type::PublicType;`

## Code Style

**Formatting:**
- No explicit formatter configuration detected (no `.rustfmt.toml` or `fmt` in `Cargo.toml`)
- Standard Rust 2021 edition formatting

**Linting:**
- Extensive `#![allow(...)]` directives at top of `src/lib.rs` for development
- Allowed lints include: `dead_code`, `unused_variables`, `clippy::unwrap_used`, `clippy::expect_used`, `clippy::too_many_lines`
- These are development-time accommodations; production code should clean these up

**Import Organization:**
1. Standard library imports (`std::*`)
2. External crates (`anyhow`, `glam`, `parking_lot`, etc.)
3. Internal imports (`crate::*`)
4. Re-exports (`pub use`)

Example from `src/lib.rs`:
```rust
use std::collections::{BTreeMap, HashSet, VecDeque};
use anyhow::{anyhow, Context};
use glam::Vec3;
use crate::storage::data_structures::{EdgeRec, NodePoint, NodeRec};
```

## Error Handling

**Primary Pattern:** `anyhow::Result<T>` for most functions

```rust
use anyhow::{anyhow, Context, Result};

pub fn some_operation(&self) -> Result<usize> {
    let value = self.storage_manager.get_value()
        .context("Failed to get value from storage")?;
    Ok(value)
}
```

**Custom Error Types:**
Defined for domain-specific errors in `src/concurrency/transaction_manager.rs`:
```rust
pub enum TransactionError {
    FsyncFailed(String),
    PublishFailed(String),
    CorruptedWalEntry(String),
    ValidationFailed(String),
    InvalidState(String),
}
```

**unwrap/expect Usage:**
- `unwrap()` allowed with `#![allow(clippy::unwrap_used)]` in development
- `expect()` used with descriptive messages: `.expect("lsts available")`
- Path operations use `unwrap()` for test code: `build_store()?.expect("build failed")`

**Conversion:**
- `.context()` from anyhow for adding error context
- `?` operator ubiquitous for error propagation

## Module Organization

**Re-export Pattern:**
Every module's `mod.rs` re-exports public types:
```rust
pub mod delta;
pub mod epoch;
pub use delta::{DeltaBuffer, PendingOperation};
pub use epoch::{Epoch, EpochManager, Snapshot};
```

**Barrel Files:**
- `src/lib.rs` aggregates all top-level modules
- Each subdirectory has `mod.rs` for public API
- Test utilities exposed via `src/test_utils/mod.rs`

## Concurrency Patterns

**Lock Ordering:**
Strict lock ordering enforced in debug builds (`src/concurrency/lock_ordering.rs`):
```
TxManager (0) -> WAL (1) -> Manifest (2) -> MVCC (3) -> Stores (4) -> Spatial (5)
```

Usage:
```rust
#[cfg(debug_assertions)]
use crate::concurrency::lock_ordering::{check_lock_order, release_lock, LockLevel};

check_lock_order(LockLevel::Stores);
// ... acquire lock ...
release_lock(LockLevel::Stores);
```

**Synchronization:**
- `parking_lot::{Mutex, RwLock}` for all mutexes (faster than std)
- `Arc<T>` for shared ownership across threads
- `crossbeam::channel` for MPSC communication
- `std::sync::atomic::{AtomicBool, AtomicU64}` for lock-free coordination

## Unsafe Code Conventions

**Unsafe Usage:**
- 239 occurrences of `unsafe` across 17 files (mostly in GPU/FFI code)
- Primary locations: `src/acceleration/amd_rocm.rs`, `src/acceleration/rocm_compute.rs`, `src/acceleration/hip_bindings.rs`

**Safety Patterns:**
1. Thread confinement for GPU operations (`src/acceleration/rocm_backend.rs`):
   - GPU state kept on dedicated worker thread
   - Commands sent via channel, responses via callback

2. Wrapper functions for raw FFI:
```rust
pub unsafe fn hipFunctionLaunch(...) -> hipError_t {
    // Raw HIP call
}
```

3. Memory safety via `bytemuck` for zero-copy:
```rust
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct NodeRec { ... }
```

**GPU Safety Guards:**
`src/acceleration/gpu_safety.rs` provides:
- Memory allocation limits (75% of GPU memory default)
- Kernel timeout detection (8 second default)
- Consecutive failure tracking (3 failures = disable GPU)
- Cooldown periods (30 seconds)

## Documentation Patterns

**Module-Level Docs:**
Every major module has `//!` documentation:
```rust
//! Transaction Manager for coordinating MVCC transactions.
//!
//! This module provides proper transaction lifecycle management with:
//! - Conflict detection (write-write conflicts)
//! - Two-phase commit (validate then apply)
//! - Rollback on failure
```

**Function Docs:**
`///` for public API with examples:
```rust
/// Open or create a GeoGraphDB database.
///
/// # Arguments
/// * `path` - Base path for database files
///
/// # Example
/// ```no_run
/// let db = GeoGraph::open("./data/mydb")?;
/// ```
pub fn open(path: &str) -> Result<Self>
```

**Comments:**
- `//` for inline explanations
- `// TODO:` for future work (rare, mainly in benchmarks)
- `// FIXME:` for known issues (mainly in `research/` copied code)

## Constants and Magic Numbers

**Version Flags:**
```rust
pub const VERSION_UNCOMMITTED: u8 = 0;
pub const VERSION_COMMITTED: u8 = 1;
pub const VERSION_ABORTED: u8 = 2;
```

**WAL Entry Types:**
```rust
pub const WAL_ENTRY_NODE_CREATE: u8 = 1;
pub const WAL_ENTRY_EDGE_CREATE: u8 = 2;
// ...
pub const WAL_ENTRY_ABORT_TX: u8 = 8;
```

**Tombstone Flags:**
```rust
pub const NODE_FLAG_TOMBSTONE: u32 = 0x1;
pub const EDGE_FLAG_TOMBSTONE: u32 = 0x1;
```

## Type Derivations

**Common Derives:**
```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimpleStruct { ... }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiStruct { ... }

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct PodStruct { ... }  // For bytemuck zero-copy
```

## Async Patterns

**Tokio Usage:**
- Async runtime via `tokio = { version = "1.40", features = ["full"] }`
- `tokio::sync::RwLock` for async-friendly locks
- Async functions for auth/TLS operations:
```rust
pub async fn register_user(&self, username: &str, password: &str) -> Result<User>
```

**Sync vs Async:**
- Core database operations are synchronous (for performance)
- Auth, TLS, encryption use async (for I/O bound operations)

## GPU-Specific Patterns

**Backend Abstraction:**
Trait-based backend selection:
```rust
pub trait ComputeBackend {
    fn distance_filter_3d(...) -> Result<Vec<u8>>;
    fn batch_distances(...) -> Result<Vec<f32>>;
}
```

**CPU Fallback:**
All GPU operations have CPU fallback:
```rust
#[cfg(feature = "rocm-acceleration")]
{
    // Try GPU
}
// Always provide CPU fallback
```

**Feature Gates:**
- `rocm-acceleration`: AMD GPU support
- `gpu-acceleration`: Vulkan compute support
- `simd-backend`: CPU SIMD optimizations
- `kani-verification`: Formal verification

## Test Helpers

**Factory Pattern:**
```rust
fn create_test_node(id: u64, x: f32, y: f32, z: f32) -> NodeRec {
    NodeRec {
        id, morton_code: 0, x, y, z,
        edge_off: 0, edge_len: 0, flags: 0,
        begin_ts: 0, end_ts: 0,
        tx_id: 0, visibility: 1,
        _padding: [0; 7],
    }
}
```

**Setup Pattern:**
```rust
fn setup_test_storage(test_name: &str) -> Arc<StorageManager> {
    let base_path = PathBuf::from(format!("./data/test_{}", test_name));
    std::env::set_var("GEODB_BASE_PATH", base_path.to_str().unwrap());
    std::env::set_var("GEODB_RESET", "1");
    Arc::new(StorageManager::open(&base_path, 4096, 4096, 4096, 4096).expect("Failed to open storage"))
}
```

---

*Convention analysis: 2026-02-25*
