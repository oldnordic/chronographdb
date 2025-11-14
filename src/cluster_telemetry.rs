//! Cluster-wide Telemetry Aggregation System for GeoGraphDB
//!
//! Aggregates metrics across nodes and shares hot-region/epoch data for coordinated tuning

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, LazyLock, Mutex,
};
use std::time::{Duration, SystemTime};
use tokio::sync::broadcast;

// Node identifier in a cluster
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NodeId(u64);

impl NodeId {
    pub fn new(id: u64) -> Self {
        NodeId(id)
    }

    pub fn as_u64(&self) -> u64 {
        self.0
    }
}

// Cluster-wide aggregated metrics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClusterMetrics {
    pub node_id: NodeId,
    pub local_metrics: crate::telemetry::Metrics,
    pub timestamp: SystemTime,
    pub node_load_percent: f64,  // Overall system load (0-100)
    pub hot_region_count: usize, // Count of frequently accessed areas
    pub average_response_time_us: f64,
    pub cluster_wide_qps: f64, // Across all nodes
    pub total_data_size_bytes: u64,
    pub replication_factor: u8,
}

impl ClusterMetrics {
    pub fn new(node_id: NodeId, local_metrics: crate::telemetry::Metrics) -> Self {
        ClusterMetrics {
            node_id,
            local_metrics,
            timestamp: SystemTime::now(),
            node_load_percent: 0.0,        // Calculated based on local metrics
            hot_region_count: 0,           // Would come from hotspot detection
            average_response_time_us: 0.0, // Would be computed from recent queries
            cluster_wide_qps: 0.0,         // Would be aggregated across cluster
            total_data_size_bytes: 0,      // Would be computed from all nodes
            replication_factor: 1,
        }
    }
}

// Shared state for cluster telemetry
pub struct ClusterTelemetryBus {
    /// Broadcast channel for distributing metrics to all nodes
    pub channel: broadcast::Sender<ClusterMetrics>,

    /// Local cache of metrics from other nodes
    pub node_metrics: Arc<Mutex<HashMap<NodeId, VecDeque<ClusterMetrics>>>>,

    /// Hot region map
    pub hot_regions: Arc<Mutex<HashMap<String, usize>>>, // Region identifier -> access count

    /// Cluster epoch coordination
    pub cluster_epoch_manager: Arc<Mutex<ClusterEpoch>>,
}

impl ClusterTelemetryBus {
    pub fn new() -> Result<Self> {
        let (sender, _) = broadcast::channel(100);

        Ok(ClusterTelemetryBus {
            channel: sender,
            node_metrics: Arc::new(Mutex::new(HashMap::new())),
            hot_regions: Arc::new(Mutex::new(HashMap::new())),
            cluster_epoch_manager: Arc::new(Mutex::new(ClusterEpoch::new())),
        })
    }

    pub fn broadcast_metrics(&self, metrics: ClusterMetrics) -> Result<()> {
        // Send metrics to the broadcast channel
        let _ = self.channel.send(metrics);
        Ok(())
    }

    /// Record a hot region access
    pub fn record_hot_region(&self, region: &str) {
        let mut hot_regions = self.hot_regions.lock().unwrap();
        *hot_regions.entry(region.to_string()).or_insert(0) += 1;
    }

    /// Get cluster-wide metrics for decision making
    pub fn get_cluster_wide_metrics(&self) -> HashMap<NodeId, Vec<ClusterMetrics>> {
        let node_metrics = self.node_metrics.lock().unwrap();
        node_metrics
            .iter()
            .map(|(id, deque)| (*id, deque.iter().cloned().collect()))
            .collect()
    }

    /// Get regions experiencing high access frequency cluster-wide
    pub fn get_hot_regions(&self) -> Vec<(String, usize)> {
        let hot_regions = self.hot_regions.lock().unwrap();
        let mut regions: Vec<_> = hot_regions.iter().map(|(k, v)| (k.clone(), *v)).collect();
        regions.sort_by(|a, b| b.1.cmp(&a.1)); // Sort by access count, descending
        regions
    }

    /// Get current cluster epoch
    pub fn get_current_epoch(&self) -> u64 {
        let epoch_manager = self.cluster_epoch_manager.lock().unwrap();
        epoch_manager.current_epoch
    }

    /// Advance cluster epoch globally
    pub fn advance_epoch(&self) -> u64 {
        let mut epoch_manager = self.cluster_epoch_manager.lock().unwrap();
        epoch_manager.advance()
    }
}

#[derive(Debug)]
pub struct ClusterEpoch {
    current_epoch: u64,
    last_advance: SystemTime,
    min_advance_interval: Duration,
}

impl ClusterEpoch {
    fn new() -> Self {
        Self {
            current_epoch: 0,
            last_advance: SystemTime::now(),
            min_advance_interval: Duration::from_millis(100), // Minimum advance interval
        }
    }

    fn advance(&mut self) -> u64 {
        let now = SystemTime::now();
        if now
            .duration_since(self.last_advance)
            .unwrap_or(Duration::ZERO)
            >= self.min_advance_interval
        {
            self.current_epoch += 1;
            self.last_advance = now;
        }
        self.current_epoch
    }

    fn current(&self) -> u64 {
        self.current_epoch
    }
}

// Global cluster telemetry instance
pub static GLOBAL_CLUSTER_TELEMETRY: LazyLock<Arc<ClusterTelemetryBus>> = LazyLock::new(|| {
    Arc::new(ClusterTelemetryBus::new().expect("Failed to create cluster telemetry bus"))
});

#[derive(Debug, Clone)]
pub struct ClusterConfiguration {
    pub node_count: usize,
    pub total_memory_bytes: u64,
    pub network_bandwidth_mbps: f64,
    pub replication_factor: u8,
    pub sharding_strategy: ShardingStrategy,
}

#[derive(Debug, Clone, Default)]
pub enum ShardingStrategy {
    /// Shard by spatial regions
    #[default]
    Spatial,
    /// Shard by temporal windows
    Temporal,
    /// Shard by consistent hashing
    ConsistentHashing,
}

/// Service to periodically collect and aggregate cluster metrics
pub struct ClusterMetricsCollector {
    telemetry_bus: Arc<ClusterTelemetryBus>,
    collection_interval: Duration,
    is_running: Arc<AtomicBool>,
}

impl ClusterMetricsCollector {
    pub fn new(telemetry_bus: Arc<ClusterTelemetryBus>) -> Self {
        Self {
            telemetry_bus,
            collection_interval: Duration::from_secs(1), // Collect metrics every second
            is_running: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn start(&self) -> Result<()> {
        self.is_running
            .store(true, std::sync::atomic::Ordering::Relaxed);

        let bus = self.telemetry_bus.clone();
        let running = self.is_running.clone();
        let interval = self.collection_interval;

        std::thread::spawn(move || {
            while running.load(std::sync::atomic::Ordering::Relaxed) {
                // Collect local metrics
                let local_metrics = crate::telemetry::Metrics::sample();
                let node_id = NodeId::new(0); // Placeholder - would come from actual node identity

                let cluster_metrics = ClusterMetrics::new(node_id, local_metrics);

                // Broadcast to cluster
                if let Err(e) = bus.broadcast_metrics(cluster_metrics) {
                    eprintln!("Error broadcasting cluster metrics: {e}");
                }

                std::thread::sleep(interval);
            }
        });

        Ok(())
    }

    pub fn stop(&self) {
        self.is_running
            .store(false, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_node_id() {
        let node_id = NodeId::new(123);
        assert_eq!(node_id.as_u64(), 123);
    }

    #[test]
    fn test_cluster_metrics_creation() {
        let local_metrics = crate::telemetry::Metrics {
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

        let cluster_metrics = ClusterMetrics::new(NodeId::new(1), local_metrics.clone());
        assert_eq!(cluster_metrics.node_id.as_u64(), 1);
        assert_eq!(cluster_metrics.local_metrics.query_time_us, 100.0);
    }

    #[test]
    fn test_cluster_telemetry_bus() {
        let bus = ClusterTelemetryBus::new().unwrap();

        // Test hot region tracking
        bus.record_hot_region("region_A");
        bus.record_hot_region("region_A");
        bus.record_hot_region("region_B");

        let hot_regions = bus.get_hot_regions();
        assert!(!hot_regions.is_empty());

        let top_region = &hot_regions[0];
        assert_eq!(top_region.0, "region_A");
        assert_eq!(top_region.1, 2); // "region_A" was accessed twice
    }

    #[test]
    fn test_cluster_epoch_management() {
        let bus = ClusterTelemetryBus::new().unwrap();

        let epoch1 = bus.get_current_epoch();
        let epoch2 = bus.advance_epoch();

        assert!(epoch2 >= epoch1);
    }

    #[test]
    fn test_cluster_configuration_default() {
        let config = ClusterConfiguration {
            node_count: 3,
            total_memory_bytes: 24 * 1024 * 1024 * 1024, // 24GB
            network_bandwidth_mbps: 1000.0,              // 1Gbps
            replication_factor: 3,
            sharding_strategy: ShardingStrategy::default(),
        };

        match config.sharding_strategy {
            ShardingStrategy::Spatial => (),
            _ => panic!("Expected default sharding strategy to be Spatial"),
        }
    }
}
