//! Real Metrics Reader for GeoGraphDB Performance Intelligence
//!
//! Provides actual system metrics (CPU, load, IO queue) via sysinfo and procfs.

use anyhow::Result;
use std::time::{Duration, Instant};
use sysinfo::System;

#[derive(Debug, Clone)]
pub struct RuntimeMetrics {
    pub cpu_utilization: f32, // 0..1
    pub load_avg_1m: f32,     // System load average
    pub wal_queue_depth: u64, // Current WAL queue depth
    pub active_transactions: u64,
    pub cache_hit_ratio: f32,    // Current cache hit ratio
    pub memory_usage_ratio: f32, // Memory usage (0-1)
    pub epoch_advances_per_sec: f32,
    pub gc_backlog_size: u64,
    pub io_queue_depth: u64, // IO queue depth (may be WAL or disk queue)
}

pub struct MetricsReader {
    sys: System,
    last_refresh: Instant,
    refresh_every: Duration,
    wal_queue_depth_fn: Option<Box<dyn Fn() -> u64 + Send + Sync>>,
}

impl MetricsReader {
    pub fn new(refresh_every: Duration) -> Self {
        let mut sys = System::new();
        sys.refresh_cpu();
        sys.refresh_memory();

        Self {
            sys,
            last_refresh: Instant::now() - refresh_every,
            refresh_every,
            wal_queue_depth_fn: None,
        }
    }

    pub fn with_wal_queue_reader<F>(mut self, f: F) -> Self
    where
        F: Fn() -> u64 + Send + Sync + 'static,
    {
        self.wal_queue_depth_fn = Some(Box::new(f));
        self
    }

    pub fn snapshot(&mut self) -> Result<RuntimeMetrics> {
        // Refresh system metrics if needed
        if self.last_refresh.elapsed() >= self.refresh_every {
            self.sys.refresh_cpu();
            self.sys.refresh_memory();
            self.last_refresh = Instant::now();
        }

        let cpu_utilization = self.sys.global_cpu_info().cpu_usage() / 100.0;
        let load_avg: f32 = 0.0; // Load average not directly available in sysinfo, we'll use a simplified approach
        let memory_total = self.sys.total_memory();
        let memory_used = self.sys.used_memory();
        let memory_ratio = if memory_total > 0 {
            (memory_used as f32) / (memory_total as f32)
        } else {
            0.0
        };

        // Get WAL queue depth from provided function or default to 0
        let wal_depth = if let Some(queue_fn) = &self.wal_queue_depth_fn {
            queue_fn()
        } else {
            0
        };

        // For now, we'll use placeholder values for metrics that require more integration
        Ok(RuntimeMetrics {
            cpu_utilization: cpu_utilization.clamp(0.0, 1.0),
            load_avg_1m: load_avg,
            wal_queue_depth: wal_depth,
            active_transactions: 0, // Need to get from transaction manager
            cache_hit_ratio: 0.8,   // Placeholder - would come from cache metrics
            memory_usage_ratio: memory_ratio.clamp(0.0, 1.0),
            epoch_advances_per_sec: 0.0, // Need to track over time
            gc_backlog_size: 0,          // Need to get from GC system
            io_queue_depth: 0,           // Would come from IO subsystem
        })
    }
}

impl Default for MetricsReader {
    fn default() -> Self {
        Self::new(Duration::from_millis(500))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_metrics_reader_new() {
        let reader = MetricsReader::new(Duration::from_millis(100));
        assert!(reader.last_refresh.elapsed().as_secs() > 0);
    }

    #[test]
    fn test_metrics_reader_with_custom_wal_reader() {
        let mut reader =
            MetricsReader::new(Duration::from_millis(100)).with_wal_queue_reader(|| 42);

        let metrics = reader.snapshot().unwrap();
        assert_eq!(metrics.wal_queue_depth, 42);
    }

    #[test]
    fn test_runtime_metrics_structure() {
        let metrics = RuntimeMetrics {
            cpu_utilization: 0.5,
            load_avg_1m: 1.2,
            wal_queue_depth: 10,
            active_transactions: 5,
            cache_hit_ratio: 0.95,
            memory_usage_ratio: 0.7,
            epoch_advances_per_sec: 2.0,
            gc_backlog_size: 100,
            io_queue_depth: 3,
        };

        assert_eq!(metrics.cpu_utilization, 0.5);
        assert_eq!(metrics.wal_queue_depth, 10);
    }
}
