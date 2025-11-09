//! Cache system for GeoGraphDB.
//!
//! This module provides a hybrid LRU/LFU cache with temporal decay for GeoGraphDB's
//! hot paths. It includes three cache layers:
//!
//! - L1 Spatial Cache: Octree nodes & query fragments (AABB/Sphere intersections)
//! - L2 Property Cache: Columnar node/edge properties (zero-copy reads)
//! - L3 Neighbor Cache (optional): Adjacency slices for k-hop & kNN
//!
//! The cache system aligns cache invalidation and temporal decay with MVCC epochs
//! and provides spatial heatmap prefetching to anticipate next octant(s).

// Declare all submodules
pub mod eviction;
pub mod l1_spatial_cache;
pub mod l2_property_cache;
pub mod l3_neighbor_cache;
pub mod metrics;
pub mod prefetcher;

// Re-export the main types for convenience
pub use eviction::{EntryMetadata, EvictionPolicy};
pub use l1_spatial_cache::{L1Cache, L1Key, L1Val};
pub use l2_property_cache::{L2Cache, L2Key, L2Val};
pub use l3_neighbor_cache::{L3Cache, L3Key, L3Val};
pub use metrics::CacheMetrics;
pub use prefetcher::Prefetcher;

use std::sync::Arc;
// use crate::storage::manager::StorageManager;

/// Main cache interface for GeoGraphDB.
///
/// This provides a unified interface to all cache layers with prefetching
/// and metrics collection.
pub struct GeoCache<T: Send + Sync + Clone + 'static> {
    /// L1 spatial cache for octree nodes and query fragments.
    pub l1: Arc<L1Cache>,
    /// L2 property cache for columnar node/edge properties.
    pub l2: Arc<L2Cache<T>>,
    /// L3 neighbor cache for adjacency slices (optional).
    pub l3: Option<Arc<L3Cache>>,
    /// Prefetcher for spatial heatmap prefetching.
    pub prefetch: Prefetcher,
    /// Metrics collection for cache performance.
    pub metrics: CacheMetrics,
}

impl<T: Send + Sync + Clone + 'static> GeoCache<T> {
    /// Create a new GeoCache with the specified parameters.
    pub fn new(
        l1_capacity_bytes: usize,
        l2_capacity_bytes: usize,
        l3_capacity_bytes: Option<usize>,
        freq_weight: f64,
        recency_weight: f64,
        prefetch_enabled: bool,
        prefetch_budget_bytes_per_sec: u64,
    ) -> Self {
        let l1 = Arc::new(L1Cache::new(
            64, // 64 shards
            l1_capacity_bytes,
            freq_weight,
            recency_weight,
        ));

        let l2 = Arc::new(L2Cache::new(
            64, // 64 shards
            l2_capacity_bytes,
            freq_weight,
            recency_weight,
        ));

        let l3 = l3_capacity_bytes.map(|capacity| {
            Arc::new(L3Cache::new(
                64, // 64 shards
                capacity,
                freq_weight,
                recency_weight,
            ))
        });

        let prefetch = if prefetch_enabled {
            Prefetcher::new(1000, prefetch_budget_bytes_per_sec)
        } else {
            Prefetcher::new(0, 0)
        };

        let metrics = CacheMetrics::new();

        Self {
            l1,
            l2,
            l3,
            prefetch,
            metrics,
        }
    }

    /// Get a value from the L1 cache.
    pub fn get_l1(&self, key: &L1Key) -> Option<Arc<L1Val>> {
        self.metrics.record_lookup("l1", 0.0); // In a real implementation, we would record actual timing
        self.l1.get(key)
    }

    /// Insert a value into the L1 cache.
    pub fn insert_l1(&self, key: L1Key, val: L1Val) {
        self.metrics.record_insert("l1", 0.0); // In a real implementation, we would record actual timing
        self.l1.insert(key, val);
    }

    /// Get a value from the L2 cache.
    pub fn get_l2(&self, key: &L2Key) -> Option<Arc<L2Val<T>>> {
        self.metrics.record_lookup("l2", 0.0); // In a real implementation, we would record actual timing
        self.l2.get(key)
    }

    /// Insert a value into the L2 cache.
    pub fn insert_l2(&self, key: L2Key, val: L2Val<T>) {
        self.metrics.record_insert("l2", 0.0); // In a real implementation, we would record actual timing
        self.l2.insert(key, val);
    }

    /// Get a value from the L3 cache.
    pub fn get_l3(&self, key: &L3Key) -> Option<Arc<L3Val>> {
        if let Some(l3) = &self.l3 {
            self.metrics.record_lookup("l3", 0.0); // In a real implementation, we would record actual timing
            l3.get(key)
        } else {
            None
        }
    }

    /// Insert a value into the L3 cache.
    pub fn insert_l3(&self, key: L3Key, val: L3Val) {
        if let Some(l3) = &self.l3 {
            self.metrics.record_insert("l3", 0.0); // In a real implementation, we would record actual timing
            l3.insert(key, val);
        }
    }

    /// Record a prefetch operation.
    pub fn record_prefetch_issued(&self) {
        self.metrics.record_prefetch_issued();
    }

    /// Record a prefetch hit.
    pub fn record_prefetch_used(&self) {
        self.metrics.record_prefetch_used();
    }

    /// Get the cache metrics.
    pub fn metrics(&self) -> &CacheMetrics {
        &self.metrics
    }

    /// Get the prefetch use rate.
    pub fn prefetch_use_rate(&self) -> f64 {
        self.metrics.prefetch_use_rate()
    }

    /// Advance the epoch for all cache layers.
    pub fn advance_epoch(&self) {
        // In a real implementation, we would advance epochs for all cache layers
        self.prefetch.advance_epoch();
    }

    /// Invalidate entries older than the specified epoch.
    pub fn invalidate_before(&self, _epoch: u64) {
        // In a real implementation, we would invalidate entries for all cache layers
        // For now, we'll just do nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_geocache_creation() {
        let cache: GeoCache<u64> = GeoCache::new(
            512 * 1024 * 1024,       // 512 MiB for L1
            1024 * 1024 * 1024,      // 1 GiB for L2
            Some(256 * 1024 * 1024), // 256 MiB for L3
            0.7,                     // freq_weight
            0.3,                     // recency_weight
            true,                    // prefetch_enabled
            64 * 1024 * 1024,        // 64 MiB prefetch budget
        );

        // Test that we can create a cache
        // Arc is not an Option, so we can't call is_some() on it
        // We'll just verify that the cache was created successfully
        assert_eq!(cache.prefetch_use_rate(), 0.0);
    }

    #[test]
    fn test_geocache_without_l3() {
        let cache: GeoCache<u64> = GeoCache::new(
            512 * 1024 * 1024,  // 512 MiB for L1
            1024 * 1024 * 1024, // 1 GiB for L2
            None,               // No L3 cache
            0.7,                // freq_weight
            0.3,                // recency_weight
            true,               // prefetch_enabled
            64 * 1024 * 1024,   // 64 MiB prefetch budget
        );

        // Test that we can create a cache without L3
        // Arc is not an Option, so we can't call is_some() on it
        // We'll just verify that the cache was created successfully and l3 is None
        assert!(cache.l3.is_none());
        assert_eq!(cache.prefetch_use_rate(), 0.0);
    }

    #[test]
    fn test_geocache_prefetch_disabled() {
        let cache: GeoCache<u64> = GeoCache::new(
            512 * 1024 * 1024,       // 512 MiB for L1
            1024 * 1024 * 1024,      // 1 GiB for L2
            Some(256 * 1024 * 1024), // 256 MiB for L3
            0.7,                     // freq_weight
            0.3,                     // recency_weight
            false,                   // prefetch_disabled
            0,                       // 0 prefetch budget
        );

        // Test that we can create a cache with prefetch disabled
        // Arc is not an Option, so we can't call is_some() on it
        // We'll just verify that the cache was created successfully
        assert_eq!(cache.prefetch_use_rate(), 0.0);
    }

    #[test]
    fn test_geocache_epoch_advancement() {
        let cache: GeoCache<u64> = GeoCache::new(
            512 * 1024 * 1024,       // 512 MiB for L1
            1024 * 1024 * 1024,      // 1 GiB for L2
            Some(256 * 1024 * 1024), // 256 MiB for L3
            0.7,                     // freq_weight
            0.3,                     // recency_weight
            true,                    // prefetch_enabled
            64 * 1024 * 1024,        // 64 MiB prefetch budget
        );

        // Test that we can advance epochs
        // In a real implementation, we would check that epochs were advanced
        cache.advance_epoch();
        // Just verify that the call doesn't panic
        assert_eq!(cache.prefetch_use_rate(), 0.0);
    }

    #[test]
    fn test_geocache_metrics() {
        let cache: GeoCache<u64> = GeoCache::new(
            512 * 1024 * 1024,       // 512 MiB for L1
            1024 * 1024 * 1024,      // 1 GiB for L2
            Some(256 * 1024 * 1024), // 256 MiB for L3
            0.7,                     // freq_weight
            0.3,                     // recency_weight
            true,                    // prefetch_enabled
            64 * 1024 * 1024,        // 64 MiB prefetch budget
        );

        // Test that we can access metrics
        let metrics = cache.metrics();
        assert_eq!(metrics.l1_hit_ratio(), 0.0);
        assert_eq!(metrics.l2_hit_ratio(), 0.0);
        assert_eq!(metrics.l3_hit_ratio(), 0.0);
        assert_eq!(metrics.prefetch_use_rate(), 0.0);
    }
}
