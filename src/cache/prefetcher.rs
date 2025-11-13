//! Prefetcher implementation for GeoGraphDB.
//!
//! This module provides spatial heatmap prefetching to anticipate next octant(s).
//! It maintains per-octant access counters over sliding epochs and uses them
//! to prefetch top-K children based on (density, recent_hits).

use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// Spatial heatmap prefetcher.
///
/// Maintains per-octant access counters over sliding epochs and uses them
/// to prefetch top-K children based on (density, recent_hits).
pub struct Prefetcher {
    /// Per-octant access counters.
    octant_counters: RwLock<HashMap<u64, OctantCounter>>,
    /// Sliding window size for access counters.
    window_size: usize,
    /// Current epoch for prefetching.
    current_epoch: AtomicU64,
    /// Budget for prefetching in bytes per second.
    budget_bytes_per_sec: AtomicU64,
    /// Total prefetched items.
    total_prefetched: AtomicU64,
    /// Hits on prefetched items.
    hits_on_prefetched: AtomicU64,
}

/// Counter for an octant.
#[derive(Debug)]
struct OctantCounter {
    /// Octant identifier.
    octant_id: u64,
    /// Access counts over sliding window.
    access_counts: Vec<AtomicU64>,
    /// Current window index.
    current_window: AtomicUsize,
    /// Density of the octant.
    density: f64,
}

impl OctantCounter {
    /// Create a new octant counter.
    fn new(octant_id: u64, window_size: usize, density: f64) -> Self {
        let mut access_counts = Vec::with_capacity(window_size);
        for _ in 0..window_size {
            access_counts.push(AtomicU64::new(0));
        }

        Self {
            octant_id,
            access_counts,
            current_window: AtomicUsize::new(0),
            density,
        }
    }

    /// Record an access to this octant.
    fn record_access(&self, epoch: u64) {
        let window_index = (epoch as usize) % self.access_counts.len();
        self.access_counts[window_index].fetch_add(1, Ordering::Relaxed);
    }

    /// Get the total access count over the sliding window.
    fn total_access_count(&self) -> u64 {
        self.access_counts
            .iter()
            .map(|c| c.load(Ordering::Relaxed))
            .sum()
    }

    /// Get the recent access count (last few epochs).
    fn recent_access_count(&self, recent_epochs: usize) -> u64 {
        let window_len = self.access_counts.len();
        let current_window = self.current_window.load(Ordering::Relaxed);
        let mut count = 0;
        for i in 0..recent_epochs.min(window_len) {
            // Include current_window (i=0) and walk backwards
            let index = (current_window + window_len - i) % window_len;
            count += self.access_counts[index].load(Ordering::Relaxed);
        }
        count
    }

    /// Get the score for prefetching this octant.
    /// score = density * recent_hits
    fn prefetch_score(&self, recent_epochs: usize) -> f64 {
        let recent_hits = self.recent_access_count(recent_epochs) as f64;
        self.density * recent_hits
    }
}

impl Prefetcher {
    /// Create a new prefetcher with the specified parameters.
    pub fn new(window_size: usize, budget_bytes_per_sec: u64) -> Self {
        Self {
            octant_counters: RwLock::new(HashMap::new()),
            window_size,
            current_epoch: AtomicU64::new(1), // Start from 1 to reserve 0 as invalid
            budget_bytes_per_sec: AtomicU64::new(budget_bytes_per_sec),
            total_prefetched: AtomicU64::new(0),
            hits_on_prefetched: AtomicU64::new(0),
        }
    }

    /// Record an access to an octant.
    pub fn record_access(&self, octant_id: u64, density: f64) {
        let epoch = self.current_epoch.load(Ordering::Relaxed);

        // Get or create the octant counter
        {
            let counters = self.octant_counters.read();
            if let Some(counter) = counters.get(&octant_id) {
                counter.record_access(epoch);
                return;
            }
        }

        // Need to create a new counter
        {
            let mut counters = self.octant_counters.write();
            if let Some(counter) = counters.get(&octant_id) {
                // Someone else created it while we were waiting for the write lock
                counter.record_access(epoch);
            } else {
                let counter = OctantCounter::new(octant_id, self.window_size, density);
                counter.record_access(epoch);
                counters.insert(octant_id, counter);
            }
        }
    }

    /// Get the top-K octants to prefetch based on their scores.
    pub fn get_prefetch_candidates(&self, k: usize, recent_epochs: usize) -> Vec<(u64, f64)> {
        let counters = self.octant_counters.read();

        let mut candidates: Vec<(u64, f64)> = counters
            .iter()
            .map(|(id, counter)| (*id, counter.prefetch_score(recent_epochs)))
            .collect();

        // Sort by score descending
        candidates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

        // Take the top K
        candidates.truncate(k);

        candidates
    }

    /// Prefetch the top-K octants based on their scores.
    ///
    /// Returns the number of octants prefetched.
    pub fn prefetch_top_k(&self, k: usize, recent_epochs: usize) -> usize {
        let candidates = self.get_prefetch_candidates(k, recent_epochs);

        // In a real implementation, we would actually prefetch the data here
        // For now, we'll just record that we would have prefetched these octants
        let prefetched_count = candidates.len();
        self.total_prefetched
            .fetch_add(prefetched_count as u64, Ordering::Relaxed);

        prefetched_count
    }

    /// Record a hit on a prefetched octant.
    pub fn record_prefetch_hit(&self) {
        self.hits_on_prefetched.fetch_add(1, Ordering::Relaxed);
    }

    /// Get the prefetch use rate.
    /// prefetch_use_rate = hits_on_prefetched / total_prefetched
    pub fn prefetch_use_rate(&self) -> f64 {
        let total = self.total_prefetched.load(Ordering::Relaxed);
        if total == 0 {
            0.0
        } else {
            let hits = self.hits_on_prefetched.load(Ordering::Relaxed);
            hits as f64 / total as f64
        }
    }

    /// Advance the current epoch.
    pub fn advance_epoch(&self) {
        self.current_epoch.fetch_add(1, Ordering::Relaxed);

        // Advance the window for all counters
        let counters = self.octant_counters.read();
        for (_, counter) in counters.iter() {
            let current = counter.current_window.load(Ordering::Relaxed);
            let next = (current + 1) % counter.access_counts.len();
            counter.current_window.store(next, Ordering::Relaxed);
            // Reset the counter for the new window position
            counter.access_counts[next].store(0, Ordering::Relaxed);
        }
    }

    /// Get the current epoch.
    pub fn current_epoch(&self) -> u64 {
        self.current_epoch.load(Ordering::Relaxed)
    }

    /// Set the prefetch budget in bytes per second.
    pub fn set_budget_bytes_per_sec(&self, budget: u64) {
        self.budget_bytes_per_sec.store(budget, Ordering::Relaxed);
    }

    /// Get the current prefetch budget in bytes per second.
    pub fn budget_bytes_per_sec(&self) -> u64 {
        self.budget_bytes_per_sec.load(Ordering::Relaxed)
    }

    /// Get the total number of prefetched items.
    pub fn total_prefetched(&self) -> u64 {
        self.total_prefetched.load(Ordering::Relaxed)
    }

    /// Get the number of hits on prefetched items.
    pub fn hits_on_prefetched(&self) -> u64 {
        self.hits_on_prefetched.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_prefetcher_basic() {
        let prefetcher = Prefetcher::new(10, 64 * 1024 * 1024); // 64 MiB budget

        // Test that we can create a prefetcher
        assert_eq!(prefetcher.current_epoch(), 1);
        assert_eq!(prefetcher.budget_bytes_per_sec(), 64 * 1024 * 1024);

        // Test recording accesses
        prefetcher.record_access(1, 0.5);
        prefetcher.record_access(2, 0.8);
        prefetcher.record_access(1, 0.5); // Second access to octant 1

        // Test getting prefetch candidates
        let candidates = prefetcher.get_prefetch_candidates(5, 3);
        assert!(!candidates.is_empty());

        // Test prefetching
        let prefetched = prefetcher.prefetch_top_k(3, 3);
        assert!(prefetched > 0);

        // Test prefetch use rate
        assert_eq!(prefetcher.prefetch_use_rate(), 0.0); // No hits yet

        // Record a hit
        prefetcher.record_prefetch_hit();
        assert!(prefetcher.prefetch_use_rate() > 0.0);
    }

    #[test]
    fn test_octant_counter_scoring() {
        let counter = OctantCounter::new(1, 5, 0.7);

        // Record some accesses at consecutive epochs
        counter.record_access(0);
        counter.record_access(1);
        counter.record_access(2);

        // Check total access count
        assert_eq!(counter.total_access_count(), 3);

        // Set current window to the last epoch (2)
        counter
            .current_window
            .store(2, std::sync::atomic::Ordering::Relaxed);

        // Check recent access count (should get epochs 2, 1, 0)
        assert_eq!(counter.recent_access_count(3), 3);

        // Check prefetch score
        let score = counter.prefetch_score(3);
        assert!(score > 0.0);
        assert_eq!(score, 0.7 * 3.0); // density * recent_hits
    }

    #[test]
    fn test_prefetcher_epoch_advancement() {
        let prefetcher = Prefetcher::new(5, 64 * 1024 * 1024);

        // Record some accesses
        prefetcher.record_access(1, 0.5);
        prefetcher.record_access(2, 0.8);

        // Advance epoch
        let initial_epoch = prefetcher.current_epoch();
        prefetcher.advance_epoch();
        assert_eq!(prefetcher.current_epoch(), initial_epoch + 1);

        // Record more accesses in new epoch
        prefetcher.record_access(1, 0.5);
        prefetcher.record_access(3, 0.9);

        // Check that we still have counters
        let candidates = prefetcher.get_prefetch_candidates(5, 3);
        assert!(!candidates.is_empty());
    }
}
