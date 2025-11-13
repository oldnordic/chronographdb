#![cfg(feature = "simd-backend")]

use geographdb_prototype::acceleration::compute_backend::{
    best_available_backend, BackendKind, BitsetOp, ComputeBackend, CpuComputeBackend,
    DistanceMetric,
};

fn build_positions() -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let xs = (0..128).map(|i| i as f32 * 0.5).collect::<Vec<_>>();
    let ys = (0..128).map(|i| (i as f32).sin()).collect::<Vec<_>>();
    let zs = (0..128).map(|i| (i as f32).cos()).collect::<Vec<_>>();
    (xs, ys, zs)
}

#[test]
fn simd_matches_cpu_filters() {
    let (xs, ys, zs) = build_positions();
    let mut cpu_mask = vec![0u8; xs.len()];
    let mut simd_mask = vec![0u8; xs.len()];

    let cpu = std::sync::Arc::new(CpuComputeBackend::new());
    let simd = best_available_backend(Some(BackendKind::Simd));

    cpu.distance_filter(
        DistanceMetric::L2Squared,
        &xs,
        &ys,
        &zs,
        1.0,
        0.0,
        0.0,
        25.0,
        &mut cpu_mask,
    )
    .unwrap();

    simd.distance_filter(
        DistanceMetric::L2Squared,
        &xs,
        &ys,
        &zs,
        1.0,
        0.0,
        0.0,
        25.0,
        &mut simd_mask,
    )
    .unwrap();

    assert_eq!(cpu_mask, simd_mask);

    let begin = (0..128).map(|i| i as u64 * 10).collect::<Vec<_>>();
    let end = (0..128).map(|i| i as u64 * 10 + 15).collect::<Vec<_>>();
    let mut cpu_time = vec![0u8; begin.len()];
    let mut simd_time = vec![0u8; begin.len()];

    cpu.temporal_overlap_filter(&begin, &end, 55, 95, &mut cpu_time)
        .unwrap();
    simd.temporal_overlap_filter(&begin, &end, 55, 95, &mut simd_time)
        .unwrap();
    assert_eq!(cpu_time, simd_time);

    let left = vec![0xAAu8; 256];
    let right = vec![0x0Fu8; 256];
    let mut cpu_bits = vec![0u8; left.len()];
    let mut simd_bits = vec![0u8; left.len()];
    cpu.bitset_op(&left, &right, BitsetOp::And, &mut cpu_bits)
        .unwrap();
    simd.bitset_op(&left, &right, BitsetOp::And, &mut simd_bits)
        .unwrap();
    assert_eq!(cpu_bits, simd_bits);

    let begin = (0..128).map(|i| i as u64 * 5).collect::<Vec<_>>();
    let end = (0..128).map(|i| i as u64 * 5 + 8).collect::<Vec<_>>();
    let mut cpu_spatiotemporal = vec![0u8; begin.len()];
    let mut simd_spatiotemporal = vec![0u8; begin.len()];

    cpu.spatiotemporal_l2_mask(
        &xs,
        &ys,
        &zs,
        &begin,
        &end,
        1.0,
        0.0,
        0.0,
        25.0,
        10,
        80,
        &mut cpu_spatiotemporal,
    )
    .unwrap();

    simd.spatiotemporal_l2_mask(
        &xs,
        &ys,
        &zs,
        &begin,
        &end,
        1.0,
        0.0,
        0.0,
        25.0,
        10,
        80,
        &mut simd_spatiotemporal,
    )
    .unwrap();

    assert_eq!(cpu_spatiotemporal, simd_spatiotemporal);
}
