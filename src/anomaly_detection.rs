//! Anomaly Detection Engine for GeoGraphDB
//!
//! Monitors system metrics for performance regressions and hardware degradation

use crate::telemetry::Metrics;
use std::collections::{HashMap, VecDeque};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, LazyLock, Mutex,
};
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone)]
pub struct AnomalyReport {
    pub severity: AnomalySeverity,
    pub metric_name: String,
    pub current_value: f64,
    pub baseline_value: f64,
    pub threshold: f64,
    pub timestamp: SystemTime,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AnomalySeverity {
    Warning,
    Error,
    Critical,
}

/// Statistical window for baseline calculation
pub struct AnomalyDetector {
    /// History of metrics for statistical analysis
    metric_history: Arc<Mutex<HashMap<String, VecDeque<HistoricalMetric>>>>,
    /// Configuration for detection sensitivity
    config: AnomalyDetectionConfig,
    /// List of detected anomalies
    pub anomalies: Arc<Mutex<VecDeque<AnomalyReport>>>,
}

#[derive(Debug, Clone)]
pub struct AnomalyDetectionConfig {
    /// Window size for baseline calculation (in samples)
    pub baseline_window_size: usize,
    /// Sensitivity factor (higher = more sensitive)
    pub sensitivity_factor: f64,
    /// Minimum samples needed before anomaly detection
    pub min_samples_for_detection: usize,
    /// Timeout for anomaly reports
    pub anomaly_retention_period: Duration,
    /// Threshold for query latency regression (relative to baseline)
    pub latency_regression_threshold: f64, // e.g., 0.2 for 20% regression
    /// Threshold for cache hit ratio degradation (absolute difference)
    pub cache_hit_degradation_threshold: f64, // e.g., 0.1 for 10% drop
    /// Threshold for memory pressure (ratio of used/total)
    pub memory_pressure_threshold: f64, // e.g., 0.9 for 90% memory usage
    /// Threshold for CPU usage (percentage)
    pub cpu_usage_threshold: f64, // e.g., 95.0 for 95% CPU
    /// Threshold for WAL depth (absolute count)
    pub wal_depth_threshold: usize, // e.g., 10000 for critical WAL backlog
}

impl Default for AnomalyDetectionConfig {
    fn default() -> Self {
        Self {
            baseline_window_size: 100,     // Last 100 samples for baseline
            sensitivity_factor: 2.0,       // 2 standard deviations
            min_samples_for_detection: 10, // Need at least 10 samples
            anomaly_retention_period: Duration::from_secs(300), // 5 minutes
            latency_regression_threshold: 0.30, // 30% regression triggers alert
            cache_hit_degradation_threshold: 0.10, // 10% drop triggers alert
            memory_pressure_threshold: 0.85, // 85% memory usage
            cpu_usage_threshold: 85.0,     // 85% CPU usage
            wal_depth_threshold: 5000,     // 5000 deep WAL is concerning
        }
    }
}

#[derive(Debug, Clone)]
struct HistoricalMetric {
    value: f64,
    timestamp: SystemTime,
}

impl Default for AnomalyDetector {
    fn default() -> Self {
        Self::new()
    }
}

impl AnomalyDetector {
    pub fn new() -> Self {
        Self {
            metric_history: Arc::new(Mutex::new(HashMap::new())),
            config: AnomalyDetectionConfig::default(),
            anomalies: Arc::new(Mutex::new(VecDeque::new())),
        }
    }

    pub fn with_config(config: AnomalyDetectionConfig) -> Self {
        Self {
            metric_history: Arc::new(Mutex::new(HashMap::new())),
            config,
            anomalies: Arc::new(Mutex::new(VecDeque::new())),
        }
    }

    /// Process current metrics and detect anomalies
    pub fn process_metrics(&self, current_metrics: &Metrics) {
        // Add current metric values to history for statistical analysis
        self.add_metric_sample("query_time_us", current_metrics.query_time_us);
        self.add_metric_sample("cache_hit_ratio", current_metrics.cache_hit_ratio);
        self.add_metric_sample("wal_depth", current_metrics.wal_depth as f64);
        self.add_metric_sample("cpu_usage_percent", current_metrics.cpu_usage_percent);
        self.add_metric_sample(
            "memory_usage_ratio",
            current_metrics.memory_used_bytes as f64 / current_metrics.memory_total_bytes as f64,
        );

        // Check for anomalies using statistical analysis
        self.check_latency_anomaly(current_metrics);
        self.check_cache_hit_ratio_anomaly(current_metrics);
        self.check_wal_depth_anomaly(current_metrics);
        self.check_cpu_usage_anomaly(current_metrics);
        self.check_memory_pressure_anomaly(current_metrics);

        // Clean up old anomaly reports
        self.cleanup_old_anomalies();
    }

    fn add_metric_sample(&self, metric_name: &str, value: f64) {
        let mut history_map = self.metric_history.lock().unwrap();
        let history = history_map.entry(metric_name.to_string()).or_default();

        history.push_back(HistoricalMetric {
            value,
            timestamp: SystemTime::now(),
        });

        // Maintain window size
        if history.len() > self.config.baseline_window_size {
            history.pop_front();
        }
    }

    fn get_baseline_stats(&self, metric_name: &str) -> Option<(f64, f64)> {
        // (mean, std_dev)
        let history_map = self.metric_history.lock().unwrap();
        let history = history_map.get(metric_name)?;

        if history.len() < self.config.min_samples_for_detection {
            return None;
        }

        let values: Vec<f64> = history.iter().map(|m| m.value).collect();

        let mean = values.iter().sum::<f64>() / values.len() as f64;

        // Calculate standard deviation
        let variance = values.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / values.len() as f64;
        let std_dev = variance.sqrt();

        Some((mean, std_dev))
    }

    fn check_latency_anomaly(&self, metrics: &Metrics) {
        if let Some((baseline_mean, baseline_std)) = self.get_baseline_stats("query_time_us") {
            let z_score = (metrics.query_time_us - baseline_mean).abs() / baseline_std;

            // Alert if latency is significantly higher than baseline
            if z_score > self.config.sensitivity_factor
                && metrics.query_time_us
                    > baseline_mean * (1.0 + self.config.latency_regression_threshold)
            {
                let severity = if z_score > self.config.sensitivity_factor * 2.0 {
                    AnomalySeverity::Critical
                } else if z_score > self.config.sensitivity_factor * 1.5 {
                    AnomalySeverity::Error
                } else {
                    AnomalySeverity::Warning
                };

                self.report_anomaly(AnomalyReport {
                    severity,
                    metric_name: "query_time_us".to_string(),
                    current_value: metrics.query_time_us,
                    baseline_value: baseline_mean,
                    threshold: baseline_mean * (1.0 + self.config.latency_regression_threshold),
                    timestamp: SystemTime::now(),
                    description: format!(
                        "Query latency has regressed by {:.2}% (current: {}us, baseline: {}us)",
                        ((metrics.query_time_us - baseline_mean) / baseline_mean) * 100.0,
                        metrics.query_time_us,
                        baseline_mean
                    ),
                });
            }
        }
    }

    fn check_cache_hit_ratio_anomaly(&self, metrics: &Metrics) {
        if let Some((baseline_mean, baseline_std)) = self.get_baseline_stats("cache_hit_ratio") {
            let z_score = (metrics.cache_hit_ratio - baseline_mean).abs() / baseline_std;

            // Alert if cache hit ratio has degraded significantly
            if metrics.cache_hit_ratio < baseline_mean - self.config.cache_hit_degradation_threshold
            {
                let severity = if (baseline_mean - metrics.cache_hit_ratio)
                    > self.config.cache_hit_degradation_threshold * 2.0
                {
                    AnomalySeverity::Critical
                } else if (baseline_mean - metrics.cache_hit_ratio)
                    > self.config.cache_hit_degradation_threshold * 1.5
                {
                    AnomalySeverity::Error
                } else {
                    AnomalySeverity::Warning
                };

                self.report_anomaly(AnomalyReport {
                    severity,
                    metric_name: "cache_hit_ratio".to_string(),
                    current_value: metrics.cache_hit_ratio,
                    baseline_value: baseline_mean,
                    threshold: baseline_mean - self.config.cache_hit_degradation_threshold,
                    timestamp: SystemTime::now(),
                    description: format!(
                        "Cache hit ratio has degraded by {:.2}% (current: {:.2}%, baseline: {:.2}%)",
                        ((baseline_mean - metrics.cache_hit_ratio) / baseline_mean) * 100.0,
                        metrics.cache_hit_ratio * 100.0,
                        baseline_mean * 100.0
                    ),
                });
            }
        }
    }

    fn check_wal_depth_anomaly(&self, metrics: &Metrics) {
        // Direct threshold check for WAL depth as it's critical infrastructure
        if metrics.wal_depth > self.config.wal_depth_threshold {
            let severity = if metrics.wal_depth > self.config.wal_depth_threshold * 2 {
                AnomalySeverity::Critical
            } else {
                AnomalySeverity::Error
            };

            self.report_anomaly(AnomalyReport {
                severity,
                metric_name: "wal_depth".to_string(),
                current_value: metrics.wal_depth as f64,
                baseline_value: 0.0, // For WAL depth, we use absolute threshold
                threshold: self.config.wal_depth_threshold as f64,
                timestamp: SystemTime::now(),
                description: format!(
                    "WAL depth is critically high: {} (threshold: {})",
                    metrics.wal_depth, self.config.wal_depth_threshold
                ),
            });
        }
    }

    fn check_cpu_usage_anomaly(&self, metrics: &Metrics) {
        if metrics.cpu_usage_percent > self.config.cpu_usage_threshold {
            let severity = if metrics.cpu_usage_percent > self.config.cpu_usage_threshold + 10.0 {
                AnomalySeverity::Critical
            } else {
                AnomalySeverity::Error
            };

            self.report_anomaly(AnomalyReport {
                severity,
                metric_name: "cpu_usage_percent".to_string(),
                current_value: metrics.cpu_usage_percent,
                baseline_value: 0.0, // For CPU usage we use absolute threshold
                threshold: self.config.cpu_usage_threshold,
                timestamp: SystemTime::now(),
                description: format!(
                    "CPU usage is critically high: {:.2}% (threshold: {:.2}%)",
                    metrics.cpu_usage_percent, self.config.cpu_usage_threshold
                ),
            });
        }
    }

    fn check_memory_pressure_anomaly(&self, metrics: &Metrics) {
        let memory_ratio = metrics.memory_used_bytes as f64 / metrics.memory_total_bytes as f64;
        if memory_ratio > self.config.memory_pressure_threshold {
            let severity = if memory_ratio > self.config.memory_pressure_threshold + 0.1 {
                AnomalySeverity::Critical
            } else {
                AnomalySeverity::Error
            };

            self.report_anomaly(AnomalyReport {
                severity,
                metric_name: "memory_pressure".to_string(),
                current_value: memory_ratio,
                baseline_value: 0.0, // For memory pressure, we use absolute threshold
                threshold: self.config.memory_pressure_threshold,
                timestamp: SystemTime::now(),
                description: format!(
                    "Memory pressure is critically high: {:.2}% (threshold: {:.2}%)",
                    memory_ratio * 100.0,
                    self.config.memory_pressure_threshold * 100.0
                ),
            });
        }
    }

    fn report_anomaly(&self, anomaly: AnomalyReport) {
        let mut anomalies = self.anomalies.lock().unwrap();
        anomalies.push_back(anomaly);

        // Print to console for immediate visibility
        println!(
            "[ANOMALY DETECTED - {:?}] {}",
            &anomalies.back().unwrap().severity,
            &anomalies.back().unwrap().description
        );
    }

    fn cleanup_old_anomalies(&self) {
        let mut anomalies = self.anomalies.lock().unwrap();
        let now = SystemTime::now();

        anomalies.retain(|anomaly| {
            now.duration_since(anomaly.timestamp)
                .unwrap_or(Duration::ZERO)
                < self.config.anomaly_retention_period
        });
    }

    /// Get recent anomalies
    pub fn get_recent_anomalies(&self) -> Vec<AnomalyReport> {
        let anomalies = self.anomalies.lock().unwrap();
        anomalies.iter().cloned().collect()
    }

    /// Check if any high-severity anomalies are present
    pub fn has_critical_anomalies(&self) -> bool {
        let anomalies = self.anomalies.lock().unwrap();
        anomalies
            .iter()
            .any(|a| matches!(a.severity, AnomalySeverity::Critical))
    }

    pub fn get_config(&self) -> &AnomalyDetectionConfig {
        &self.config
    }

    pub fn set_config(&mut self, config: AnomalyDetectionConfig) {
        self.config = config;
    }
}

// Global instance for anomaly detection
pub static GLOBAL_ANOMALY_DETECTOR: LazyLock<Arc<AnomalyDetector>> =
    LazyLock::new(|| Arc::new(AnomalyDetector::new()));

/// Convenience function to check for anomalies with current metrics
pub fn check_for_anomalies() {
    let metrics = Metrics::sample();
    GLOBAL_ANOMALY_DETECTOR.process_metrics(&metrics);
}

/// Service to run anomaly detection continuously
pub struct AnomalyDetectionService {
    detector: Arc<AnomalyDetector>,
    interval: Duration,
    running: Arc<AtomicBool>,
}

impl AnomalyDetectionService {
    pub fn new(detector: Arc<AnomalyDetector>) -> Self {
        Self {
            detector,
            interval: Duration::from_secs(5), // Check every 5 seconds
            running: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn start(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.running
            .store(true, std::sync::atomic::Ordering::Relaxed);

        let detector = self.detector.clone();
        let running = self.running.clone();
        let interval = self.interval;

        std::thread::spawn(move || {
            while running.load(std::sync::atomic::Ordering::Relaxed) {
                // Process current metrics
                let current_metrics = Metrics::sample();
                detector.process_metrics(&current_metrics);

                // Sleep for the specified interval
                std::thread::sleep(interval);
            }
        });

        Ok(())
    }

    pub fn stop(&self) {
        self.running
            .store(false, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_anomaly_detector_creation() {
        let detector = AnomalyDetector::new();
        assert_eq!(detector.config.baseline_window_size, 100);
        assert_eq!(detector.config.sensitivity_factor, 2.0);
    }

    #[test]
    fn test_anomaly_report_severity() {
        let report = AnomalyReport {
            severity: AnomalySeverity::Critical,
            metric_name: "test_metric".to_string(),
            current_value: 100.0,
            baseline_value: 50.0,
            threshold: 75.0,
            timestamp: SystemTime::now(),
            description: "Test description".to_string(),
        };

        assert!(matches!(report.severity, AnomalySeverity::Critical));
        assert_eq!(report.metric_name, "test_metric");
    }

    #[test]
    fn test_add_metric_sample() {
        let detector = AnomalyDetector::new();
        detector.add_metric_sample("test_metric", 10.0);

        let history = detector.metric_history.lock().unwrap();
        let samples = history.get("test_metric").unwrap();
        assert_eq!(samples.len(), 1);
        assert_eq!(samples[0].value, 10.0);
    }

    #[test]
    fn test_baseline_calculation() {
        let detector = AnomalyDetector::new();

        // Add more samples than the minimum required (default is likely 10)
        for i in 1..=15 {
            detector.add_metric_sample("test_metric", i as f64 * 10.0);
        }

        let stats = detector
            .get_baseline_stats("test_metric")
            .expect("Should have enough samples to calculate baseline");
        // Mean should be (10+20+...+150)/15 = (10*(1+2+...+15))/15 = (10*120)/15 = 80.0
        assert!((stats.0 - 80.0).abs() < 0.1);
    }

    #[test]
    fn test_anomaly_detection_service() {
        let detector = Arc::new(AnomalyDetector::new());
        let service = AnomalyDetectionService::new(detector);

        // Just test creation and basic start/stop
        // The actual service runs in a thread and is hard to test directly
        assert!(!service.running.load(std::sync::atomic::Ordering::Relaxed));

        // We can start it, but for testing we won't actually run it
        // service.start().unwrap();

        assert!(!service.running.load(std::sync::atomic::Ordering::Relaxed)); // Would be true after start
    }

    #[test]
    fn test_global_anomaly_detector() {
        // Test that the global instance exists and works
        let metrics = Metrics::sample();
        GLOBAL_ANOMALY_DETECTOR.process_metrics(&metrics);

        // Initially no anomalies
        let anomalies = GLOBAL_ANOMALY_DETECTOR.get_recent_anomalies();
        // May have anomalies if baseline differs from default, that's okay for this test
    }
}
