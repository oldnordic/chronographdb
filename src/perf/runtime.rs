//! Auto-Tuning Runtime for GeoGraphDB Performance Intelligence
//! 
//! Orchestrates the metrics collection and auto-tuning system to provide
//! continuous performance optimization.

use crate::perf::{AutoTuner, AutoTunerState, TunerConfig, GlobalAutoTunerState};
use crate::perf::metrics::MetricsReader;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

pub struct PerformanceRuntime {
    tuner: AutoTuner,
    metrics: Arc<MetricsReader>,
}

impl PerformanceRuntime {
    pub fn new(
        tuner_config: TunerConfig,
        wal_queue_fn: impl Fn() -> u64 + Send + Sync + 'static,
    ) -> Self {
        let metrics_reader = Arc::new(
            MetricsReader::new(Duration::from_millis(100))
                .with_wal_queue_reader(wal_queue_fn)
        );
        
        let auto_tuner = AutoTuner::new(tuner_config);
        
        Self {
            tuner: auto_tuner,
            metrics: metrics_reader,
        }
    }

    pub fn start(&self) -> anyhow::Result<()> {
        self.tuner.start()
    }
    
    pub fn step(&mut self) -> anyhow::Result<()> {
        self.tuner.tick();
        
        // Collect metrics
        let mut metrics_guard = self.metrics.lock().unwrap(); // Assuming a lock is needed
        let metrics = metrics_guard.snapshot()?;
        drop(metrics_guard);
        
        // Generate tuning decision
        let decision = self.tuner.decide_on(&metrics);
        
        // Apply decision to system components
        // (In a real implementation this would update the thread pools, epoch manager, etc.)
        tracing::debug!(
            component = "auto_tuner",
            ?decision,
            cpu_util = metrics.cpu_utilization,
            wal_depth = metrics.wal_queue_depth,
            "Tuning decision applied"
        );
        
        Ok(())
    }
    
    pub fn stop(&self) {
        self.tuner.stop();
    }
    
    pub fn get_tuner(&mut self) -> &mut AutoTuner {
        &mut self.tuner
    }
    
    pub fn get_metrics(&self) -> &MetricsReader {
        &self.metrics
    }
}

// Global performance tuner instance
pub static GLOBAL_PERFORMANCE_RUNTIME: LazyLock<Arc<Mutex<PerformanceRuntime>>> = 
    LazyLock::new(|| {
        Arc::new(Mutex::new(PerformanceRuntime::new(
            TunerConfig::default(),
            || 0  // Default WAL queue function that returns 0
        )))
    });

/// Helper function to initialize the performance tuning system
pub fn init_performance_tuner(wal_queue_fn: impl Fn() -> u64 + Send + Sync + 'static) -> anyhow::Result<()> {
    let runtime = PerformanceRuntime::new(TunerConfig::default(), wal_queue_fn);
    
    // Start the auto-tuning system
    runtime.start()?;
    
    // Store in global for system-wide access
    *GLOBAL_PERFORMANCE_RUNTIME.lock().unwrap() = runtime;
    
    Ok(())
}

/// Helper function to perform a tuning step
pub fn perform_tuning_step() -> anyhow::Result<()> {
    let mut runtime = GLOBAL_PERFORMANCE_RUNTIME.lock().unwrap();
    runtime.step()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_performance_runtime_creation() {
        let runtime = PerformanceRuntime::new(
            TunerConfig::default(),
            || 0  // Dummy WAL queue function
        );

        assert!(runtime.get_tuner().get_current_compute_threads() >= 2);
    }
    
    #[test]
    fn test_performance_runtime_with_mock_wal() {
        let runtime = PerformanceRuntime::new(
            TunerConfig::default(),
            || 10  // Mock WAL queue depth
        );
        
        // Should not panic when getting metrics
        let _metrics = runtime.get_metrics();
    }
}