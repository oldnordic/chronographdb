//! Benchmarking for GeoGraphDB Performance Intelligence System

use criterion::{criterion_group, criterion_main, Criterion};

// Benchmark basic metrics sampling
fn bench_metrics_sampling(c: &mut Criterion) {
    use geographdb_prototype::telemetry::Metrics;

    c.bench_function("metrics_sampling", |b| {
        b.iter(|| {
            let _metrics = Metrics::sample();
        })
    });
}

// Benchmark workload profiler operations
fn bench_workload_profiler_operations(c: &mut Criterion) {
    use geographdb_prototype::workload_profiler::{QueryInfo, QueryType, WorkloadProfiler};
    use std::time::Duration;

    let mut profiler = WorkloadProfiler::new(Duration::from_secs(300));

    c.bench_function("workload_profiler_record_query", |b| {
        b.iter(|| {
            profiler.record_query(QueryInfo {
                query_type: QueryType::SpatialRange,
                timestamp: std::time::SystemTime::now(),
                spatial_radius: Some(10.0),
                is_range_query: true,
                num_results: 10,
                is_write: false,
                spatial_density: Some(0.1),
                execution_time_us: 100, // Changed to u64
            });
        })
    });

    // Add query to ensure we have data for classification
    profiler.record_query(QueryInfo {
        query_type: QueryType::SpatialRange,
        timestamp: std::time::SystemTime::now(),
        spatial_radius: Some(10.0),
        is_range_query: true,
        num_results: 10,
        is_write: false,
        spatial_density: Some(0.1),
        execution_time_us: 100,
    });

    c.bench_function("workload_profiler_classification", |b| {
        b.iter(|| {
            profiler.update_workload_classification(); // Fixed method name
            let _workload_type = profiler.get_workload_type();
        })
    });
}

// Benchmark adaptive planner strategy selection
fn bench_adaptive_planner(c: &mut Criterion) {
    use geographdb_prototype::planner::{
        AdaptivePlanner, QueryStrategy, QueryType as PlannerQueryType,
    };
    use geographdb_prototype::spatial::octree::BoundingBox;
    use glam::Vec3;

    let planner = AdaptivePlanner::new();

    c.bench_function("adaptive_planner_select_strategy", |b| {
        b.iter(|| {
            let bbox = BoundingBox::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 10.0));

            let _strategy = planner.select_strategy(
                PlannerQueryType::SpatialRange,
                Some(&bbox),
                Some(1000), // node count hint
                Some(5.0),  // spatial radius hint
            );
        })
    });
}

// Benchmark the auto-tuner decisions
fn bench_auto_tuner(c: &mut Criterion) {
    use geographdb_prototype::auto_tuner::AutoTuner;
    use geographdb_prototype::telemetry::Metrics;

    let tuner = AutoTuner::new();
    let metrics = Metrics::sample();

    c.bench_function("auto_tuner_apply_tuning", |b| {
        b.iter(|| {
            // Create a tuning function call based on real implementation
            use geographdb_prototype::auto_tuner::tune;
            let _result = tune(tuner.state.as_ref(), &(&metrics).into());
        })
    });
}

criterion_group!(
    benches,
    bench_metrics_sampling,
    bench_workload_profiler_operations,
    bench_adaptive_planner,
    bench_auto_tuner
);

criterion_main!(benches);
