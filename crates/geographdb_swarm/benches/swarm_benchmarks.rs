use criterion::{black_box, criterion_group, criterion_main, Criterion};
use geographdb_swarm::*;
use glam::Vec3;

fn bench_gossip_latency(c: &mut Criterion) {
    c.bench_function("gossip_latency_10_landmarks", |b| {
        let rt = tokio::runtime::Runtime::new().unwrap();
        b.iter(|| {
            rt.block_on(async {
                let mut mapper = collaborative_mapping::CollaborativeMapper::new("drone_a".to_string());
                for i in 0..10 {
                    let landmark = collaborative_mapping::LandmarkObservation {
                        id: i,
                        position: Vec3::new(i as f32 * 10.0, 0.0, 0.0),
                        confidence: 0.9,
                        observer_id: "drone_a".to_string(),
                        timestamp: i as u64,
                    };
                    mapper.observe_landmark(landmark).await;
                }
                black_box(mapper.gossip_round().await)
            })
        })
    });
}

fn bench_4d_temporal_query(c: &mut Criterion) {
    let mut octree = spatiotemporal::SpatiotemporalOctree::new();
    for i in 0..1000 {
        let landmark = collaborative_mapping::LandmarkObservation {
            id: i,
            position: Vec3::new(i as f32, 0.0, 0.0),
            confidence: 0.9,
            observer_id: "test".to_string(),
            timestamp: i as u64,
        };
        octree.insert_4d(landmark.position, landmark, i);
    }

    c.bench_function("temporal_query_1k_landmarks", |b| {
        b.iter(|| {
            octree.query_at_time(
                black_box(Vec3::new(500.0, 0.0, 0.0)),
                black_box(500),
                black_box(10.0),
            )
        })
    });
}

fn bench_formation_control_loop(c: &mut Criterion) {
    let mut controller = formation_control::FormationController::new(
        formation_control::FormationPattern::VFormation {
            spacing: 10.0,
            angle: 45.0,
        },
    );

    controller.springs.push(formation_control::SpringConstraint::new(
        "drone_a".to_string(),
        "drone_b".to_string(),
        10.0, 1.0, 0.1,
    ));

    controller.repulsion.push(formation_control::RepulsionField::new(5.0, 2.0));

    let pos_a = Vec3::new(0.0, 0.0, 0.0);
    let peers = vec![("drone_b".to_string(), Vec3::new(10.0, 0.0, 0.0))];

    c.bench_function("formation_control_loop", |b| {
        b.iter(|| {
            controller.compute_setpoint(
                black_box(&"drone_a".to_string()),
                black_box(pos_a),
                black_box(&peers),
            )
        })
    });
}

fn bench_landmark_insertion(c: &mut Criterion) {
    c.bench_function("landmark_insertion", |b| {
        let rt = tokio::runtime::Runtime::new().unwrap();
        b.iter(|| {
            rt.block_on(async {
                let mut mapper = collaborative_mapping::CollaborativeMapper::new("drone_a".to_string());
                let landmark = collaborative_mapping::LandmarkObservation {
                    id: 1,
                    position: Vec3::new(100.0, 200.0, 50.0),
                    confidence: 0.9,
                    observer_id: "drone_a".to_string(),
                    timestamp: 0,
                };
                black_box(mapper.observe_landmark(landmark).await)
            })
        })
    });
}

fn bench_region_query(c: &mut Criterion) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut mapper = rt.block_on(async {
        let mut m = collaborative_mapping::CollaborativeMapper::new("drone_a".to_string());
        // Pre-populate with landmarks
        for i in 0..100 {
            let landmark = collaborative_mapping::LandmarkObservation {
                id: i,
                position: Vec3::new(i as f32 * 10.0, 0.0, 0.0),
                confidence: 0.9,
                observer_id: "drone_a".to_string(),
                timestamp: i as u64,
            };
            m.observe_landmark(landmark).await;
        }
        m
    });

    c.bench_function("region_query_100_landmarks", |b| {
        b.iter(|| {
            mapper.query_region(black_box(Vec3::new(50.0, 0.0, 0.0)), black_box(100.0))
        })
    });
}

criterion_group!(
    benches,
    bench_gossip_latency,
    bench_4d_temporal_query,
    bench_formation_control_loop,
    bench_landmark_insertion,
    bench_region_query
);
criterion_main!(benches);
