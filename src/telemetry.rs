//! Real-time Telemetry Engine for GeoGraphDB
//!
//! Collects live metrics (memory use, cache hit ratio, WAL queue depth, query latency)
//! and provides pluggable exporters for monitoring.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};
use sysinfo::System;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Metrics {
    pub query_time_us: f64,
    pub cache_hit_ratio: f64,
    pub wal_depth: usize,
    pub active_tx: usize,
    pub memory_used_bytes: u64,
    pub memory_total_bytes: u64,
    pub cpu_usage_percent: f64,
    pub node_cache_hit_count: usize,
    pub node_cache_miss_count: usize,
    pub timestamp: std::time::SystemTime,
}

impl Metrics {
    /// Sample system metrics using sysinfo and internal counters
    pub fn sample() -> Self {
        let mut sys = System::new();
        sys.refresh_memory();
        sys.refresh_cpu();

        // Calculate cache hit ratio
        let cache_hit_ratio = if GLOBAL_TELEMETRY
            .node_cache_hit_count
            .load(Ordering::Relaxed)
            + GLOBAL_TELEMETRY
                .node_cache_miss_count
                .load(Ordering::Relaxed)
            > 0
        {
            let hits = GLOBAL_TELEMETRY
                .node_cache_hit_count
                .load(Ordering::Relaxed) as f64;
            let total = hits
                + GLOBAL_TELEMETRY
                    .node_cache_miss_count
                    .load(Ordering::Relaxed) as f64;
            hits / total
        } else {
            0.0
        };

        Metrics {
            query_time_us: 0.0, // This would be updated by query execution
            cache_hit_ratio,
            wal_depth: GLOBAL_TELEMETRY.wal_queue_depth.load(Ordering::Relaxed),
            active_tx: GLOBAL_TELEMETRY.active_transactions.load(Ordering::Relaxed),
            memory_used_bytes: sys.used_memory(),
            memory_total_bytes: sys.total_memory(),
            cpu_usage_percent: sys.global_cpu_info().cpu_usage() as f64,
            node_cache_hit_count: GLOBAL_TELEMETRY
                .node_cache_hit_count
                .load(Ordering::Relaxed),
            node_cache_miss_count: GLOBAL_TELEMETRY
                .node_cache_miss_count
                .load(Ordering::Relaxed),
            timestamp: std::time::SystemTime::now(),
        }
    }

    /// Create metrics with specific values for testing
    pub fn new(
        query_time_us: f64,
        cache_hit_ratio: f64,
        wal_depth: usize,
        active_tx: usize,
    ) -> Self {
        let mut sys = System::new();
        sys.refresh_memory();

        Metrics {
            query_time_us,
            cache_hit_ratio,
            wal_depth,
            active_tx,
            memory_used_bytes: sys.used_memory(),
            memory_total_bytes: sys.total_memory(),
            cpu_usage_percent: 0.0, // Will be updated in sample()
            node_cache_hit_count: 0,
            node_cache_miss_count: 0,
            timestamp: std::time::SystemTime::now(),
        }
    }
}

/// Global telemetry instance for tracking metrics across the system
pub struct GlobalTelemetry {
    pub wal_queue_depth: AtomicUsize,
    pub active_transactions: AtomicUsize,
    pub node_cache_hit_count: AtomicUsize,
    pub node_cache_miss_count: AtomicUsize,
    pub total_queries: AtomicUsize,
    pub total_query_time_us: AtomicU64,
}

impl Default for GlobalTelemetry {
    fn default() -> Self {
        Self::new()
    }
}

impl GlobalTelemetry {
    pub fn new() -> Self {
        GlobalTelemetry {
            wal_queue_depth: AtomicUsize::new(0),
            active_transactions: AtomicUsize::new(0),
            node_cache_hit_count: AtomicUsize::new(0),
            node_cache_miss_count: AtomicUsize::new(0),
            total_queries: AtomicUsize::new(0),
            total_query_time_us: AtomicU64::new(0),
        }
    }

    /// Record a cache hit
    pub fn record_cache_hit(&self) {
        self.node_cache_hit_count.fetch_add(1, Ordering::Relaxed);
    }

    /// Record a cache miss
    pub fn record_cache_miss(&self) {
        self.node_cache_miss_count.fetch_add(1, Ordering::Relaxed);
    }

    /// Record a query execution
    pub fn record_query(&self, time_us: u64) {
        self.total_queries.fetch_add(1, Ordering::Relaxed);
        self.total_query_time_us
            .fetch_add(time_us, Ordering::Relaxed);
    }

    /// Get average query time in microseconds
    pub fn avg_query_time_us(&self) -> f64 {
        let total_queries = self.total_queries.load(Ordering::Relaxed);
        if total_queries > 0 {
            self.total_query_time_us.load(Ordering::Relaxed) as f64 / total_queries as f64
        } else {
            0.0
        }
    }
}

// Global telemetry instance using LazyLock to allow non-const initialization
pub static GLOBAL_TELEMETRY: LazyLock<GlobalTelemetry> = LazyLock::new(GlobalTelemetry::new);

/// Trait for different telemetry exporters
pub trait MetricsExporter {
    fn export(&self, metrics: &Metrics) -> Result<()>;
}

/// Export metrics to stdout via tracing
pub struct StdoutExporter;

impl MetricsExporter for StdoutExporter {
    fn export(&self, metrics: &Metrics) -> Result<()> {
        tracing::info!("--- GeoGraphDB Telemetry ---");
        tracing::info!("Query time: {:.2} μs", metrics.query_time_us);
        tracing::info!("Cache hit ratio: {:.2}%", metrics.cache_hit_ratio * 100.0);
        tracing::info!("WAL depth: {}", metrics.wal_depth);
        tracing::info!("Active transactions: {}", metrics.active_tx);
        tracing::info!(
            "Memory used: {:.2} GB / {:.2} GB",
            metrics.memory_used_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
            metrics.memory_total_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
        );
        tracing::info!("CPU usage: {:.2}%", metrics.cpu_usage_percent);
        tracing::info!("Node cache hits: {}", metrics.node_cache_hit_count);
        tracing::info!("Node cache misses: {}", metrics.node_cache_miss_count);
        tracing::info!("Timestamp: {:?}", metrics.timestamp);
        tracing::info!("--------------------------");
        Ok(())
    }
}

/// Export metrics to JSON format
pub struct JsonExporter;

impl MetricsExporter for JsonExporter {
    fn export(&self, metrics: &Metrics) -> Result<()> {
        let json_output = serde_json::to_string_pretty(metrics)
            .map_err(|e| anyhow::anyhow!("Failed to serialize metrics to JSON: {e}"))?;
        tracing::info!("{}", json_output);
        Ok(())
    }
}

/// Export metrics compatible with Prometheus
pub struct PrometheusExporter;

impl MetricsExporter for PrometheusExporter {
    fn export(&self, metrics: &Metrics) -> Result<()> {
        tracing::info!("# TYPE geographdb_query_time_us gauge");
        tracing::info!("geographdb_query_time_us {}", metrics.query_time_us);

        tracing::info!("# TYPE geographdb_cache_hit_ratio gauge");
        tracing::info!("geographdb_cache_hit_ratio {}", metrics.cache_hit_ratio);

        tracing::info!("# TYPE geographdb_wal_depth gauge");
        tracing::info!("geographdb_wal_depth {}", metrics.wal_depth);

        tracing::info!("# TYPE geographdb_active_tx gauge");
        tracing::info!("geographdb_active_tx {}", metrics.active_tx);

        tracing::info!("# TYPE geographdb_memory_used_bytes gauge");
        tracing::info!("geographdb_memory_used_bytes {}", metrics.memory_used_bytes);

        tracing::info!("# TYPE geographdb_cpu_usage_percent gauge");
        tracing::info!(
            "geographdb_cpu_usage_percent {:.2}",
            metrics.cpu_usage_percent
        );

        tracing::info!("# TYPE geographdb_node_cache_hits_total counter");
        tracing::info!(
            "geographdb_node_cache_hits_total {}",
            metrics.node_cache_hit_count
        );

        tracing::info!("# TYPE geographdb_node_cache_misses_total counter");
        tracing::info!(
            "geographdb_node_cache_misses_total {}",
            metrics.node_cache_miss_count
        );

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_metrics_sampling() {
        let metrics = Metrics::sample();
        assert!(metrics.memory_total_bytes > 0);
        assert!(metrics.cache_hit_ratio >= 0.0 && metrics.cache_hit_ratio <= 1.0);
    }

    #[test]
    fn test_global_telemetry() {
        let telemetry = GlobalTelemetry::new();

        // Test cache operations
        telemetry.record_cache_hit();
        telemetry.record_cache_miss();

        assert_eq!(telemetry.node_cache_hit_count.load(Ordering::Relaxed), 1);
        assert_eq!(telemetry.node_cache_miss_count.load(Ordering::Relaxed), 1);

        // Test query recording
        telemetry.record_query(1000);
        assert_eq!(telemetry.total_queries.load(Ordering::Relaxed), 1);
        assert_eq!(telemetry.total_query_time_us.load(Ordering::Relaxed), 1000);

        assert_eq!(telemetry.avg_query_time_us(), 1000.0);
    }

    #[test]
    fn test_stdout_exporter() {
        let metrics = Metrics::new(100.0, 0.85, 5, 3);
        let exporter = StdoutExporter;
        assert!(exporter.export(&metrics).is_ok());
    }

    #[test]
    fn test_json_exporter() {
        let metrics = Metrics::new(100.0, 0.85, 5, 3);
        let exporter = JsonExporter;
        assert!(exporter.export(&metrics).is_ok());
    }
}
