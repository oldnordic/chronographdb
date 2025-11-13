//! Workload Classifier for GeoGraphDB
//!
//! Detects access patterns: analytical (scans) vs. transactional (point queries),
//! collects rolling stats, and feeds into the planner and GC policy.

use crate::telemetry::Metrics;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone, PartialEq)]
pub enum WorkloadType {
    Analytical,    // Scans, range queries, analytics
    Transactional, // Point queries, frequent updates
    Mixed,         // Combination of both
}

/// Statistics about query patterns
#[derive(Debug, Clone)]
pub struct QueryPatternStats {
    /// Average spatial radius of queries
    pub avg_spatial_radius: f64,
    /// Percentage of range queries vs. point queries
    pub range_query_ratio: f64,
    /// Average query size (number of results)
    pub avg_query_size: f64,
    /// Query frequency per second
    pub query_frequency: f64,
    /// Percentage of write operations
    pub write_ratio: f64,
    /// Average spatial density of queries
    pub avg_spatial_density: f64,
}

impl Default for QueryPatternStats {
    fn default() -> Self {
        QueryPatternStats {
            avg_spatial_radius: 0.0,
            range_query_ratio: 0.0,
            avg_query_size: 0.0,
            query_frequency: 0.0,
            write_ratio: 0.0,
            avg_spatial_density: 0.0,
        }
    }
}

/// Rolling statistics over a time window
#[derive(Debug, Clone)]
pub struct RollingStats {
    pub queries: VecDeque<QueryInfo>,
    pub window_duration: Duration,
}

impl RollingStats {
    pub fn new(window_duration: Duration) -> Self {
        RollingStats {
            queries: VecDeque::new(),
            window_duration,
        }
    }

    pub fn add_query(&mut self, query: QueryInfo) {
        self.queries.push_back(query);
        self.purge_old_queries();
    }

    fn purge_old_queries(&mut self) {
        let now = SystemTime::now();
        let cutoff = now.checked_sub(self.window_duration).unwrap_or(now);

        while let Some(oldest) = self.queries.front() {
            if oldest.timestamp < cutoff {
                self.queries.pop_front();
            } else {
                break;
            }
        }
    }

    pub fn get_stats(&self) -> QueryPatternStats {
        if self.queries.is_empty() {
            return QueryPatternStats::default();
        }

        let mut stats = QueryPatternStats::default();
        let total_queries = self.queries.len();
        let mut total_radius = 0.0;
        let mut range_query_count = 0;
        let mut total_results = 0;
        let mut write_count = 0;
        let mut total_density = 0.0;

        for query in &self.queries {
            total_radius += query.spatial_radius.unwrap_or(0.0) as f64;
            if query.is_range_query {
                range_query_count += 1;
            }
            total_results += query.num_results;
            if query.is_write {
                write_count += 1;
            }
            total_density += query.spatial_density.unwrap_or(0.0) as f64;
        }

        stats.avg_spatial_radius = total_radius / total_queries as f64;
        stats.range_query_ratio = range_query_count as f64 / total_queries as f64;
        stats.avg_query_size = total_results as f64 / total_queries as f64;
        stats.write_ratio = write_count as f64 / total_queries as f64;
        stats.avg_spatial_density = total_density / total_queries as f64;

        // Calculate frequency based on the actual time window covered
        if let (Some(oldest), Some(newest)) = (self.queries.front(), self.queries.back()) {
            let time_span = match newest.timestamp.duration_since(oldest.timestamp) {
                Ok(duration) => duration.as_secs_f64(),
                Err(_) => 1.0, // Fallback to avoid division by zero
            };
            if time_span > 0.0 {
                stats.query_frequency = total_queries as f64 / time_span;
            }
        } else {
            stats.query_frequency = 0.0;
        }

        stats
    }
}

#[derive(Debug, Clone)]
pub struct QueryInfo {
    pub query_type: QueryType,
    pub timestamp: SystemTime,
    pub spatial_radius: Option<f32>,
    pub is_range_query: bool,
    pub num_results: usize,
    pub is_write: bool,
    pub spatial_density: Option<f32>, // Nodes per cubic unit
    pub execution_time_us: u64,
}

#[derive(Debug, Clone)]
pub enum QueryType {
    SpatialRange,
    NearQuery,
    Temporal,
    SpatioTemporal,
    GraphTraversal,
    Pathfinding,
    Insert,
    Update,
    Delete,
}

pub struct WorkloadProfiler {
    rolling_stats: RollingStats,
    pub workload_type: WorkloadType,
    pub last_classification: SystemTime,
}

impl WorkloadProfiler {
    pub fn new(window_duration: Duration) -> Self {
        WorkloadProfiler {
            rolling_stats: RollingStats::new(window_duration),
            workload_type: WorkloadType::Mixed,
            last_classification: SystemTime::now(),
        }
    }

    /// Add a query to the profiler for analysis
    pub fn record_query(&mut self, query_info: QueryInfo) {
        self.rolling_stats.add_query(query_info);
        self.update_workload_classification();
    }

    /// Update the workload classification based on collected statistics
    pub fn update_workload_classification(&mut self) {
        let stats = self.rolling_stats.get_stats();

        // Analytical workloads typically have:
        // - Higher range query ratios
        // - Larger spatial radii
        // - More results per query
        let is_analytical = stats.range_query_ratio > 0.6
            || stats.avg_spatial_radius > 10.0
            || stats.avg_query_size > 10.0;

        // Transactional workloads typically have:
        // - Higher write ratios
        // - Lower range query ratios
        // - Fewer results per query
        let is_transactional = stats.write_ratio > 0.3
            || (stats.range_query_ratio < 0.3 && stats.avg_query_size < 5.0);

        self.workload_type = if is_analytical {
            WorkloadType::Analytical
        } else if is_transactional {
            WorkloadType::Transactional
        } else {
            WorkloadType::Mixed
        };

        self.last_classification = SystemTime::now();
    }

    /// Get current workload classification
    pub fn get_workload_type(&self) -> WorkloadType {
        self.workload_type.clone()
    }

    /// Get detailed statistics about current workload
    pub fn get_statistics(&self) -> QueryPatternStats {
        self.rolling_stats.get_stats()
    }

    /// Adjust GC policy based on workload type
    pub fn suggest_gc_policy(&self) -> GcPolicy {
        match self.workload_type {
            WorkloadType::Analytical => GcPolicy {
                gc_interval: Duration::from_secs(300), // Longer intervals for analytical
                short_epoch_window: Duration::from_secs(600),
            },
            WorkloadType::Transactional => GcPolicy {
                gc_interval: Duration::from_secs(30), // Shorter intervals for transactional
                short_epoch_window: Duration::from_secs(60),
            },
            WorkloadType::Mixed => GcPolicy {
                gc_interval: Duration::from_secs(120),
                short_epoch_window: Duration::from_secs(120),
            },
        }
    }

    /// Suggest cache policy based on workload type
    pub fn suggest_cache_policy(&self) -> CachePolicy {
        match self.workload_type {
            WorkloadType::Analytical => CachePolicy {
                cache_size_multiplier: 1.5, // Larger cache for analytical workloads
                pre_warming_enabled: true,
                eviction_policy: EvictionPolicy::LFU,
            },
            WorkloadType::Transactional => CachePolicy {
                cache_size_multiplier: 1.0, // Standard size for transactional
                pre_warming_enabled: false,
                eviction_policy: EvictionPolicy::LRU,
            },
            WorkloadType::Mixed => CachePolicy {
                cache_size_multiplier: 1.2,
                pre_warming_enabled: true,
                eviction_policy: EvictionPolicy::LRU,
            },
        }
    }
}

/// Garbage collection policy suggestions
#[derive(Debug, Clone)]
pub struct GcPolicy {
    pub gc_interval: Duration,
    pub short_epoch_window: Duration,
}

/// Cache policy suggestions
#[derive(Debug, Clone)]
pub struct CachePolicy {
    pub cache_size_multiplier: f64,
    pub pre_warming_enabled: bool,
    pub eviction_policy: EvictionPolicy,
}

#[derive(Debug, Clone)]
pub enum EvictionPolicy {
    LRU,
    LFU,
    FIFO,
}

// Global workload profiler instance
pub static GLOBAL_WORKLOAD_PROFILER: LazyLock<std::sync::Mutex<WorkloadProfiler>> =
    LazyLock::new(|| std::sync::Mutex::new(WorkloadProfiler::new(Duration::from_secs(300))));

/// Helper function to record a query easily
pub fn record_query(
    query_type: QueryType,
    spatial_radius: Option<f32>,
    is_range_query: bool,
    num_results: usize,
    is_write: bool,
    spatial_density: Option<f32>,
    execution_time_us: u64,
) {
    let query_info = QueryInfo {
        query_type,
        timestamp: SystemTime::now(),
        spatial_radius,
        is_range_query,
        num_results,
        is_write,
        spatial_density,
        execution_time_us,
    };

    if let Ok(mut profiler) = GLOBAL_WORKLOAD_PROFILER.lock() {
        profiler.record_query(query_info);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_workload_profiler_initialization() {
        let profiler = WorkloadProfiler::new(Duration::from_secs(60));
        assert_eq!(profiler.get_workload_type(), WorkloadType::Mixed);
    }

    #[test]
    fn test_analytical_workload_detection() {
        let mut profiler = WorkloadProfiler::new(Duration::from_secs(60));

        // Simulate analytical queries: range queries with large radii
        for _ in 0..10 {
            let query_info = QueryInfo {
                query_type: QueryType::SpatialRange,
                timestamp: SystemTime::now(),
                spatial_radius: Some(50.0), // Large radius
                is_range_query: true,
                num_results: 50, // Many results
                is_write: false,
                spatial_density: Some(0.1),
                execution_time_us: 1000,
            };
            profiler.record_query(query_info);
        }

        assert_eq!(profiler.get_workload_type(), WorkloadType::Analytical);
    }

    #[test]
    fn test_transactional_workload_detection() {
        let mut profiler = WorkloadProfiler::new(Duration::from_secs(60));

        // Simulate transactional queries: point queries with frequent writes
        for _ in 0..10 {
            let query_info = QueryInfo {
                query_type: QueryType::SpatialRange,
                timestamp: SystemTime::now(),
                spatial_radius: Some(1.0), // Small radius
                is_range_query: false,
                num_results: 1, // Single result
                is_write: true, // Write operation
                spatial_density: Some(0.1),
                execution_time_us: 100,
            };
            profiler.record_query(query_info);
        }

        assert_eq!(profiler.get_workload_type(), WorkloadType::Transactional);
    }

    #[test]
    fn test_gc_policy_suggestion() {
        let mut profiler = WorkloadProfiler::new(Duration::from_secs(60));

        // Add analytical queries
        for _ in 0..10 {
            let query_info = QueryInfo {
                query_type: QueryType::SpatialRange,
                timestamp: SystemTime::now(),
                spatial_radius: Some(50.0), // Large radius
                is_range_query: true,       // Range query
                num_results: 50,            // Many results
                is_write: false,
                spatial_density: Some(0.1),
                execution_time_us: 1000,
            };
            profiler.record_query(query_info);
        }

        // Workload should be classified as analytical
        assert_eq!(profiler.get_workload_type(), WorkloadType::Analytical);
        let gc_policy = profiler.suggest_gc_policy();
        assert_eq!(gc_policy.gc_interval, Duration::from_secs(300));

        // Clear the profiler and add transactional queries
        // We need to simulate a longer test to get the new pattern to dominate
        let mut profiler = WorkloadProfiler::new(Duration::from_secs(2)); // Shorter window for testing

        // First add some analytical queries
        for i in 0..5 {
            let query_info = QueryInfo {
                query_type: QueryType::SpatialRange,
                timestamp: SystemTime::now()
                    .checked_sub(Duration::from_secs(10))
                    .unwrap(), // Older queries
                spatial_radius: Some(50.0),
                is_range_query: true,
                num_results: 50,
                is_write: false,
                spatial_density: Some(0.1),
                execution_time_us: 1000,
            };
            profiler.record_query(query_info);
        }

        // Then add more transactional queries that are more recent (and will dominate the short window)
        for i in 0..20 {
            let query_info = QueryInfo {
                query_type: QueryType::SpatialRange,
                timestamp: SystemTime::now(),
                spatial_radius: Some(1.0), // Small radius
                is_range_query: false,     // Point query
                num_results: 1,            // Single result
                is_write: true,            // Write operation
                spatial_density: Some(0.1),
                execution_time_us: 100,
            };
            profiler.record_query(query_info);
        }

        // Workload should now be classified as transactional
        assert_eq!(profiler.get_workload_type(), WorkloadType::Transactional);
        let gc_policy = profiler.suggest_gc_policy();
        assert_eq!(gc_policy.gc_interval, Duration::from_secs(30));
    }

    #[test]
    fn test_cache_policy_suggestion() {
        let mut profiler = WorkloadProfiler::new(Duration::from_secs(60));

        // Set to analytical
        for _ in 0..10 {
            let query_info = QueryInfo {
                query_type: QueryType::SpatialRange,
                timestamp: SystemTime::now(),
                spatial_radius: Some(50.0),
                is_range_query: true,
                num_results: 50,
                is_write: false,
                spatial_density: Some(0.1),
                execution_time_us: 1000,
            };
            profiler.record_query(query_info);
        }

        let cache_policy = profiler.suggest_cache_policy();
        assert_eq!(cache_policy.cache_size_multiplier, 1.5);
        assert_eq!(cache_policy.pre_warming_enabled, true);
    }
}
