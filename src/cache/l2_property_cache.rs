//! L2 Property Cache implementation for GeoGraphDB.
//!
//! This module provides the L2 cache for columnar node/edge properties.
//! It enables zero-copy reads of property data.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// Key for the L2 property cache.
#[derive(Clone, Hash, PartialEq, Eq, Debug)]
pub struct L2Key {
    /// Entity identifier (node or edge ID).
    pub entity_id: u64,
    /// Property identifier.
    pub prop_id: u32,
    /// Version epoch.
    pub version_epoch: u64,
}

/// Value for the L2 property cache.
/// This is a generic type that can hold any property value.
#[derive(Clone, Debug)]
pub struct L2Val<T: Send + Sync + Clone + 'static> {
    /// Property slice (zero-copy).
    pub slice: Arc<[T]>,
    /// Filter bitmap for predicate-aware caching.
    pub filter_bitmap: Option<Arc<Vec<bool>>>,
}

/// L2 Property Cache implementation.
pub struct L2Cache<T: Send + Sync + Clone + 'static> {
    /// Cache entries stored in shards for concurrency.
    shards: Vec<parking_lot::RwLock<std::collections::HashMap<u64, super::l1_spatial_cache::CacheEntry<L2Val<T>>>>>,
    /// Number of shards (must be power of 2).
    shard_count: usize,
    /// Current epoch for cache operations.
    current_epoch: AtomicU64,
    /// Frequency weight for scoring.
    freq_weight: f64,
    /// Recency weight for scoring.
    recency_weight: f64,
    /// Maximum capacity in bytes.
    max_capacity_bytes: usize,
    /// Current size in bytes.
    current_size_bytes: AtomicU64,
}

impl<T: Send + Sync + Clone + 'static> L2Cache<T> {
    /// Create a new L2 cache with the specified parameters.
    pub fn new(
        shard_count: usize,
        max_capacity_bytes: usize,
        freq_weight: f64,
        recency_weight: f64,
    ) -> Self {
        // Ensure shard_count is a power of 2 for efficient modulo operations
        let shard_count = shard_count.next_power_of_two();
        
        let mut shards = Vec::with_capacity(shard_count);
        for _ in 0..shard_count {
            shards.push(parking_lot::RwLock::new(std::collections::HashMap::new()));
        }
        
        Self {
            shards,
            shard_count,
            current_epoch: AtomicU64::new(1), // Start from 1 to reserve 0 as invalid
            freq_weight,
            recency_weight,
            max_capacity_bytes,
            current_size_bytes: AtomicU64::new(0),
        }
    }

    /// Get the shard index for a key.
    fn shard_index(&self, key: &L2Key) -> usize {
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        let hash = hasher.finish();
        (hash as usize) & (self.shard_count - 1)
    }

    /// Get a value from the cache.
    pub fn get(&self, key: &L2Key) -> Option<Arc<L2Val<T>>> {
        let shard_idx = self.shard_index(key);
        let shard = &self.shards[shard_idx];
        let guard = shard.read();
        
        if let Some(entry) = guard.get(&self.hash_key(key)) {
            entry.record_access(self.current_epoch.load(Ordering::Relaxed));
            Some(Arc::new(entry.val.clone()))
        } else {
            None
        }
    }

    /// Insert a value into the cache.
    pub fn insert(&self, key: L2Key, val: L2Val<T>) {
        let shard_idx = self.shard_index(&key);
        let shard = &self.shards[shard_idx];
        let mut guard = shard.write();
        
        let hash = self.hash_key(&key);
        let creation_epoch = self.current_epoch.load(Ordering::Relaxed);
        let entry = super::l1_spatial_cache::CacheEntry::new(val, creation_epoch);
        
        // Calculate approximate size of the entry
        let approx_size = std::mem::size_of::<L2Key>() + std::mem::size_of::<L2Val<T>>();
        self.current_size_bytes.fetch_add(approx_size as u64, Ordering::Relaxed);
        
        guard.insert(hash, entry);
        
        // Check if we need to evict entries
        if self.current_size_bytes.load(Ordering::Relaxed) as usize > self.max_capacity_bytes {
            self.evict_entries();
        }
    }

    /// Hash a key for storage in the cache.
    fn hash_key(&self, key: &L2Key) -> u64 {
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        hasher.finish()
    }

    /// Evict entries based on scoring.
    fn evict_entries(&self) {
        let current_epoch = self.current_epoch.load(Ordering::Relaxed);
        
        // For simplicity, we'll just remove the lowest-scoring entry from each shard
        // In a production implementation, we would use a more sophisticated eviction strategy
        for shard in &self.shards {
            let mut guard = shard.write();
            if !guard.is_empty() {
                // Find the entry with the lowest score
                let mut min_score = f64::INFINITY;
                let mut min_key = None;
                
                for (key, entry) in guard.iter() {
                    let score = entry.score(current_epoch, self.freq_weight, self.recency_weight);
                    if score < min_score {
                        min_score = score;
                        min_key = Some(*key);
                    }
                }
                
                if let Some(key) = min_key {
                    guard.remove(&key);
                    // Approximate size reduction
                    let approx_size = std::mem::size_of::<L2Key>() + std::mem::size_of::<L2Val<T>>();
                    self.current_size_bytes.fetch_sub(approx_size as u64, Ordering::Relaxed);
                }
            }
        }
    }

    /// Advance the current epoch.
    pub fn advance_epoch(&self) {
        self.current_epoch.fetch_add(1, Ordering::Relaxed);
    }

    /// Get the current epoch.
    pub fn current_epoch(&self) -> u64 {
        self.current_epoch.load(Ordering::Relaxed)
    }

    /// Invalidate entries older than the specified epoch.
    pub fn invalidate_before(&self, epoch: u64) {
        for shard in &self.shards {
            let mut guard = shard.write();
            guard.retain(|_, entry| entry.creation_epoch >= epoch);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_l2_key_hash() {
        let key1 = L2Key {
            entity_id: 1,
            prop_id: 2,
            version_epoch: 3,
        };
        
        let key2 = L2Key {
            entity_id: 1,
            prop_id: 2,
            version_epoch: 3,
        };
        
        let key3 = L2Key {
            entity_id: 2,
            prop_id: 2,
            version_epoch: 3,
        };
        
        assert_eq!(key1, key2);
        assert_ne!(key1, key3);
    }

    #[test]
    fn test_l2_cache_basic() {
        let cache: L2Cache<i32> = L2Cache::new(4, 1024, 0.7, 0.3);
        
        let key = L2Key {
            entity_id: 1,
            prop_id: 2,
            version_epoch: 3,
        };
        
        let val = L2Val {
            slice: Arc::from([1, 2, 3, 4, 5] as [i32; 5]),
            filter_bitmap: None,
        };
        
        // Test insert
        cache.insert(key.clone(), val.clone());
        
        // Test get
        let retrieved = cache.get(&key);
        assert!(retrieved.is_some());
        
        // Test that we get the same value
        let retrieved_val = retrieved.unwrap();
        assert_eq!(retrieved_val.slice.as_ref(), val.slice.as_ref());
    }

    #[test]
    fn test_l2_cache_sharding() {
        let cache: L2Cache<f32> = L2Cache::new(4, 1024, 0.7, 0.3);
        
        // Insert multiple keys that should hash to different shards
        for i in 0..16 {
            let key = L2Key {
                entity_id: i,
                prop_id: i as u32,
                version_epoch: i * 2,
            };
            
            let val = L2Val {
                slice: Arc::from([i as f32, (i + 1) as f32, (i + 2) as f32]),
                filter_bitmap: None,
            };
            
            cache.insert(key, val);
        }
        
        // Advance epoch and check that we can still retrieve entries
        cache.advance_epoch();
        assert!(cache.current_epoch() > 1);
    }
}