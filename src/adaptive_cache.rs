//! Adaptive Cache System for GeoGraphDB
//!
//! Implements a multi-tier cache with hot/cold segmentation, predictive warming,
//! and adaptive eviction policies based on workload classification.

use crate::telemetry::{Metrics, GLOBAL_TELEMETRY};
use crate::workload_profiler::{EvictionPolicy, GLOBAL_WORKLOAD_PROFILER};
use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, SystemTime};

// Cache statistics and metrics
#[derive(Debug)]
pub struct CacheStats {
    pub hits: AtomicU64,
    pub misses: AtomicU64,
    pub evictions: AtomicU64,
    pub current_size: AtomicUsize,
    pub max_size: AtomicUsize, // Changed to AtomicUsize to allow updates
}

impl CacheStats {
    pub fn new(max_size: usize) -> Self {
        CacheStats {
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
            evictions: AtomicU64::new(0),
            current_size: AtomicUsize::new(0),
            max_size: AtomicUsize::new(max_size),
        }
    }

    pub fn hit_ratio(&self) -> f64 {
        let hits = self.hits.load(Ordering::Relaxed);
        let misses = self.misses.load(Ordering::Relaxed);
        let total = hits + misses;
        if total > 0 {
            hits as f64 / total as f64
        } else {
            0.0
        }
    }

    pub fn current_size(&self) -> usize {
        self.current_size.load(Ordering::Relaxed)
    }

    pub fn max_size(&self) -> usize {
        self.max_size.load(Ordering::Relaxed)
    }

    pub fn set_max_size(&self, new_size: usize) {
        self.max_size.store(new_size, Ordering::Relaxed);
    }
}

/// Cache entry with access frequency and timestamp
#[derive(Debug, Clone)]
pub struct CacheEntry<T> {
    pub value: T,
    pub access_count: u64,
    pub last_access: SystemTime,
    pub access_times: VecDeque<SystemTime>,
    pub frequency: f64, // Access frequency in accesses per second
}

impl<T> CacheEntry<T> {
    pub fn new(value: T) -> Self {
        let now = SystemTime::now();
        let mut access_times = VecDeque::new();
        access_times.push_back(now);

        CacheEntry {
            value,
            access_count: 1,
            last_access: now,
            access_times,
            frequency: 0.0,
        }
    }

    pub fn access(&mut self, now: SystemTime) {
        self.access_count += 1;
        self.last_access = now;
        self.access_times.push_back(now);

        // Keep only recent accesses within a time window to calculate frequency
        let cutoff = now.checked_sub(Duration::from_secs(60)).unwrap_or(now);
        while let Some(earliest) = self.access_times.front() {
            if *earliest < cutoff {
                self.access_times.pop_front();
            } else {
                break;
            }
        }

        // Calculate frequency: accesses per second in the recent window
        if let (Some(oldest), Some(newest)) = (self.access_times.front(), self.access_times.back())
        {
            let window_duration = match newest.duration_since(*oldest) {
                Ok(duration) => duration.as_secs_f64().max(1.0),
                Err(_) => 1.0,
            };
            self.frequency = self.access_times.len() as f64 / window_duration;
        } else {
            self.frequency = 0.0;
        }
    }

    /// Predict future accesses using exponential moving average
    pub fn predict_frequency(&self) -> f64 {
        // This could be enhanced with more sophisticated prediction algorithms
        // For now, return the current frequency with some smoothing
        self.frequency
    }
}

/// Adaptive cache with hot/cold tiering
pub struct AdaptiveCache<K, V> {
    hot_cache: Arc<Mutex<HashMap<K, CacheEntry<V>>>>,
    cold_cache: Arc<Mutex<HashMap<K, CacheEntry<V>>>>,
    stats: Arc<CacheStats>,
    eviction_policy: EvictionPolicy,
    hot_ratio: f64,          // Percentage of cache allocated to hot items
    access_window: Duration, // Window for frequency calculations
}

impl<K, V> AdaptiveCache<K, V>
where
    K: Eq + Hash + Clone + std::fmt::Debug,
    V: Clone,
{
    pub fn new(max_size: usize, eviction_policy: EvictionPolicy) -> Self {
        let hot_ratio = 0.7; // 70% for hot items by default
        let stats = Arc::new(CacheStats::new(max_size));

        AdaptiveCache {
            hot_cache: Arc::new(Mutex::new(HashMap::new())),
            cold_cache: Arc::new(Mutex::new(HashMap::new())),
            stats,
            eviction_policy,
            hot_ratio,
            access_window: Duration::from_secs(60),
        }
    }

    /// Get an item from the cache
    pub fn get(&self, key: &K) -> Option<V> {
        let now = SystemTime::now();
        let mut hot_cache = self.hot_cache.lock().unwrap();

        // First check the hot cache
        if let Some(entry) = hot_cache.get_mut(key) {
            entry.access(now);
            self.stats.hits.fetch_add(1, Ordering::Relaxed);
            GLOBAL_TELEMETRY.record_cache_hit();
            return Some(entry.value.clone());
        }

        drop(hot_cache);

        // Then check the cold cache
        let mut cold_cache = self.cold_cache.lock().unwrap();
        if let Some(mut entry) = cold_cache.remove(key) {
            entry.access(now);
            let value_clone = entry.value.clone(); // Clone the value before any moves

            // If access frequency is high enough, promote to hot cache
            if entry.frequency > 0.5 || entry.predict_frequency() > 0.5 {
                // Threshold could be adaptive
                let current_hot_size = self.hot_cache.lock().unwrap().len();
                let max_hot_size = (self.stats.max_size() as f64 * self.hot_ratio) as usize;

                if current_hot_size < max_hot_size {
                    self.hot_cache.lock().unwrap().insert(key.clone(), entry);
                    self.stats.hits.fetch_add(1, Ordering::Relaxed);
                    GLOBAL_TELEMETRY.record_cache_hit();
                    return Some(value_clone);
                } else {
                    // Evict a hot item to make room (implementing LRU for simplicity)
                    self.evict_hot_cache();
                    self.hot_cache.lock().unwrap().insert(key.clone(), entry);
                    self.stats.hits.fetch_add(1, Ordering::Relaxed);
                    GLOBAL_TELEMETRY.record_cache_hit();
                    return Some(value_clone);
                }
            } else {
                // Put back in cold cache with updated access info
                cold_cache.insert(key.clone(), entry);
                self.stats.hits.fetch_add(1, Ordering::Relaxed);
                GLOBAL_TELEMETRY.record_cache_hit();
                return Some(value_clone);
            }
        }

        // Item not found
        self.stats.misses.fetch_add(1, Ordering::Relaxed);
        GLOBAL_TELEMETRY.record_cache_miss();
        None
    }

    /// Insert an item into the cache
    pub fn insert(&self, key: K, value: V) {
        let now = SystemTime::now();
        let entry = CacheEntry::new(value);
        let item_count = 1; // For a single item

        let mut hot_cache = self.hot_cache.lock().unwrap();
        let max_hot_size = (self.stats.max_size() as f64 * self.hot_ratio) as usize;

        if hot_cache.len() < max_hot_size {
            hot_cache.insert(key, entry);
            self.stats
                .current_size
                .fetch_add(item_count, Ordering::Relaxed);
        } else {
            drop(hot_cache);
            let mut cold_cache = self.cold_cache.lock().unwrap();
            cold_cache.insert(key, entry);
            self.stats
                .current_size
                .fetch_add(item_count, Ordering::Relaxed);

            // Check if we need to evict
            let current_size = self.stats.current_size.load(Ordering::Relaxed);
            if current_size > self.stats.max_size() {
                self.evict_lru();
            }
        }
    }

    /// Pre-warm the cache based on access patterns
    pub fn pre_warm(&self, _keys: Vec<(K, f64)>) { // (key, predicted_access_frequency) - not used directly in this generic implementation
                                                   // For a generic implementation, pre-warming would need to be handled differently
                                                   // depending on the specific use case. For now, this is a placeholder.
                                                   // In a real implementation, the caller would need to provide values for the keys,
                                                   // or use a different approach for pre-warming.
    }

    /// Adjust cache configuration based on workload classification
    pub fn adapt_to_workload(&mut self) {
        if let Ok(profiler) = GLOBAL_WORKLOAD_PROFILER.lock() {
            let policy = profiler.suggest_cache_policy();

            // Adjust hot/cold ratio based on workload
            self.hot_ratio = policy.cache_size_multiplier.clamp(0.1, 0.9);
            self.eviction_policy = policy.eviction_policy.clone();
        }

        // Update cache size based on system metrics
        let metrics = Metrics::sample();
        let base_size = self.stats.max_size();
        let memory_pressure =
            1.0 - (metrics.memory_used_bytes as f64 / metrics.memory_total_bytes as f64);

        // Decrease cache size under high memory pressure
        if memory_pressure < 0.2 {
            self.stats.set_max_size((base_size as f64 * 0.5) as usize);
        } else if memory_pressure < 0.4 {
            self.stats.set_max_size((base_size as f64 * 0.75) as usize);
        }
    }

    /// Get cache statistics
    pub fn stats(&self) -> (u64, u64, f64) {
        let hits = self.stats.hits.load(Ordering::Relaxed);
        let misses = self.stats.misses.load(Ordering::Relaxed);
        let hit_ratio = self.stats.hit_ratio();
        (hits, misses, hit_ratio)
    }

    /// Evict items based on the configured policy
    fn evict_hot_cache(&self) {
        let mut hot_cache = self.hot_cache.lock().unwrap();
        if hot_cache.is_empty() {
            return;
        }

        match self.eviction_policy {
            EvictionPolicy::LRU => {
                // For LRU, find the oldest accessed item
                let mut oldest_key = None;
                let mut oldest_time = SystemTime::now();

                for (key, entry) in hot_cache.iter() {
                    if entry.last_access < oldest_time {
                        oldest_time = entry.last_access;
                        oldest_key = Some(key.clone());
                    }
                }

                if let Some(key) = oldest_key {
                    hot_cache.remove(&key);
                    self.stats.evictions.fetch_add(1, Ordering::Relaxed);
                    self.stats.current_size.fetch_sub(1, Ordering::Relaxed);

                    // Move to cold cache?
                    // For now, just evict completely
                }
            }
            EvictionPolicy::LFU => {
                // For LFU, find the least frequently accessed item
                let mut least_frequent_key = None;
                let mut least_frequency = u64::MAX;

                for (key, entry) in hot_cache.iter() {
                    if entry.access_count < least_frequency {
                        least_frequency = entry.access_count;
                        least_frequent_key = Some(key.clone());
                    }
                }

                if let Some(key) = least_frequent_key {
                    hot_cache.remove(&key);
                    self.stats.evictions.fetch_add(1, Ordering::Relaxed);
                    self.stats.current_size.fetch_sub(1, Ordering::Relaxed);
                }
            }
            EvictionPolicy::FIFO => {
                // FIFO - for this implementation, let's just pick any item
                let key_to_remove = hot_cache.keys().next().cloned();
                if let Some(key) = key_to_remove {
                    hot_cache.remove(&key);
                    self.stats.evictions.fetch_add(1, Ordering::Relaxed);
                    self.stats.current_size.fetch_sub(1, Ordering::Relaxed);
                }
            }
        }
    }

    fn evict_lru(&self) {
        // Simple LRU eviction from cold cache if it's full
        let mut cold_cache = self.cold_cache.lock().unwrap();
        if cold_cache.is_empty() {
            return;
        }

        let mut oldest_key = None;
        let mut oldest_time = SystemTime::now();

        for (key, entry) in cold_cache.iter() {
            if entry.last_access < oldest_time {
                oldest_time = entry.last_access;
                oldest_key = Some(key.clone());
            }
        }

        if let Some(key) = oldest_key {
            cold_cache.remove(&key);
            self.stats.evictions.fetch_add(1, Ordering::Relaxed);
            self.stats.current_size.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

// Global adaptive cache instance for nodes
pub static GLOBAL_NODE_CACHE: LazyLock<
    AdaptiveCache<u64, crate::storage::data_structures::NodeRec>,
> = LazyLock::new(|| {
    let cache_size = 10_000; // Base size, will be adjusted based on workload
    AdaptiveCache::new(cache_size, EvictionPolicy::LRU) // Initial policy
});

// Global adaptive cache instance for edges
pub static GLOBAL_EDGE_CACHE: LazyLock<
    AdaptiveCache<(u64, u64), crate::storage::data_structures::EdgeRec>,
> = LazyLock::new(|| {
    let cache_size = 50_000; // Base size for edges
    AdaptiveCache::new(cache_size, EvictionPolicy::LRU) // Initial policy
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cache_creation() {
        let cache: AdaptiveCache<u64, String> = AdaptiveCache::new(100, EvictionPolicy::LRU);
        assert_eq!(cache.stats.max_size(), 100);
    }

    #[test]
    fn test_cache_insert_and_get() {
        let cache: AdaptiveCache<u64, String> = AdaptiveCache::new(100, EvictionPolicy::LRU);

        cache.insert(1, "value1".to_string());
        let result = cache.get(&1);

        assert_eq!(result, Some("value1".to_string()));
    }

    #[test]
    fn test_cache_hit_miss_stats() {
        let cache: AdaptiveCache<u64, String> = AdaptiveCache::new(100, EvictionPolicy::LRU);

        cache.insert(1, "value1".to_string());
        cache.get(&1); // Should be a hit
        cache.get(&2); // Should be a miss

        let (hits, misses, _) = cache.stats();
        assert_eq!(hits, 1);
        assert_eq!(misses, 1);
    }

    #[test]
    #[test]
    fn test_cache_entry_frequency() {
        let mut entry = CacheEntry::new("test_value".to_string());
        let now = SystemTime::now();

        // Access the entry multiple times
        for i in 0..10 {
            let later = now + Duration::from_millis(i * 100);
            entry.access(later);
        }

        // After multiple accesses in a short time, frequency should be high
        assert!(entry.frequency > 0.0);
    }
}
