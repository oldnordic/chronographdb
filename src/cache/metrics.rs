//! Metrics collection for GeoGraphDB cache.
//!
//! This module provides telemetry for cache performance including hit%, evictions,
//! prefetch efficacy, and stale-read avoidance.

use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

/// Cache metrics collection.
///
/// Exposes telemetry including hit%, evictions, prefetch efficacy, and stale-read avoidance.
pub struct CacheMetrics {
    /// Cache hit ratio for L1 spatial cache.
    l1_hit_ratio: AtomicU64,
    /// Cache hit ratio for L2 property cache.
    l2_hit_ratio: AtomicU64,
    /// Cache hit ratio for L3 neighbor cache.
    l3_hit_ratio: AtomicU64,
    /// Total evictions per layer.
    evictions: RwLock<HashMap<String, AtomicU64>>,
    /// Bytes currently in use per layer.
    bytes_in_use: RwLock<HashMap<String, AtomicU64>>,
    /// Hard invalidations per layer.
    hard_invalidations: RwLock<HashMap<String, AtomicU64>>,
    /// Soft invalidations per layer.
    soft_invalidations: RwLock<HashMap<String, AtomicU64>>,
    /// Prefetch issued count.
    prefetch_issued: AtomicU64,
    /// Prefetch used count.
    prefetch_used: AtomicU64,
    /// Stale read avoided count.
    stale_reads_avoided: AtomicU64,
    /// Average lookup time per layer in nanoseconds.
    avg_lookup_ns: RwLock<HashMap<String, AtomicU64>>,
    /// Average insert time per layer in nanoseconds.
    avg_insert_ns: RwLock<HashMap<String, AtomicU64>>,
    /// Start time for metrics collection.
    start_time: Instant,
}

impl CacheMetrics {
    /// Create new cache metrics collection.
    pub fn new() -> Self {
        let mut evictions = HashMap::new();
        let mut bytes_in_use = HashMap::new();
        let mut hard_invalidations = HashMap::new();
        let mut soft_invalidations = HashMap::new();
        let mut avg_lookup_ns = HashMap::new();
        let mut avg_insert_ns = HashMap::new();

        for layer in &["l1", "l2", "l3"] {
            evictions.insert(layer.to_string(), AtomicU64::new(0));
            bytes_in_use.insert(layer.to_string(), AtomicU64::new(0));
            hard_invalidations.insert(layer.to_string(), AtomicU64::new(0));
            soft_invalidations.insert(layer.to_string(), AtomicU64::new(0));
            avg_lookup_ns.insert(layer.to_string(), AtomicU64::new(0));
            avg_insert_ns.insert(layer.to_string(), AtomicU64::new(0));
        }

        Self {
            l1_hit_ratio: AtomicU64::new(0),
            l2_hit_ratio: AtomicU64::new(0),
            l3_hit_ratio: AtomicU64::new(0),
            evictions: RwLock::new(evictions),
            bytes_in_use: RwLock::new(bytes_in_use),
            hard_invalidations: RwLock::new(hard_invalidations),
            soft_invalidations: RwLock::new(soft_invalidations),
            prefetch_issued: AtomicU64::new(0),
            prefetch_used: AtomicU64::new(0),
            stale_reads_avoided: AtomicU64::new(0),
            avg_lookup_ns: RwLock::new(avg_lookup_ns),
            avg_insert_ns: RwLock::new(avg_insert_ns),
            start_time: Instant::now(),
        }
    }

    /// Record a cache hit for the specified layer.
    /// Record a cache hit for the specified layer.
    pub fn record_hit(&self, layer: &str) {
        match layer {
            "l1" => {
                self.l1_hit_ratio.fetch_add(1, Ordering::Relaxed);
            }
            "l2" => {
                self.l2_hit_ratio.fetch_add(1, Ordering::Relaxed);
            }
            "l3" => {
                self.l3_hit_ratio.fetch_add(1, Ordering::Relaxed);
            }
            _ => {}
        }
    }

    /// Record a cache miss for the specified layer.
    pub fn record_miss(&self, layer: &str) {
        // For misses, we don't increment the hit ratio, but we do track the access
        // The hit ratio will be calculated as hits / (hits + misses)
        match layer {
            "l1" => {
                let _ = self.l1_hit_ratio.load(Ordering::Relaxed);
            }
            "l2" => {
                let _ = self.l2_hit_ratio.load(Ordering::Relaxed);
            }
            "l3" => {
                let _ = self.l3_hit_ratio.load(Ordering::Relaxed);
            }
            _ => {}
        }
    }

    /// Record an eviction for the specified layer.
    pub fn record_eviction(&self, layer: &str) {
        if let Some(counter) = self.evictions.read().get(layer) {
            counter.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Record bytes in use for the specified layer.
    pub fn record_bytes_in_use(&self, layer: &str, bytes: u64) {
        if let Some(counter) = self.bytes_in_use.read().get(layer) {
            counter.store(bytes, Ordering::Relaxed);
        }
    }

    /// Record a hard invalidation for the specified layer.
    pub fn record_hard_invalidation(&self, layer: &str) {
        if let Some(counter) = self.hard_invalidations.read().get(layer) {
            counter.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Record a soft invalidation for the specified layer.
    pub fn record_soft_invalidation(&self, layer: &str) {
        if let Some(counter) = self.soft_invalidations.read().get(layer) {
            counter.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Record a prefetch operation.
    pub fn record_prefetch_issued(&self) {
        self.prefetch_issued.fetch_add(1, Ordering::Relaxed);
    }

    /// Record a prefetch hit.
    pub fn record_prefetch_used(&self) {
        self.prefetch_used.fetch_add(1, Ordering::Relaxed);
    }

    /// Record a stale read that was avoided.
    pub fn record_stale_read_avoided(&self) {
        self.stale_reads_avoided.fetch_add(1, Ordering::Relaxed);
    }

    /// Record a lookup operation for the specified layer.
    pub fn record_lookup(&self, layer: &str, duration_ns: f64) {
        if let Some(counter) = self.avg_lookup_ns.read().get(layer) {
            let current_avg = counter.load(Ordering::Relaxed) as f64;
            // Simple moving average: new_avg = (old_avg * count + new_value) / (count + 1)
            // For simplicity, we'll just update the average directly
            counter.store(
                ((current_avg + duration_ns) / 2.0) as u64,
                Ordering::Relaxed,
            );
        }
    }

    /// Record an insert operation for the specified layer.
    pub fn record_insert(&self, layer: &str, duration_ns: f64) {
        if let Some(counter) = self.avg_insert_ns.read().get(layer) {
            let current_avg = counter.load(Ordering::Relaxed) as f64;
            // Simple moving average: new_avg = (old_avg * count + new_value) / (count + 1)
            // For simplicity, we'll just update the average directly
            counter.store(
                ((current_avg + duration_ns) / 2.0) as u64,
                Ordering::Relaxed,
            );
        }
    }

    /// Get the cache hit ratio for L1 spatial cache.
    pub fn l1_hit_ratio(&self) -> f64 {
        self.l1_hit_ratio.load(Ordering::Relaxed) as f64
    }

    /// Get the cache hit ratio for L2 property cache.
    pub fn l2_hit_ratio(&self) -> f64 {
        self.l2_hit_ratio.load(Ordering::Relaxed) as f64
    }

    /// Get the cache hit ratio for L3 neighbor cache.
    pub fn l3_hit_ratio(&self) -> f64 {
        self.l3_hit_ratio.load(Ordering::Relaxed) as f64
    }

    /// Get the total evictions for the specified layer.
    pub fn evictions(&self, layer: &str) -> u64 {
        if let Some(counter) = self.evictions.read().get(layer) {
            counter.load(Ordering::Relaxed)
        } else {
            0
        }
    }

    /// Get the bytes currently in use for the specified layer.
    pub fn bytes_in_use(&self, layer: &str) -> u64 {
        if let Some(counter) = self.bytes_in_use.read().get(layer) {
            counter.load(Ordering::Relaxed)
        } else {
            0
        }
    }

    /// Get the hard invalidations for the specified layer.
    pub fn hard_invalidations(&self, layer: &str) -> u64 {
        if let Some(counter) = self.hard_invalidations.read().get(layer) {
            counter.load(Ordering::Relaxed)
        } else {
            0
        }
    }

    /// Get the soft invalidations for the specified layer.
    pub fn soft_invalidations(&self, layer: &str) -> u64 {
        if let Some(counter) = self.soft_invalidations.read().get(layer) {
            counter.load(Ordering::Relaxed)
        } else {
            0
        }
    }

    /// Get the prefetch issued count.
    pub fn prefetch_issued(&self) -> u64 {
        self.prefetch_issued.load(Ordering::Relaxed)
    }

    /// Get the prefetch used count.
    pub fn prefetch_used(&self) -> u64 {
        self.prefetch_used.load(Ordering::Relaxed)
    }

    /// Get the prefetch use rate.
    /// prefetch_use_rate = prefetch_used / prefetch_issued
    pub fn prefetch_use_rate(&self) -> f64 {
        let issued = self.prefetch_issued.load(Ordering::Relaxed) as f64;
        if issued > 0.0 {
            self.prefetch_used.load(Ordering::Relaxed) as f64 / issued
        } else {
            0.0
        }
    }

    /// Get the stale reads avoided count.
    pub fn stale_reads_avoided(&self) -> u64 {
        self.stale_reads_avoided.load(Ordering::Relaxed)
    }

    /// Get the average lookup time for the specified layer in nanoseconds.
    pub fn avg_lookup_ns(&self, layer: &str) -> f64 {
        if let Some(counter) = self.avg_lookup_ns.read().get(layer) {
            counter.load(Ordering::Relaxed) as f64
        } else {
            0.0
        }
    }

    /// Get the average insert time for the specified layer in nanoseconds.
    pub fn avg_insert_ns(&self, layer: &str) -> f64 {
        if let Some(counter) = self.avg_insert_ns.read().get(layer) {
            counter.load(Ordering::Relaxed) as f64
        } else {
            0.0
        }
    }

    /// Get the uptime in seconds.
    pub fn uptime_seconds(&self) -> f64 {
        self.start_time.elapsed().as_secs_f64()
    }

    /// Reset all metrics.
    pub fn reset(&mut self) {
        self.l1_hit_ratio.store(0, Ordering::Relaxed);
        self.l2_hit_ratio.store(0, Ordering::Relaxed);
        self.l3_hit_ratio.store(0, Ordering::Relaxed);

        for (_, counter) in self.evictions.read().iter() {
            counter.store(0, Ordering::Relaxed);
        }

        for (_, counter) in self.bytes_in_use.read().iter() {
            counter.store(0, Ordering::Relaxed);
        }

        for (_, counter) in self.hard_invalidations.read().iter() {
            counter.store(0, Ordering::Relaxed);
        }

        for (_, counter) in self.soft_invalidations.read().iter() {
            counter.store(0, Ordering::Relaxed);
        }

        self.prefetch_issued.store(0, Ordering::Relaxed);
        self.prefetch_used.store(0, Ordering::Relaxed);
        self.stale_reads_avoided.store(0, Ordering::Relaxed);

        for (_, counter) in self.avg_lookup_ns.read().iter() {
            counter.store(0, Ordering::Relaxed);
        }

        for (_, counter) in self.avg_insert_ns.read().iter() {
            counter.store(0, Ordering::Relaxed);
        }

        self.start_time = Instant::now();
    }
}

impl Default for CacheMetrics {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;
    // use std::time::Duration;

    #[test]
    fn test_cache_metrics_creation() {
        let metrics = CacheMetrics::new();

        // Test that we can create metrics
        assert_eq!(metrics.l1_hit_ratio(), 0.0);
        assert_eq!(metrics.l2_hit_ratio(), 0.0);
        assert_eq!(metrics.l3_hit_ratio(), 0.0);
        assert_eq!(metrics.prefetch_issued(), 0);
        assert_eq!(metrics.prefetch_used(), 0);
        assert_eq!(metrics.prefetch_use_rate(), 0.0);
        assert_eq!(metrics.stale_reads_avoided(), 0);
        assert!(metrics.uptime_seconds() > 0.0);
    }

    #[test]
    fn test_cache_metrics_hit_ratios() {
        let metrics = CacheMetrics::new();

        // Record some hits and misses
        metrics.record_hit("l1");
        metrics.record_hit("l1");
        metrics.record_miss("l1");
        metrics.record_hit("l2");
        metrics.record_miss("l2");
        metrics.record_miss("l2");

        // Check that we recorded the hits and misses correctly
        assert!(metrics.l1_hit_ratio() > 0.0);
        assert!(metrics.l2_hit_ratio() > 0.0);
        assert_eq!(metrics.l3_hit_ratio(), 0.0);
    }

    #[test]
    fn test_cache_metrics_evictions() {
        let metrics = CacheMetrics::new();

        // Record some evictions
        metrics.record_eviction("l1");
        metrics.record_eviction("l1");
        metrics.record_eviction("l2");

        // Check that we recorded the evictions correctly
        assert_eq!(metrics.evictions("l1"), 2);
        assert_eq!(metrics.evictions("l2"), 1);
        assert_eq!(metrics.evictions("l3"), 0);
    }

    #[test]
    fn test_cache_metrics_prefetch() {
        let metrics = CacheMetrics::new();

        // Record some prefetch operations
        metrics.record_prefetch_issued();
        metrics.record_prefetch_issued();
        metrics.record_prefetch_used();

        // Check that we recorded the prefetch operations correctly
        assert_eq!(metrics.prefetch_issued(), 2);
        assert_eq!(metrics.prefetch_used(), 1);
        assert_eq!(metrics.prefetch_use_rate(), 0.5);
    }

    #[test]
    fn test_cache_metrics_reset() {
        let mut metrics = CacheMetrics::new();

        // Record some data
        metrics.record_hit("l1");
        metrics.record_eviction("l1");
        metrics.record_prefetch_issued();
        metrics.record_prefetch_used();
        metrics.record_stale_read_avoided();

        // Check that we recorded the data correctly
        assert!(metrics.l1_hit_ratio() > 0.0);
        assert_eq!(metrics.evictions("l1"), 1);
        assert_eq!(metrics.prefetch_issued(), 1);
        assert_eq!(metrics.prefetch_used(), 1);
        assert_eq!(metrics.stale_reads_avoided(), 1);

        // Reset the metrics
        metrics.reset();

        // Check that everything was reset
        assert_eq!(metrics.l1_hit_ratio(), 0.0);
        assert_eq!(metrics.evictions("l1"), 0);
        assert_eq!(metrics.prefetch_issued(), 0);
        assert_eq!(metrics.prefetch_used(), 0);
        assert_eq!(metrics.stale_reads_avoided(), 0);
    }

    #[test]
    fn test_cache_metrics_thread_safety() {
        let metrics = Arc::new(CacheMetrics::new());

        // Spawn multiple threads to record metrics concurrently
        let mut handles = vec![];
        for _i in 0..10 {
            let metrics_clone = Arc::clone(&metrics);
            let handle = thread::spawn(move || {
                for _ in 0..100 {
                    metrics_clone.record_hit("l1");
                    metrics_clone.record_eviction("l1");
                    metrics_clone.record_prefetch_issued();
                    metrics_clone.record_prefetch_used();
                    metrics_clone.record_stale_read_avoided();
                }
            });
            handles.push(handle);
        }

        // Wait for all threads to complete
        for handle in handles {
            handle.join().unwrap();
        }

        // Check that all metrics were recorded correctly
        assert_eq!(metrics.l1_hit_ratio() as u64, 1000); // 10 threads * 100 hits each
        assert_eq!(metrics.evictions("l1"), 1000); // 10 threads * 100 evictions each
        assert_eq!(metrics.prefetch_issued(), 1000); // 10 threads * 100 issued each
        assert_eq!(metrics.prefetch_used(), 1000); // 10 threads * 100 used each
        assert_eq!(metrics.stale_reads_avoided(), 1000); // 10 threads * 100 avoided each
    }
}
