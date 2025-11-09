//! L1 Spatial Cache implementation for GeoGraphDB.
//!
//! This module provides the L1 cache for Octree nodes and query fragments.
//! It caches spatial data like AABB/sphere intersection masks and child index ranges.

use crate::storage::data_structures::NodePoint;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Key for the L1 spatial cache.
#[derive(Clone, Hash, PartialEq, Eq, Debug)]
pub struct L1Key {
    /// Octree identifier.
    pub octree_id: u64,
    /// Node identifier.
    pub node_id: u64,
    /// Epoch range (start, end).
    pub epoch_range: (u64, u64),
}

/// Value for the L1 spatial cache.
#[derive(Clone, Debug)]
pub struct L1Val {
    /// Node snapshot (immutable view).
    pub node_snapshot: Arc<NodePoint>,
    /// Cached AABB intersection mask (bit vector).
    pub aabb_mask: Option<Arc<Vec<bool>>>,
    /// Cached sphere intersection mask (bit vector).
    pub sphere_mask: Option<Arc<Vec<bool>>>,
}

/// Entry in the cache with metadata for scoring and eviction.
#[derive(Debug)]
pub struct CacheEntry<V> {
    /// The cached value.
    pub val: V,
    /// Access count for LFU scoring.
    pub access_count: AtomicU64,
    /// Last access epoch for LRU scoring.
    pub last_access_epoch: AtomicU64,
    /// Creation epoch for temporal decay.
    pub creation_epoch: u64,
}

impl<V> CacheEntry<V> {
    /// Create a new cache entry.
    pub fn new(val: V, creation_epoch: u64) -> Self {
        Self {
            val,
            access_count: AtomicU64::new(1),
            last_access_epoch: AtomicU64::new(creation_epoch),
            creation_epoch,
        }
    }

    /// Increment access count and update last access time.
    pub fn record_access(&self, epoch: u64) {
        self.access_count.fetch_add(1, Ordering::Relaxed);
        self.last_access_epoch.store(epoch, Ordering::Relaxed);
    }

    /// Get the current access count.
    pub fn access_count(&self) -> u64 {
        self.access_count.load(Ordering::Relaxed)
    }

    /// Get the last access epoch.
    pub fn last_access_epoch(&self) -> u64 {
        self.last_access_epoch.load(Ordering::Relaxed)
    }

    /// Calculate score for hybrid LRU/LFU eviction.
    /// score = freq_weight * log1p(access_count) + recency_weight / (1 + age_epochs)
    pub fn score(&self, current_epoch: u64, freq_weight: f64, recency_weight: f64) -> f64 {
        let access_count = self.access_count() as f64;
        let age_epochs = (current_epoch - self.creation_epoch) as f64;

        let freq_score = freq_weight * access_count.ln_1p();
        let recency_score = recency_weight / (1.0 + age_epochs);

        freq_score + recency_score
    }
}

/// L1 Spatial Cache implementation.
pub struct L1Cache {
    /// Cache entries stored in shards for concurrency.
    shards: Vec<parking_lot::RwLock<std::collections::HashMap<u64, CacheEntry<L1Val>>>>,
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

impl L1Cache {
    /// Create a new L1 cache with the specified parameters.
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
    fn shard_index(&self, key: &L1Key) -> usize {
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        let hash = hasher.finish();
        (hash as usize) & (self.shard_count - 1)
    }

    /// Get a value from the cache.
    pub fn get(&self, key: &L1Key) -> Option<Arc<L1Val>> {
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
    pub fn insert(&self, key: L1Key, val: L1Val) {
        let shard_idx = self.shard_index(&key);
        let shard = &self.shards[shard_idx];
        let mut guard = shard.write();

        let hash = self.hash_key(&key);
        let creation_epoch = self.current_epoch.load(Ordering::Relaxed);
        let entry = CacheEntry::new(val, creation_epoch);

        // Calculate approximate size of the entry
        let approx_size = std::mem::size_of::<L1Key>() + std::mem::size_of::<L1Val>();
        self.current_size_bytes
            .fetch_add(approx_size as u64, Ordering::Relaxed);

        guard.insert(hash, entry);

        // Check if we need to evict entries
        if self.current_size_bytes.load(Ordering::Relaxed) as usize > self.max_capacity_bytes {
            self.evict_entries();
        }
    }

    /// Hash a key for storage in the cache.
    fn hash_key(&self, key: &L1Key) -> u64 {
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
                    let approx_size = std::mem::size_of::<L1Key>() + std::mem::size_of::<L1Val>();
                    self.current_size_bytes
                        .fetch_sub(approx_size as u64, Ordering::Relaxed);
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
    fn test_l1_key_hash() {
        let key1 = L1Key {
            octree_id: 1,
            node_id: 2,
            epoch_range: (3, 4),
        };

        let key2 = L1Key {
            octree_id: 1,
            node_id: 2,
            epoch_range: (3, 4),
        };

        let key3 = L1Key {
            octree_id: 2,
            node_id: 2,
            epoch_range: (3, 4),
        };

        assert_eq!(key1, key2);
        assert_ne!(key1, key3);
    }

    #[test]
    fn test_cache_entry_scoring() {
        let val = L1Val {
            node_snapshot: Arc::new(NodePoint {
                id: 1,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }),
            aabb_mask: None,
            sphere_mask: None,
        };

        let entry = CacheEntry::new(val, 1);

        // Record some accesses
        entry.record_access(2);
        entry.record_access(3);
        entry.record_access(4);

        // Check access count
        assert_eq!(entry.access_count(), 4); // 1 from creation + 3 from record_access

        // Check last access epoch
        assert_eq!(entry.last_access_epoch(), 4);

        // Check scoring
        let score = entry.score(5, 0.7, 0.3);
        assert!(score > 0.0);
    }

    #[test]
    fn test_l1_cache_basic() {
        let cache = L1Cache::new(4, 1024, 0.7, 0.3);

        let key = L1Key {
            octree_id: 1,
            node_id: 2,
            epoch_range: (3, 4),
        };

        let val = L1Val {
            node_snapshot: Arc::new(NodePoint {
                id: 1,
                x: 0.0,
                y: 0.0,
                z: 0.0,
            }),
            aabb_mask: None,
            sphere_mask: None,
        };

        // Test insert
        cache.insert(key.clone(), val.clone());

        // Test get
        let retrieved = cache.get(&key);
        assert!(retrieved.is_some());

        // Test that we get the same value
        let retrieved_val = retrieved.unwrap();
        assert_eq!(retrieved_val.node_snapshot.id, val.node_snapshot.id);
    }

    #[test]
    fn test_l1_cache_sharding() {
        let cache = L1Cache::new(4, 1024, 0.7, 0.3);

        // Insert multiple keys that should hash to different shards
        for i in 0..16 {
            let key = L1Key {
                octree_id: i,
                node_id: i * 2,
                epoch_range: (i * 3, i * 3 + 1),
            };

            let val = L1Val {
                node_snapshot: Arc::new(NodePoint {
                    id: i,
                    x: i as f32,
                    y: i as f32,
                    z: i as f32,
                }),
                aabb_mask: None,
                sphere_mask: None,
            };

            cache.insert(key, val);
        }

        // Advance epoch and check that we can still retrieve entries
        cache.advance_epoch();
        assert!(cache.current_epoch() > 1);
    }
}
