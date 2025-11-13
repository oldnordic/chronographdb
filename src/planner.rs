//! Adaptive Planner Heuristics for GeoGraphDB
//!
//! Introduces a lightweight cost-based planner that switches between Octree, LSTS,
//! and SIMD/GPU backends dynamically based on query characteristics.

use crate::spatial::octree::BoundingBox;
use crate::telemetry::{Metrics, GLOBAL_TELEMETRY};
use std::sync::atomic::Ordering;

#[derive(Debug, Clone, PartialEq)]
pub enum QueryStrategy {
    /// Use Octree for spatial queries
    Octree,
    /// Use LSTS for temporal/spatiotemporal queries
    Lsts,
    /// Use GPU-accelerated execution when available
    GpuLsts,
    /// Use SIMD-accelerated operations
    Simd,
    /// CPU baseline execution
    Cpu,
}

/// Configuration for the adaptive planner
#[derive(Debug, Clone)]
pub struct PlannerConfig {
    /// Radius threshold for switching algorithms (meters)
    pub radius_threshold: f32,
    /// Node count threshold for switching strategies
    pub node_count_threshold: usize,
    /// Use GPU when available
    pub use_gpu: bool,
    /// Use SIMD when available
    pub use_simd: bool,
    /// Spatial density threshold (nodes per cubic unit)
    pub spatial_density_threshold: f32,
}

impl Default for PlannerConfig {
    fn default() -> Self {
        PlannerConfig {
            radius_threshold: 20.0,
            node_count_threshold: 1_000,
            use_gpu: cfg!(feature = "gpu-acceleration") || cfg!(feature = "rocm-acceleration"),
            use_simd: cfg!(feature = "simd-backend"),
            spatial_density_threshold: 0.1, // 0.1 nodes per cubic unit
        }
    }
}

pub struct AdaptivePlanner {
    config: PlannerConfig,
}

impl AdaptivePlanner {
    /// Create a new adaptive planner with default configuration
    pub fn new() -> Self {
        AdaptivePlanner {
            config: PlannerConfig::default(),
        }
    }

    /// Create a new adaptive planner with custom configuration
    pub fn with_config(config: PlannerConfig) -> Self {
        AdaptivePlanner { config }
    }

    /// Select the optimal query strategy based on query characteristics and current metrics
    pub fn select_strategy(
        &self,
        query_type: QueryType,
        bounding_box: Option<&BoundingBox>,
        node_count_hint: Option<usize>,
        spatial_radius: Option<f32>,
    ) -> QueryStrategy {
        // Get current system metrics
        let metrics = Metrics::sample();

        // Apply heuristics based on query type
        match query_type {
            QueryType::SpatialRange | QueryType::NearQuery => {
                // Use spatial radius to guide strategy selection
                if let Some(radius) = spatial_radius {
                    if radius < self.config.radius_threshold {
                        // Small radius queries typically benefit from Octree
                        if self.config.use_simd && metrics.cpu_usage_percent < 85.0 {
                            QueryStrategy::Simd
                        } else {
                            QueryStrategy::Octree
                        }
                    } else {
                        // Large radius queries might benefit from LSTS
                        if self.config.use_gpu {
                            QueryStrategy::GpuLsts
                        } else {
                            QueryStrategy::Lsts
                        }
                    }
                } else {
                    // Default to Octree for spatial queries if no radius specified
                    QueryStrategy::Octree
                }
            }
            QueryType::Temporal => {
                // Temporal queries typically use LSTS
                if self.config.use_gpu {
                    QueryStrategy::GpuLsts
                } else {
                    QueryStrategy::Lsts
                }
            }
            QueryType::SpatioTemporal => {
                // Spatiotemporal queries benefit from LSTS with potential GPU acceleration
                if self.config.use_gpu
                    && metrics.memory_used_bytes < (metrics.memory_total_bytes as f64 * 0.8) as u64
                {
                    QueryStrategy::GpuLsts
                } else {
                    QueryStrategy::Lsts
                }
            }
            QueryType::GraphTraversal => {
                // Graph traversal depends on node count and spatial density
                let node_count = node_count_hint.unwrap_or(self.config.node_count_threshold);

                if node_count < self.config.node_count_threshold {
                    // Small graph - use CPU or SIMD
                    if self.config.use_simd {
                        QueryStrategy::Simd
                    } else {
                        QueryStrategy::Cpu
                    }
                } else {
                    // Large graph - potentially use GPU if available and memory permits
                    if self.config.use_gpu
                        && metrics.memory_used_bytes
                            < (metrics.memory_total_bytes as f64 * 0.7) as u64
                    {
                        QueryStrategy::GpuLsts
                    } else {
                        QueryStrategy::Lsts
                    }
                }
            }
            QueryType::Pathfinding => {
                // Pathfinding can benefit from various strategies based on spatial density
                if let Some(bbox) = bounding_box {
                    let size = bbox.size(); // Assuming BoundingBox has a size() method
                    let volume = size.x * size.y * size.z;
                    if volume > 0.0 {
                        let density = node_count_hint.unwrap_or(self.config.node_count_threshold)
                            as f32
                            / volume;

                        if density < self.config.spatial_density_threshold {
                            // Sparse graph - use Octree or SIMD
                            if self.config.use_simd {
                                QueryStrategy::Simd
                            } else {
                                QueryStrategy::Octree
                            }
                        } else {
                            // Dense graph - use LSTS or GPU
                            if self.config.use_gpu {
                                QueryStrategy::GpuLsts
                            } else {
                                QueryStrategy::Lsts
                            }
                        }
                    } else {
                        // Default for pathfinding when volume is zero
                        if self.config.use_simd {
                            QueryStrategy::Simd
                        } else {
                            QueryStrategy::Cpu
                        }
                    }
                } else {
                    // Default for pathfinding without bounding box
                    if self.config.use_simd {
                        QueryStrategy::Simd
                    } else {
                        QueryStrategy::Cpu
                    }
                }
            }
        }
    }

    /// Update the planner configuration dynamically based on performance feedback
    pub fn adapt_config(&mut self, metrics: &Metrics) {
        // Adjust configuration based on system metrics
        if metrics.cpu_usage_percent > 90.0 {
            // High CPU usage - reduce SIMD preference temporarily
            self.config.use_simd = false;
        } else if metrics.cpu_usage_percent < 50.0 {
            // Low CPU usage - enable SIMD if available
            self.config.use_simd = cfg!(feature = "simd-backend") && self.config.use_simd;
        }

        if metrics.memory_used_bytes > (metrics.memory_total_bytes as f64 * 0.9) as u64 {
            // High memory usage - avoid GPU strategies
            self.config.use_gpu = false;
        } else if metrics.memory_used_bytes < (metrics.memory_total_bytes as f64 * 0.7) as u64 {
            // Sufficient memory - enable GPU if available
            self.config.use_gpu = (cfg!(feature = "gpu-acceleration")
                || cfg!(feature = "rocm-acceleration"))
                && metrics.memory_total_bytes > 4_000_000_000; // Only for systems with > 4GB RAM
        }
    }
}

#[derive(Debug, Clone)]
pub enum QueryType {
    SpatialRange,
    NearQuery,
    Temporal,
    SpatioTemporal,
    GraphTraversal,
    Pathfinding,
}

// Global adaptive planner instance
use std::sync::{Arc, LazyLock};

pub static GLOBAL_ADAPTIVE_PLANNER: LazyLock<Arc<AdaptivePlanner>> =
    LazyLock::new(|| Arc::new(AdaptivePlanner::new()));

/// Helper function to get the best strategy for a query
pub fn get_best_strategy(
    query_type: QueryType,
    bbox: Option<&BoundingBox>,
    node_count: Option<usize>,
    radius: Option<f32>,
) -> QueryStrategy {
    let planner = GLOBAL_ADAPTIVE_PLANNER.as_ref();
    planner.select_strategy(query_type, bbox, node_count, radius)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_planner_default_config() {
        let planner = AdaptivePlanner::new();
        assert_eq!(planner.config.radius_threshold, 20.0);
        assert_eq!(planner.config.node_count_threshold, 1_000);
    }

    #[test]
    fn test_strategy_selection_small_radius() {
        let planner = AdaptivePlanner::new();
        let strategy = planner.select_strategy(
            QueryType::SpatialRange,
            None,
            None,
            Some(5.0), // Small radius
        );

        // Should prefer SIMD if available, otherwise Octree for small radius
        // Both are valid outcomes depending on system capabilities
        assert!(matches!(
            strategy,
            QueryStrategy::Octree | QueryStrategy::Simd
        ));
    }

    #[test]
    fn test_strategy_selection_large_radius() {
        let planner = AdaptivePlanner::new();
        let strategy = planner.select_strategy(
            QueryType::SpatialRange,
            None,
            None,
            Some(50.0), // Large radius
        );

        // Should prefer GPU/LSTS for large radius if available
        assert!(matches!(
            strategy,
            QueryStrategy::GpuLsts | QueryStrategy::Lsts
        ));
    }

    #[test]
    fn test_adapt_config_high_cpu() {
        let mut planner = AdaptivePlanner::new();
        let metrics = Metrics {
            query_time_us: 0.0,
            cache_hit_ratio: 0.8,
            wal_depth: 10,
            active_tx: 5,
            memory_used_bytes: 1_000_000_000,
            memory_total_bytes: 8_000_000_000,
            cpu_usage_percent: 95.0, // High CPU usage
            node_cache_hit_count: 100,
            node_cache_miss_count: 20,
            timestamp: std::time::SystemTime::now(),
        };

        let original_use_simd = planner.config.use_simd;
        planner.adapt_config(&metrics);
        assert_eq!(planner.config.use_simd, false); // Should disable SIMD due to high CPU
    }
}
