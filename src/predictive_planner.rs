//! Predictive Planner AI for GeoGraphDB
//!
//! Uses machine learning to predict optimal query execution strategies
//! based on historical telemetry and query characteristics

use crate::planner::{PlannerConfig, QueryStrategy};
use crate::telemetry::{Metrics, GLOBAL_TELEMETRY};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, SystemTime};

// Feature vectors for ML model input
#[derive(Debug, Clone, Default)]
pub struct QueryFeatureVector {
    pub spatial_range_radius: f32,
    pub result_set_size: usize,
    pub node_density: f32,
    pub query_complexity_score: f32,
    pub cpu_utilization: f64,
    pub memory_pressure: f64,
    pub active_transactions: usize,
    pub cache_hit_ratio: f64,
    pub io_latency: f64,
    pub temporal_scope: Duration, // For spatiotemporal queries
}

impl QueryFeatureVector {
    /// Create a feature vector from query parameters and system metrics
    pub fn from_query_and_metrics(
        spatial_radius: Option<f32>,
        expected_result_size: usize,
        bbox_volume: f32,
    ) -> Self {
        let metrics = Metrics::sample();

        let density = if bbox_volume > 0.0 {
            expected_result_size as f32 / bbox_volume
        } else {
            0.0 // Default for point queries
        };

        QueryFeatureVector {
            spatial_range_radius: spatial_radius.unwrap_or(1.0),
            result_set_size: expected_result_size,
            node_density: density,
            query_complexity_score: Self::estimate_complexity(spatial_radius, expected_result_size),
            cpu_utilization: metrics.cpu_usage_percent,
            memory_pressure: (metrics.memory_used_bytes as f64)
                / (metrics.memory_total_bytes as f64),
            active_transactions: metrics.active_tx,
            cache_hit_ratio: metrics.cache_hit_ratio,
            io_latency: 0.0, // Would come from WAL/io metrics
            temporal_scope: Duration::from_secs(3600), // Placeholder
        }
    }

    /// Estimate query complexity based on spatial and result size factors
    fn estimate_complexity(radius: Option<f32>, result_size: usize) -> f32 {
        let rad_factor = radius.unwrap_or(1.0).log(std::f32::consts::E).max(0.1);
        let size_factor = (result_size as f32).log(std::f32::consts::E).max(0.1);
        (rad_factor + size_factor) / 2.0
    }

    /// Normalize features to [0, 1] range for ML model
    pub fn normalize(&self) -> [f32; 10] {
        [
            // Normalize spatial range (assuming max of 1000 units)
            (self.spatial_range_radius / 1000.0).clamp(0.0, 1.0),
            // Normalize result set size (assuming max of 100,000)
            (self.result_set_size as f32 / 100_000.0).clamp(0.0, 1.0),
            // Density is already a ratio but may need clamping
            self.node_density.clamp(0.0, 1.0),
            // Complexity score normalized
            self.query_complexity_score.clamp(0.0, 10.0) / 10.0,
            // CPU utilization already in [0, 1] range (from 0-100%)
            ((self.cpu_utilization / 100.0) as f32).clamp(0.0, 1.0),
            // Memory pressure already in [0, 1] range
            (self.memory_pressure as f32).clamp(0.0, 1.0),
            // Active transactions normalized (assuming max 1000)
            (self.active_transactions as f32 / 1000.0).clamp(0.0, 1.0),
            // Cache hit ratio already in [0, 1] range
            (self.cache_hit_ratio as f32).clamp(0.0, 1.0),
            // IO latency normalized (assuming max 100ms)
            ((self.io_latency / 100.0) as f32).clamp(0.0, 1.0),
            // Temporal scope normalized (assuming max 1 day)
            (self.temporal_scope.as_secs_f32() / 86400.0).clamp(0.0, 1.0),
        ]
    }
}

/// Simple linear regression model for predicting optimal strategy
/// In practice, this would be replaced with a more sophisticated ML model
pub struct LinearPredictionModel {
    weights: [f32; 10], // Weights for each feature
    bias: f32,          // Bias term
    strategy_mapping: HashMap<usize, QueryStrategy>,
}

impl Default for LinearPredictionModel {
    fn default() -> Self {
        Self::new()
    }
}

impl LinearPredictionModel {
    pub fn new() -> Self {
        // Initialize with neutral weights (would be trained in real system)
        Self {
            weights: [0.1; 10],
            bias: 0.0,
            strategy_mapping: HashMap::from([
                (0, QueryStrategy::Octree),  // Low score = spatial trees
                (1, QueryStrategy::Lsts),    // Mid score = LSTS
                (2, QueryStrategy::Simd),    // High score = SIMD
                (3, QueryStrategy::GpuLsts), // Highest score = GPU
            ]),
        }
    }

    /// Predict the optimal strategy for a given feature vector
    pub fn predict(&self, features: &QueryFeatureVector) -> QueryStrategy {
        let normalized_features = features.normalize();
        let score: f32 = normalized_features
            .iter()
            .zip(self.weights.iter())
            .map(|(f, w)| f * w)
            .sum::<f32>()
            + self.bias;

        // Map the continuous score to discrete strategy indices
        let strategy_idx = (score * 4.0) as usize % 4; // Maps to 0-3
        self.strategy_mapping
            .get(&strategy_idx)
            .cloned()
            .unwrap_or(QueryStrategy::Octree) // Default fallback
    }

    /// Update model weights based on new performance feedback
    pub fn update_weights(
        &mut self,
        features: &QueryFeatureVector,
        actual_latency_us: f64,
        predicted_strategy: &QueryStrategy,
    ) {
        let normalized_features = features.normalize();
        let prediction_score = normalized_features
            .iter()
            .zip(self.weights.iter())
            .map(|(f, w)| f * w)
            .sum::<f32>()
            + self.bias;

        // Simple gradient descent update (learning rate = 0.01)
        let learning_rate = 0.01;
        let error =
            self.calculate_reward(actual_latency_us, predicted_strategy) as f32 - prediction_score;

        for (weight, &feature) in self.weights.iter_mut().zip(normalized_features.iter()) {
            *weight += learning_rate * error * feature;
        }
        self.bias += learning_rate * error;
    }

    /// Calculate reward based on performance - higher for better performance
    fn calculate_reward(&self, actual_latency_us: f64, strategy: &QueryStrategy) -> f64 {
        // Lower latency gets higher reward
        let base_reward = 1.0 / (actual_latency_us + 1.0); // +1 to prevent division by zero

        // Boost reward for computationally efficient strategies when appropriate
        match strategy {
            QueryStrategy::Octree => base_reward,
            QueryStrategy::Lsts => base_reward * 1.05,
            QueryStrategy::Simd => {
                if actual_latency_us < 100.0 {
                    base_reward * 1.15 // SIMD is rewarded when it performs well
                } else {
                    base_reward * 0.9 // Penalized when not beneficial
                }
            }
            QueryStrategy::GpuLsts => {
                if actual_latency_us < 200.0 {
                    // GPU may have higher baseline but better scale
                    base_reward * 1.2
                } else {
                    base_reward * 0.85
                }
            }
            QueryStrategy::Cpu => base_reward, // Default CPU strategy
        }
    }
}

#[derive(Debug)]
pub struct PredictionHistory {
    pub features: QueryFeatureVector,
    pub predicted_strategy: QueryStrategy,
    pub actual_latency_us: f64,
    pub timestamp: SystemTime,
}

/// Global predictive planner instance
pub static GLOBAL_PREDICTIVE_PLANNER: LazyLock<Arc<Mutex<PredictivePlanner>>> =
    LazyLock::new(|| Arc::new(Mutex::new(PredictivePlanner::new())));

pub struct PredictivePlanner {
    model: LinearPredictionModel,
    prediction_history: Vec<PredictionHistory>,
    training_frequency: Duration, // How often to update the model
    last_training: SystemTime,
}

impl Default for PredictivePlanner {
    fn default() -> Self {
        Self::new()
    }
}

impl PredictivePlanner {
    pub fn new() -> Self {
        Self {
            model: LinearPredictionModel::new(),
            prediction_history: Vec::new(),
            training_frequency: Duration::from_secs(300), // Update every 5 minutes
            last_training: SystemTime::now(),
        }
    }

    /// Predict the optimal strategy for a query
    pub fn predict_strategy(&mut self, features: QueryFeatureVector) -> QueryStrategy {
        let predicted_strategy = self.model.predict(&features);

        // Store for later training
        self.prediction_history.push(PredictionHistory {
            features,
            predicted_strategy: predicted_strategy.clone(),
            actual_latency_us: 0.0, // Will be filled in later
            timestamp: SystemTime::now(),
        });

        // Trim history to prevent unlimited growth
        if self.prediction_history.len() > 1000 {
            self.prediction_history.drain(0..500);
        }

        predicted_strategy
    }

    /// Report actual performance to enable model training
    pub fn record_actual_performance(
        &mut self,
        features: &QueryFeatureVector,
        actual_latency_us: f64,
    ) {
        // Find the most recent prediction for similar features and update it
        if let Some(prediction) = self.prediction_history.iter_mut().rev().find(|pred| {
            // Simple similarity check - in practice this would be more sophisticated
            (pred.features.spatial_range_radius - features.spatial_range_radius).abs() < 1.0
                && (pred.features.result_set_size as f32 - features.result_set_size as f32).abs()
                    < 10.0
        }) {
            prediction.actual_latency_us = actual_latency_us;

            // Update model if enough time has passed since last training
            if SystemTime::now()
                .duration_since(self.last_training)
                .unwrap_or(Duration::ZERO)
                > self.training_frequency
            {
                self.train_model();
                self.last_training = SystemTime::now();
            }
        }
    }

    /// Train the model on recent prediction-performance pairs
    fn train_model(&mut self) {
        for history in &self.prediction_history {
            if history.actual_latency_us > 0.0 {
                // Only train on completed queries
                self.model.update_weights(
                    &history.features,
                    history.actual_latency_us,
                    &history.predicted_strategy,
                );
            }
        }
    }

    /// Get the underlying model for inspection/testing
    pub fn model(&self) -> &LinearPredictionModel {
        &self.model
    }
}

/// Convenience function to get prediction
pub fn predict_best_strategy(
    spatial_radius: Option<f32>,
    expected_result_size: usize,
    bbox_volume: f32,
) -> QueryStrategy {
    let features = QueryFeatureVector::from_query_and_metrics(
        spatial_radius,
        expected_result_size,
        bbox_volume,
    );

    let mut planner = GLOBAL_PREDICTIVE_PLANNER.lock().unwrap();
    planner.predict_strategy(features)
}

/// Function to record actual performance after query execution
pub fn record_query_performance(original_features: &QueryFeatureVector, actual_latency_us: f64) {
    let mut planner = GLOBAL_PREDICTIVE_PLANNER.lock().unwrap();
    planner.record_actual_performance(original_features, actual_latency_us);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_feature_vector_creation() {
        let features = QueryFeatureVector::from_query_and_metrics(
            Some(10.0), // radius
            100,        // result size
            1000.0,     // volume
        );

        assert_eq!(features.spatial_range_radius, 10.0);
        assert_eq!(features.result_set_size, 100);
        assert!((features.node_density - 0.1).abs() < f32::EPSILON); // 100/1000 = 0.1
    }

    #[test]
    fn test_feature_normalization() {
        let features = QueryFeatureVector {
            spatial_range_radius: 500.0, // Half of our assumed max (1000)
            result_set_size: 50_000,     // Half of our assumed max (100k)
            node_density: 0.5,
            query_complexity_score: 5.0, // Half of our assumed max (10)
            cpu_utilization: 50.0,       // 50%
            memory_pressure: 0.5,        // 50%
            active_transactions: 500,    // Half of our assumed max (1000)
            cache_hit_ratio: 0.75,       // 75%
            io_latency: 50.0,            // Half of our assumed max (100ms)
            temporal_scope: Duration::from_secs(43200), // Half of our assumed max (1 day = 86400s)
        };

        let normalized = features.normalize();

        // All values should be between 0 and 1
        for val in &normalized {
            assert!(
                0.0 <= *val && *val <= 1.0,
                "Value {} is not in [0,1] range",
                val
            );
        }

        // The first value should be approximately 0.5 (500/1000)
        assert!((normalized[0] - 0.5).abs() < 0.01);
    }

    #[test]
    fn test_prediction_model() {
        let model = LinearPredictionModel::new();
        let features = QueryFeatureVector::default();

        let strategy = model.predict(&features);
        // The strategy should be one of the mapped ones
        assert!(matches!(
            strategy,
            QueryStrategy::Octree
                | QueryStrategy::Lsts
                | QueryStrategy::Simd
                | QueryStrategy::GpuLsts
        ));
    }

    #[test]
    fn test_predictive_planner() {
        let mut planner = PredictivePlanner::new();

        let features = QueryFeatureVector::from_query_and_metrics(Some(5.0), 10, 100.0);

        let strategy = planner.predict_strategy(features.clone());
        assert!(matches!(
            strategy,
            QueryStrategy::Octree
                | QueryStrategy::Lsts
                | QueryStrategy::Simd
                | QueryStrategy::GpuLsts
        ));

        // Record performance
        planner.record_actual_performance(&features, 100.0);

        // After recording performance, the prediction history should have an entry
        assert!(!planner.prediction_history.is_empty());
    }

    #[test]
    fn test_predict_best_strategy_helper() {
        let strategy = predict_best_strategy(Some(10.0), 50, 500.0);
        assert!(matches!(
            strategy,
            QueryStrategy::Octree
                | QueryStrategy::Lsts
                | QueryStrategy::Simd
                | QueryStrategy::GpuLsts
        ));
    }
}
