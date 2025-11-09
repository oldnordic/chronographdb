//! Eviction policy implementation for GeoGraphDB cache.
//!
//! This module provides the hybrid LRU/LFU eviction policy with temporal decay
//! for the cache system. It scores entries based on frequency and recency
//! to determine which entries to evict when the cache is full.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Hybrid LRU/LFU eviction policy with temporal decay.
///
/// For each entry: score = freq_weight * log1p(access_count) + recency_weight / (1 + age_epochs)
/// age_epochs = (current_epoch - last_access_epoch)
/// Decay happens naturally as age_epochs grows.
pub struct EvictionPolicy {
    /// Frequency weight for scoring (0.0 to 1.0).
    freq_weight: f64,
    /// Recency weight for scoring (0.0 to 1.0).
    recency_weight: f64,
    /// Half-life for temporal decay in epochs.
    decay_halflife_epochs: u64,
    /// Current epoch for scoring.
    current_epoch: AtomicU64,
}

impl EvictionPolicy {
    /// Create a new eviction policy with the specified parameters.
    pub fn new(freq_weight: f64, recency_weight: f64, decay_halflife_epochs: u64) -> Self {
        // Normalize weights to sum to 1.0
        let total_weight = freq_weight + recency_weight;
        let freq_weight = if total_weight > 0.0 {
            freq_weight / total_weight
        } else {
            0.5
        };
        let recency_weight = if total_weight > 0.0 {
            recency_weight / total_weight
        } else {
            0.5
        };

        Self {
            freq_weight,
            recency_weight,
            decay_halflife_epochs,
            current_epoch: AtomicU64::new(1), // Start from 1 to reserve 0 as invalid
        }
    }

    /// Calculate the score for an entry based on its access count and last access time.
    ///
    /// score = freq_weight * log1p(access_count) + recency_weight / (1 + age_epochs)
    pub fn score(&self, access_count: u64, last_access_epoch: u64, creation_epoch: u64) -> f64 {
        let current_epoch = self.current_epoch.load(Ordering::Relaxed);

        // Calculate frequency component
        let access_count_f64 = access_count as f64;
        let freq_score = self.freq_weight * access_count_f64.ln_1p();

        // Calculate recency component
        let age_epochs = current_epoch.saturating_sub(last_access_epoch) as f64;
        let recency_score = self.recency_weight / (1.0 + age_epochs);

        // Apply temporal decay based on creation age
        let creation_age_epochs = current_epoch.saturating_sub(creation_epoch) as f64;
        let decay_factor = 0.5f64.powf(creation_age_epochs / self.decay_halflife_epochs as f64);

        (freq_score + recency_score) * decay_factor
    }

    /// Determine if an entry should be evicted based on its score.
    ///
    /// Returns true if the entry should be evicted.
    pub fn should_evict(
        &self,
        access_count: u64,
        last_access_epoch: u64,
        creation_epoch: u64,
        threshold: f64,
    ) -> bool {
        let score = self.score(access_count, last_access_epoch, creation_epoch);
        score < threshold
    }

    /// Advance the current epoch.
    pub fn advance_epoch(&self) {
        self.current_epoch.fetch_add(1, Ordering::Relaxed);
    }

    /// Get the current epoch.
    pub fn current_epoch(&self) -> u64 {
        self.current_epoch.load(Ordering::Relaxed)
    }

    /// Set the current epoch.
    pub fn set_current_epoch(&self, epoch: u64) {
        self.current_epoch.store(epoch, Ordering::Relaxed);
    }

    /// Get the frequency weight.
    pub fn freq_weight(&self) -> f64 {
        self.freq_weight
    }

    /// Get the recency weight.
    pub fn recency_weight(&self) -> f64 {
        self.recency_weight
    }

    /// Get the decay half-life in epochs.
    pub fn decay_halflife_epochs(&self) -> u64 {
        self.decay_halflife_epochs
    }

    /// Set the frequency weight.
    pub fn set_freq_weight(&mut self, weight: f64) {
        self.freq_weight = weight;
    }

    /// Set the recency weight.
    pub fn set_recency_weight(&mut self, weight: f64) {
        self.recency_weight = weight;
    }

    /// Set the decay half-life in epochs.
    pub fn set_decay_halflife_epochs(&mut self, halflife: u64) {
        self.decay_halflife_epochs = halflife;
    }

    /// Normalize the weights to sum to 1.0.
    pub fn normalize_weights(&mut self) {
        let total_weight = self.freq_weight + self.recency_weight;
        if total_weight > 0.0 {
            self.freq_weight /= total_weight;
            self.recency_weight /= total_weight;
        } else {
            self.freq_weight = 0.5;
            self.recency_weight = 0.5;
        }
    }
}

/// Entry metadata for scoring and eviction.
#[derive(Debug, Clone)]
pub struct EntryMetadata {
    /// Access count for LFU scoring.
    pub access_count: u64,
    /// Last access epoch for LRU scoring.
    pub last_access_epoch: u64,
    /// Creation epoch for temporal decay.
    pub creation_epoch: u64,
    /// Approximate size in bytes for capacity management.
    pub size_bytes: usize,
}

impl EntryMetadata {
    /// Create new entry metadata.
    pub fn new(
        access_count: u64,
        last_access_epoch: u64,
        creation_epoch: u64,
        size_bytes: usize,
    ) -> Self {
        Self {
            access_count,
            last_access_epoch,
            creation_epoch,
            size_bytes,
        }
    }

    /// Create entry metadata for a new entry.
    pub fn new_entry(size_bytes: usize) -> Self {
        let current_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(1);

        Self {
            access_count: 1, // Initial access
            last_access_epoch: current_epoch,
            creation_epoch: current_epoch,
            size_bytes,
        }
    }

    /// Record an access to this entry.
    pub fn record_access(&mut self) {
        self.access_count += 1;
        self.last_access_epoch = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(self.last_access_epoch + 1);
    }

    /// Get the size in bytes.
    pub fn size_bytes(&self) -> usize {
        self.size_bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_eviction_policy_creation() {
        let policy = EvictionPolicy::new(0.7, 0.3, 1000);

        // Test that weights are normalized
        assert!((policy.freq_weight() + policy.recency_weight() - 1.0).abs() < 1e-9);
        assert_eq!(policy.decay_halflife_epochs(), 1000);
        assert_eq!(policy.current_epoch(), 1);
    }

    #[test]
    fn test_eviction_policy_scoring() {
        let policy = EvictionPolicy::new(0.7, 0.3, 1000);

        // Advance epoch to 150 so we can test with meaningful ages
        policy.set_current_epoch(150);

        // Test scoring with different access counts and ages
        let score1 = policy.score(1, 149, 1); // 1 access, age=1 (very recent)
        let score2 = policy.score(10, 149, 1); // 10 accesses, age=1 (very recent)
        let score3 = policy.score(1, 50, 1); // 1 access, age=100 (old)

        // More accesses should lead to higher score
        assert!(score2 > score1);

        // More recent access should lead to higher score
        assert!(score1 > score3);
    }

    #[test]
    fn test_eviction_policy_epoch_advancement() {
        let policy = EvictionPolicy::new(0.7, 0.3, 1000);

        let initial_epoch = policy.current_epoch();
        policy.advance_epoch();
        assert_eq!(policy.current_epoch(), initial_epoch + 1);

        policy.set_current_epoch(100);
        assert_eq!(policy.current_epoch(), 100);
    }

    #[test]
    fn test_entry_metadata_creation() {
        let metadata = EntryMetadata::new_entry(1024);

        // Test that we got reasonable values
        assert_eq!(metadata.access_count, 1);
        assert_eq!(metadata.size_bytes(), 1024);
        assert!(metadata.last_access_epoch > 0);
        assert!(metadata.creation_epoch > 0);
        assert_eq!(metadata.last_access_epoch, metadata.creation_epoch);
    }

    #[test]
    fn test_entry_metadata_access_recording() {
        let mut metadata = EntryMetadata::new(5, 100, 50, 2048);

        // Test initial values
        assert_eq!(metadata.access_count, 5);
        assert_eq!(metadata.last_access_epoch, 100);
        assert_eq!(metadata.creation_epoch, 50);
        assert_eq!(metadata.size_bytes(), 2048);

        // Record an access
        metadata.record_access();

        // Test updated values
        assert_eq!(metadata.access_count, 6);
        assert!(metadata.last_access_epoch >= 100);
        assert_eq!(metadata.creation_epoch, 50);
        assert_eq!(metadata.size_bytes(), 2048);
    }

    #[test]
    fn test_eviction_policy_weight_normalization() {
        let mut policy = EvictionPolicy::new(1.4, 0.6, 1000);

        // Test that weights are normalized
        policy.normalize_weights();
        assert!((policy.freq_weight() + policy.recency_weight() - 1.0).abs() < 1e-9);
        assert_eq!(policy.freq_weight(), 0.7); // 1.4 / (1.4 + 0.6)
        assert_eq!(policy.recency_weight(), 0.3); // 0.6 / (1.4 + 0.6)
    }

    #[test]
    fn test_eviction_policy_zero_weights() {
        let policy = EvictionPolicy::new(0.0, 0.0, 1000);

        // Test that zero weights are normalized to equal weights
        assert_eq!(policy.freq_weight(), 0.5);
        assert_eq!(policy.recency_weight(), 0.5);
    }
}
