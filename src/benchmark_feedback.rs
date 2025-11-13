//! Benchmark Feedback Loop for GeoGraphDB
//!
//! Stores metrics from each benchmark run and computes deltas vs. previous runs
//! for self-profiling and regression detection.

use crate::telemetry::Metrics;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkRun {
    pub id: String, // Unique run identifier (timestamp-based)
    pub timestamp: u64,
    pub metrics: Metrics,
    pub environment: HashMap<String, String>, // System info, Git commit, etc.
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkComparison {
    pub current_run: BenchmarkRun,
    pub previous_run: Option<BenchmarkRun>,
    pub deltas: MetricDeltas,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricDeltas {
    pub query_time_us_delta: f64,
    pub cache_hit_ratio_delta: f64,
    pub wal_depth_delta: i64,
    pub active_tx_delta: i64,
    pub memory_used_bytes_delta: i64,
    pub cpu_usage_percent_delta: f64,
}

pub struct BenchmarkRegistry {
    pub runs: Vec<BenchmarkRun>,
    pub history_file: String,
}

impl BenchmarkRegistry {
    pub fn new(history_file: String) -> Self {
        BenchmarkRegistry {
            runs: Vec::new(),
            history_file,
        }
    }

    /// Load benchmark history from file
    pub fn load_history(&mut self) -> Result<()> {
        if Path::new(&self.history_file).exists() {
            let content = fs::read_to_string(&self.history_file)?;
            self.runs = serde_json::from_str(&content)?;
        }
        Ok(())
    }

    /// Save benchmark history to file
    pub fn save_history(&self) -> Result<()> {
        let content = serde_json::to_string_pretty(&self.runs)?;
        fs::write(&self.history_file, content)?;
        Ok(())
    }

    /// Add a new benchmark run to the registry
    pub fn add_run(&mut self, metrics: Metrics) -> Result<()> {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();

        let run = BenchmarkRun {
            id: format!("run_{timestamp}"),
            timestamp,
            metrics,
            environment: self.capture_environment(),
        };

        self.runs.push(run);

        // Keep only the last 10 runs to prevent unlimited growth
        if self.runs.len() > 10 {
            self.runs.drain(0..self.runs.len() - 10);
        }

        self.save_history()?;
        Ok(())
    }

    /// Compare the latest run with the previous one
    pub fn compare_latest_runs(&self) -> Option<BenchmarkComparison> {
        if self.runs.len() < 2 {
            return None;
        }

        let current = self.runs.last().unwrap();
        let previous = self.runs.get(self.runs.len() - 2).unwrap();

        let deltas = MetricDeltas {
            query_time_us_delta: current.metrics.query_time_us - previous.metrics.query_time_us,
            cache_hit_ratio_delta: current.metrics.cache_hit_ratio
                - previous.metrics.cache_hit_ratio,
            wal_depth_delta: current.metrics.wal_depth as i64 - previous.metrics.wal_depth as i64,
            active_tx_delta: current.metrics.active_tx as i64 - previous.metrics.active_tx as i64,
            memory_used_bytes_delta: current.metrics.memory_used_bytes as i64
                - previous.metrics.memory_used_bytes as i64,
            cpu_usage_percent_delta: current.metrics.cpu_usage_percent
                - previous.metrics.cpu_usage_percent,
        };

        Some(BenchmarkComparison {
            current_run: current.clone(),
            previous_run: Some(previous.clone()),
            deltas,
        })
    }

    /// Generate a performance report comparing the latest run to the previous
    pub fn generate_report(&self) -> String {
        match self.compare_latest_runs() {
            Some(comparison) => {
                let percent_change = |current: f64, previous: f64| -> f64 {
                    if previous != 0.0 {
                        ((current - previous) / previous) * 100.0
                    } else {
                        0.0
                    }
                };

                format!(
                    r#"GeoGraphDB Performance Report

Current Run ID: {}
Previous Run ID: {}
Interval: ~{} seconds

Performance Changes:
- Query time: {:.2}μs (Δ: {:.2}%, {:.2}%)
- Cache hit ratio: {:.2}% (Δ: {:.2}%, {:.2}%)
- WAL depth: {} (Δ: {}, {:.2}%)
- Active TX: {} (Δ: {}, {:.2}%)
- Memory used: {:.2} GB (Δ: {:.2} GB, {:.2}%)
- CPU usage: {:.2}% (Δ: {:.2}%, {:.2}%)

Recommendations:
{}

"#,
                    comparison.current_run.id,
                    comparison
                        .previous_run
                        .as_ref()
                        .map(|r| r.id.clone())
                        .unwrap_or("None".to_string()),
                    comparison.current_run.timestamp
                        - comparison
                            .previous_run
                            .as_ref()
                            .map(|r| r.timestamp)
                            .unwrap_or(0),
                    comparison.current_run.metrics.query_time_us,
                    comparison.deltas.query_time_us_delta,
                    percent_change(
                        comparison.current_run.metrics.query_time_us,
                        comparison
                            .previous_run
                            .as_ref()
                            .unwrap()
                            .metrics
                            .query_time_us
                    ),
                    comparison.current_run.metrics.cache_hit_ratio * 100.0,
                    comparison.deltas.cache_hit_ratio_delta * 100.0,
                    percent_change(
                        comparison.current_run.metrics.cache_hit_ratio,
                        comparison
                            .previous_run
                            .as_ref()
                            .unwrap()
                            .metrics
                            .cache_hit_ratio
                    ),
                    comparison.current_run.metrics.wal_depth,
                    comparison.deltas.wal_depth_delta,
                    percent_change(
                        comparison.current_run.metrics.wal_depth as f64,
                        comparison.previous_run.as_ref().unwrap().metrics.wal_depth as f64
                    ),
                    comparison.current_run.metrics.active_tx,
                    comparison.deltas.active_tx_delta,
                    percent_change(
                        comparison.current_run.metrics.active_tx as f64,
                        comparison.previous_run.as_ref().unwrap().metrics.active_tx as f64
                    ),
                    comparison.current_run.metrics.memory_used_bytes as f64
                        / (1024.0 * 1024.0 * 1024.0),
                    comparison.deltas.memory_used_bytes_delta as f64 / (1024.0 * 1024.0 * 1024.0),
                    percent_change(
                        comparison.current_run.metrics.memory_used_bytes as f64,
                        comparison
                            .previous_run
                            .as_ref()
                            .unwrap()
                            .metrics
                            .memory_used_bytes as f64
                    ),
                    comparison.current_run.metrics.cpu_usage_percent,
                    comparison.deltas.cpu_usage_percent_delta,
                    percent_change(
                        comparison.current_run.metrics.cpu_usage_percent,
                        comparison
                            .previous_run
                            .as_ref()
                            .unwrap()
                            .metrics
                            .cpu_usage_percent
                    ),
                    self.generate_recommendations(&comparison)
                )
            }
            None => "Not enough data to generate comparison (need at least 2 runs)".to_string(),
        }
    }

    /// Generate performance recommendations based on the comparison
    fn generate_recommendations(&self, comparison: &BenchmarkComparison) -> String {
        let mut recommendations = Vec::new();

        // Check for performance degradation (> 10% worse)
        if comparison.deltas.query_time_us_delta
            > (comparison
                .previous_run
                .as_ref()
                .unwrap()
                .metrics
                .query_time_us
                * 0.1)
        {
            recommendations.push(
                "⚠️ Performance degradation detected: Query time increased by >10%. Investigate.",
            );
        }

        if comparison.deltas.cache_hit_ratio_delta < -0.05 {
            // 5% decrease
            recommendations
                .push("⚠️ Cache efficiency decreased: Consider tuning cache policy or size.");
        }

        if comparison.deltas.cpu_usage_percent_delta > 10.0 {
            // 10% increase
            recommendations
                .push("⚠️ CPU usage increased significantly: May indicate inefficiency.");
        }

        if comparison.deltas.memory_used_bytes_delta
            > (comparison
                .previous_run
                .as_ref()
                .unwrap()
                .metrics
                .memory_total_bytes as f64
                * 0.05) as i64
        {
            // 5% of total memory
            recommendations.push("⚠️ Memory usage increased significantly: Check for leaks.");
        }

        if recommendations.is_empty() {
            recommendations.push("✅ No major performance regressions detected");
        }

        recommendations.join("\n")
    }

    /// Capture the execution environment for context
    fn capture_environment(&self) -> HashMap<String, String> {
        let mut env = HashMap::new();

        // System info
        env.insert("os".to_string(), std::env::consts::OS.to_string());
        env.insert("arch".to_string(), std::env::consts::ARCH.to_string());

        // Rust version - use a more reliable way to get the version
        env.insert(
            "rust_version".to_string(),
            std::env!("CARGO_PKG_VERSION").to_string(),
        );

        // Git commit (if available)
        if let Ok(output) = std::process::Command::new("git")
            .args(["rev-parse", "--short", "HEAD"])
            .output()
        {
            if output.status.success() {
                env.insert(
                    "git_commit".to_string(),
                    String::from_utf8_lossy(&output.stdout).trim().to_string(),
                );
            }
        }

        // Features enabled
        let features: Vec<&str> = vec![
            #[cfg(feature = "simd-backend")]
            "simd",
            #[cfg(feature = "gpu-acceleration")]
            "gpu",
            #[cfg(feature = "rocm-acceleration")]
            "rocm",
            #[cfg(feature = "queries-temporal")]
            "temporal",
            #[cfg(feature = "spatial-joins")]
            "spatial_joins",
        ];
        env.insert("features".to_string(), features.join(","));

        env
    }
}

// Global benchmark registry for the system
use std::sync::{Arc, LazyLock, Mutex};

pub static BENCHMARK_REGISTRY: LazyLock<Arc<Mutex<BenchmarkRegistry>>> = LazyLock::new(|| {
    Arc::new(Mutex::new(BenchmarkRegistry::new(
        "./benchmark_history.json".to_string(),
    )))
});

/// Helper function to record a benchmark run
pub fn record_benchmark_run(metrics: Metrics) -> Result<()> {
    let mut registry = BENCHMARK_REGISTRY.lock().unwrap();
    registry.add_run(metrics)
}

/// Helper function to generate a performance report
pub fn generate_performance_report() -> String {
    let registry = BENCHMARK_REGISTRY.lock().unwrap();
    registry.generate_report()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_benchmark_registry_initialization() {
        let registry = BenchmarkRegistry::new("test_history.json".to_string());
        assert!(registry.runs.is_empty());
    }

    #[test]
    fn test_add_and_compare_runs() {
        let mut registry = BenchmarkRegistry::new("test_history.json".to_string());

        // Add first run
        let metrics1 = Metrics {
            query_time_us: 100.0,
            cache_hit_ratio: 0.8,
            wal_depth: 10,
            active_tx: 5,
            memory_used_bytes: 1_000_000_000,
            memory_total_bytes: 8_000_000_000,
            cpu_usage_percent: 25.0,
            node_cache_hit_count: 100,
            node_cache_miss_count: 20,
            timestamp: std::time::SystemTime::now(),
        };

        registry.add_run(metrics1).unwrap();
        assert_eq!(registry.runs.len(), 1);

        // Add second run
        let metrics2 = Metrics {
            query_time_us: 120.0,             // 20% slower
            cache_hit_ratio: 0.75,            // 5% lower
            wal_depth: 12,                    // 2 higher
            active_tx: 6,                     // 1 higher
            memory_used_bytes: 1_200_000_000, // 20% more
            memory_total_bytes: 8_000_000_000,
            cpu_usage_percent: 30.0, // 5% higher
            node_cache_hit_count: 110,
            node_cache_miss_count: 25,
            timestamp: std::time::SystemTime::now(),
        };

        registry.add_run(metrics2).unwrap();
        assert_eq!(registry.runs.len(), 2);

        // Compare runs
        let comparison = registry.compare_latest_runs().unwrap();
        assert!((comparison.deltas.query_time_us_delta - 20.0).abs() < 0.01);
        assert!((comparison.deltas.cache_hit_ratio_delta - (-0.05)).abs() < 0.001);
    }

    #[test]
    fn test_generate_report() {
        let mut registry = BenchmarkRegistry::new("test_history.json".to_string());

        // Add two runs with different metrics
        let metrics1 = Metrics {
            query_time_us: 100.0,
            cache_hit_ratio: 0.8,
            wal_depth: 10,
            active_tx: 5,
            memory_used_bytes: 1_000_000_000,
            memory_total_bytes: 8_000_000_000,
            cpu_usage_percent: 25.0,
            node_cache_hit_count: 100,
            node_cache_miss_count: 20,
            timestamp: std::time::SystemTime::now(),
        };

        registry.add_run(metrics1).unwrap();

        let metrics2 = Metrics {
            query_time_us: 120.0,
            cache_hit_ratio: 0.75,
            wal_depth: 12,
            active_tx: 6,
            memory_used_bytes: 1_200_000_000,
            memory_total_bytes: 8_000_000_000,
            cpu_usage_percent: 30.0,
            node_cache_hit_count: 110,
            node_cache_miss_count: 25,
            timestamp: std::time::SystemTime::now(),
        };

        registry.add_run(metrics2).unwrap();

        let report = registry.generate_report();
        assert!(report.contains("Performance Report"));
        assert!(report.contains("Query time: 120.00μs"));
        assert!(report.contains("Cache hit ratio: 75.00%"));
    }
}
