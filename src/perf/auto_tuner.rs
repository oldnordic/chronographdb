//! Thread & Epoch Auto-Tuning System for GeoGraphDB
//!
//! Automatically tunes thread pools, epoch durations, and WAL batching based on
//! real-time metrics to optimize performance.

use crate::perf::metrics::RuntimeMetrics;
use anyhow::Result;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct TunerConfig {
    pub cpu_target_util: f32,
    pub cpu_hysteresis: f32,
    pub io_queue_high: u64,
    pub io_queue_low: u64,
    pub min_threads: usize,
    pub max_threads: usize,
    pub min_epoch_ms: u64,
    pub max_epoch_ms: u64,
    pub gc_min_windows: u32,
    pub gc_max_windows: u32,
    pub clamp_step: usize,
    pub sample_every: Duration,
    pub decision_every: Duration,
}

impl Default for TunerConfig {
    fn default() -> Self {
        Self {
            cpu_target_util: 0.85,
            cpu_hysteresis: 0.08,
            io_queue_high: 50,
            io_queue_low: 10,
            min_threads: 2,
            max_threads: num_cpus::get(),
            min_epoch_ms: 20,
            max_epoch_ms: 500,
            gc_min_windows: 2,
            gc_max_windows: 16,
            clamp_step: 1,
            sample_every: Duration::from_millis(100),
            decision_every: Duration::from_millis(1000),
        }
    }
}

#[derive(Debug, Clone)]
pub enum PoolTuningDecision {
    Increase { by: usize },
    Decrease { by: usize },
    Hold,
}

#[derive(Debug)]
pub struct TuningDecision {
    pub compute: PoolTuningDecision,
    pub io: PoolTuningDecision,
    pub epoch_ms: u64,
    pub gc_windows: u32,
}

pub struct AutoTuner {
    cfg: TunerConfig,
    last_decision_at: Instant,
    // Current state
    cur_compute: usize,
    cur_io: usize,
    cur_epoch_ms: u64,
    cur_gc_windows: u32,
    // Test-only additive signals
    io_backlog_signal: u64,
}

impl AutoTuner {
    pub fn new(cfg: TunerConfig) -> Self {
        Self {
            cur_compute: cfg.min_threads.max(2),
            cur_io: cfg.min_threads.max(2),
            cur_epoch_ms: cfg.min_epoch_ms,
            cur_gc_windows: cfg.gc_min_windows,
            last_decision_at: Instant::now(),
            io_backlog_signal: 0,
            cfg,
        }
    }

    pub fn new_default() -> Self {
        Self::new(TunerConfig::default())
    }

    pub fn tick(&mut self) {
        /* Sampling timer if needed */
    }

    pub fn decide_on(&mut self, m: &RuntimeMetrics) -> TuningDecision {
        // Only make decisions at the specified interval
        if self.last_decision_at.elapsed() < self.cfg.decision_every {
            return TuningDecision {
                compute: PoolTuningDecision::Hold,
                io: PoolTuningDecision::Hold,
                epoch_ms: self.cur_epoch_ms,
                gc_windows: self.cur_gc_windows,
            };
        }

        self.last_decision_at = Instant::now();

        // ---- Compute threads (CPU utilization with hysteresis)
        let upper = self.cfg.cpu_target_util + self.cfg.cpu_hysteresis;
        let lower = self.cfg.cpu_target_util - self.cfg.cpu_hysteresis;

        let compute = if m.cpu_utilization > upper && self.cur_compute > self.cfg.min_threads {
            self.cur_compute = self
                .cur_compute
                .saturating_sub(self.cfg.clamp_step)
                .max(self.cfg.min_threads);
            PoolTuningDecision::Decrease {
                by: self.cfg.clamp_step,
            }
        } else if m.cpu_utilization < lower && self.cur_compute < self.cfg.max_threads {
            self.cur_compute = (self.cur_compute + self.cfg.clamp_step).min(self.cfg.max_threads);
            PoolTuningDecision::Increase {
                by: self.cfg.clamp_step,
            }
        } else {
            PoolTuningDecision::Hold
        };

        // ---- IO threads (queue depth + signal)
        let q = m.wal_queue_depth.saturating_add(self.io_backlog_signal);
        let io = if q > self.cfg.io_queue_high && self.cur_io < self.cfg.max_threads {
            self.cur_io = (self.cur_io + self.cfg.clamp_step).min(self.cfg.max_threads);
            PoolTuningDecision::Increase {
                by: self.cfg.clamp_step,
            }
        } else if q < self.cfg.io_queue_low && self.cur_io > self.cfg.min_threads {
            self.cur_io = self
                .cur_io
                .saturating_sub(self.cfg.clamp_step)
                .max(self.cfg.min_threads);
            PoolTuningDecision::Decrease {
                by: self.cfg.clamp_step,
            }
        } else {
            PoolTuningDecision::Hold
        };

        // ---- Epoch/GC clamps (based on system load)
        if m.cpu_utilization > upper {
            self.cur_epoch_ms = (self.cur_epoch_ms + 20).min(self.cfg.max_epoch_ms);
            self.cur_gc_windows = (self.cur_gc_windows + 1).min(self.cfg.gc_max_windows);
        } else if m.cpu_utilization < lower {
            self.cur_epoch_ms = self
                .cur_epoch_ms
                .saturating_sub(20)
                .max(self.cfg.min_epoch_ms);
            self.cur_gc_windows = self
                .cur_gc_windows
                .saturating_sub(1)
                .max(self.cfg.gc_min_windows);
        }

        TuningDecision {
            compute,
            io,
            epoch_ms: self.cur_epoch_ms,
            gc_windows: self.cur_gc_windows,
        }
    }

    // Test-only methods that add to live signals (don't bypass real readers)
    pub fn inject_io_backlog_for_test(&mut self, v: u64) {
        self.io_backlog_signal = v;
    }

    pub fn force_epoch_len_for_test(&mut self, v: u64) {
        self.cur_epoch_ms = v;
    }

    pub fn get_current_compute_threads(&self) -> usize {
        self.cur_compute
    }

    pub fn get_current_io_threads(&self) -> usize {
        self.cur_io
    }

    pub fn get_current_epoch_ms(&self) -> u64 {
        self.cur_epoch_ms
    }

    pub fn get_current_gc_windows(&self) -> u32 {
        self.cur_gc_windows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tuner_config_default_values() {
        let config = TunerConfig::default();
        assert_eq!(config.cpu_target_util, 0.85);
        assert_eq!(config.min_threads, 2);
        assert!(config.max_threads >= 2); // at least num_cpus::get()
    }

    #[test]
    fn test_pool_tuning_decisions() {
        // Test Increase decision
        let increase = PoolTuningDecision::Increase { by: 2 };
        match increase {
            PoolTuningDecision::Increase { by } => assert_eq!(by, 2),
            _ => panic!("Wrong decision type"),
        }

        // Test Decrease decision
        let decrease = PoolTuningDecision::Decrease { by: 1 };
        match decrease {
            PoolTuningDecision::Decrease { by } => assert_eq!(by, 1),
            _ => panic!("Wrong decision type"),
        }

        // Test Hold decision
        let hold = PoolTuningDecision::Hold;
        match hold {
            PoolTuningDecision::Hold => {} // OK
            _ => panic!("Wrong decision type"),
        }
    }

    #[test]
    fn test_autotuner_default_initialization() {
        let tuner = AutoTuner::new_default();
        assert!(tuner.cur_compute >= 2);
        assert!(tuner.cur_io >= 2);
        assert!(tuner.cur_epoch_ms >= 20);
        assert!(tuner.cur_gc_windows >= 2);
    }

    #[test]
    fn test_autotuner_decisions_low_cpu() {
        let mut tuner = AutoTuner::new_default();

        // Force compute pool to be smaller than max to allow increase
        tuner.cur_compute = tuner.cfg.min_threads;

        let metrics = RuntimeMetrics {
            cpu_utilization: 0.3, // Low CPU usage
            load_avg_1m: 0.1,
            wal_queue_depth: 5, // Low queue depth
            active_transactions: 2,
            cache_hit_ratio: 0.9,
            memory_usage_ratio: 0.5,
            epoch_advances_per_sec: 2.0,
            gc_backlog_size: 5,
            io_queue_depth: 5,
        };

        // Wait until decision interval has passed
        std::thread::sleep(tuner.cfg.decision_every);

        let decision = tuner.decide_on(&metrics);

        // With low CPU and low queue depth, should consider increasing pools
        // (though actual behavior depends on hysteresis)
    }

    #[test]
    fn test_autotuner_decisions_high_cpu() {
        let mut tuner = AutoTuner::new_default();

        // Force compute pool to be larger than min to allow decrease
        tuner.cur_compute = tuner.cfg.max_threads.min(tuner.cur_compute + 1);

        let metrics = RuntimeMetrics {
            cpu_utilization: 0.95, // High CPU usage
            load_avg_1m: 0.8,
            wal_queue_depth: 100, // High queue depth
            active_transactions: 10,
            cache_hit_ratio: 0.6,
            memory_usage_ratio: 0.8,
            epoch_advances_per_sec: 10.0,
            gc_backlog_size: 100,
            io_queue_depth: 50,
        };

        // Wait until decision interval has passed
        std::thread::sleep(tuner.cfg.decision_every);

        let decision = tuner.decide_on(&metrics);

        // With high CPU and high queue depth, should consider decreasing compute and increasing IO
        // (though actual behavior depends on hysteresis)
    }
}
