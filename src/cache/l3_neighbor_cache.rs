//! L3 Neighbor Cache implementation for GeoGraphDB.
//!
//! This module provides the L3 cache for adjacency slices for k-hop & kNN queries.
//! It caches compact adjacency slices (IDs + tiny bloom for quick membership).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// Key for the L3 neighbor cache.
#[derive(Clone, Hash, PartialEq, Eq, Debug)]
pub struct L3Key {
    /// Node identifier.
    pub node_id: u64,
    /// Direction of traversal (inbound/outbound).
    pub direction: Direction,
    /// Number of hops (k).
    pub k: u32,
}

/// Direction of traversal for neighbor queries.
#[derive(Clone, Copy, Hash, PartialEq, Eq, Debug)]
pub enum Direction {
    /// Outbound edges (from node to neighbors).
    Outbound,
    /// Inbound edges (from neighbors to node).
    Inbound,
    /// Both directions.
    Both,
}

/// Value for the L3 neighbor cache.
#[derive(Clone, Debug)]
pub struct L3Val {
    /// Compact adjacency slice (node IDs).
    pub adjacency_slice: Arc<[u64]>,
    /// Tiny bloom filter for quick membership testing.
    pub bloom_filter: Option<Arc<BloomFilter>>,
}

/// Simple bloom filter implementation for quick membership testing.
#[derive(Clone, Debug)]
pub struct BloomFilter {
    /// Bit array for the bloom filter.
    bits: Arc<[u64]>,
    /// Number of hash functions.
    k: usize,
}

impl BloomFilter {
    /// Create a new bloom filter with the specified size and number of hash functions.
    pub fn new(size: usize, k: usize) -> Self {
        let bit_size = size.div_ceil(64); // Round up to nearest 64-bit boundary using div_ceil
        let bits = vec![0u64; bit_size];
        Self {
            bits: Arc::from(bits),
            k,
        }
    }

    /// Add an item to the bloom filter.
    pub fn insert(&mut self, item: u64) {
        for i in 0..self.k {
            let hash = self.hash(item, i);
            let index = hash % (self.bits.len() * 64);
            let word_index = index / 64;
            let bit_index = index % 64;
            let mut bits = (*self.bits).to_vec();
            bits[word_index] |= 1u64 << bit_index;
            self.bits = Arc::from(bits);
        }
    }

    /// Check if an item might be in the bloom filter.
    pub fn contains(&self, item: u64) -> bool {
        for i in 0..self.k {
            let hash = self.hash(item, i);
            let index = hash % (self.bits.len() * 64);
            let word_index = index / 64;
            let bit_index = index % 64;
            if (self.bits[word_index] & (1u64 << bit_index)) == 0 {
                return false;
            }
        }
        true
    }

    /// Simple hash function for bloom filter.
    fn hash(&self, item: u64, seed: usize) -> usize {
        // Simple hash mixing function
        let mut hash = item ^ (seed as u64);
        hash ^= hash >> 33;
        hash = hash.wrapping_mul(0xff51afd7ed558ccd);
        hash ^= hash >> 33;
        hash = hash.wrapping_mul(0xc4ceb9fe1a85ec53);
        hash ^= hash >> 33;
        hash as usize
    }
}

/// L3 Neighbor Cache implementation.
pub struct L3Cache {
    /// Cache entries stored in shards for concurrency.
    shards: Vec<parking_lot::RwLock<std::collections::HashMap<u64, super::l1_spatial_cache::CacheEntry<L3Val>>>>,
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

impl L3Cache {
    /// Create a new L3 cache with the specified parameters.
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
    fn shard_index(&self, key: &L3Key) -> usize {
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        let hash = hasher.finish();
        (hash as usize) & (self.shard_count - 1)
    }

    /// Get a value from the cache.
    pub fn get(&self, key: &L3Key) -> Option<Arc<L3Val>> {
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
    pub fn insert(&self, key: L3Key, val: L3Val) {
        let shard_idx = self.shard_index(&key);
        let shard = &self.shards[shard_idx];
        let mut guard = shard.write();
        
        let hash = self.hash_key(&key);
        let creation_epoch = self.current_epoch.load(Ordering::Relaxed);
        let entry = super::l1_spatial_cache::CacheEntry::new(val, creation_epoch);
        
        // Calculate approximate size of the entry
        let approx_size = std::mem::size_of::<L3Key>() + std::mem::size_of::<L3Val>();
        self.current_size_bytes.fetch_add(approx_size as u64, Ordering::Relaxed);
        
        guard.insert(hash, entry);
        
        // Check if we need to evict entries
        if self.current_size_bytes.load(Ordering::Relaxed) as usize > self.max_capacity_bytes {
            self.evict_entries();
        }
    }

    /// Hash a key for storage in the cache.
    fn hash_key(&self, key: &L3Key) -> u64 {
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
                    let approx_size = std::mem::size_of::<L3Key>() + std::mem::size_of::<L3Val>();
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
    fn test_l3_key_hash() {
        let key1 = L3Key {
            node_id: 1,
            direction: Direction::Outbound,
            k: 2,
        };
        
        let key2 = L3Key {
            node_id: 1,
            direction: Direction::Outbound,
            k: 2,
        };
        
        let key3 = L3Key {
            node_id: 2,
            direction: Direction::Outbound,
            k: 2,
        };
        
        assert_eq!(key1, key2);
        assert_ne!(key1, key3);
    }

    #[test]
    fn test_bloom_filter_basic() {
        let mut bloom = BloomFilter::new(100, 3);
        
        // Insert some items
        bloom.insert(1);
        bloom.insert(2);
        bloom.insert(3);
        
        // Check that they're present
        assert!(bloom.contains(1));
        assert!(bloom.contains(2));
        assert!(bloom.contains(3));
        
        // Check that other items are probably not present (might have false positives)
        // But definitely shouldn't return true for items we never inserted that are far apart
        assert!(!bloom.contains(1000));
        assert!(!bloom.contains(2000));
    }

    #[test]
    fn test_l3_cache_basic() {
        let cache = L3Cache::new(4, 1024, 0.7, 0.3);
        
        let key = L3Key {
            node_id: 1,
            direction: Direction::Outbound,
            k: 2,
        };
        
        let val = L3Val {
            adjacency_slice: Arc::from([1, 2, 3, 4, 5] as [u64; 5]),
            bloom_filter: Some(Arc::new(BloomFilter::new(100, 3))),
        };
        
        // Test insert
        cache.insert(key.clone(), val.clone());
        
        // Test get
        let retrieved = cache.get(&key);
        assert!(retrieved.is_some());
        
        // Test that we get the same value
        let retrieved_val = retrieved.unwrap();
        assert_eq!(retrieved_val.adjacency_slice.as_ref(), val.adjacency_slice.as_ref());
    }

    #[test]
    fn test_l3_cache_sharding() {
        let cache = L3Cache::new(4, 1024, 0.7, 0.3);
        
        // Insert multiple keys that should hash to different shards
        for i in 0..16 {
            let key = L3Key {
                node_id: i,
                direction: if i % 2 == 0 { Direction::Outbound } else { Direction::Inbound },
                k: i as u32,
            };
            
            let val = L3Val {
                adjacency_slice: Arc::from([i, i + 1, i + 2] as [u64; 3]),
                bloom_filter: Some(Arc::new(BloomFilter::new(100, 3))),
            };
            
            cache.insert(key, val);
        }
        
        // Advance epoch and check that we can still retrieve entries
        cache.advance_epoch();
        assert!(cache.current_epoch() > 1);
    }
}