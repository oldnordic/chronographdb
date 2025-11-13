#![cfg(feature = "simd-backend")]

use geographdb_prototype::acceleration::compute_backend::{
    best_available_backend, BackendKind, DistanceMetric,
};
use proptest::prelude::*;
use rand::{Rng, SeedableRng};
use std::env;

fn gen_positions(seed: u64, n: usize) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
    let mut x = Vec::with_capacity(n);
    let mut y = Vec::with_capacity(n);
    let mut z = Vec::with_capacity(n);
    for _ in 0..n {
        x.push(rng.gen::<f32>() * 100.0 - 50.0);
        y.push(rng.gen::<f32>() * 100.0 - 50.0);
        z.push(rng.gen::<f32>() * 100.0 - 50.0);
    }
    (x, y, z)
}

fn gen_windows(seed: u64, n: usize) -> (Vec<u64>, Vec<u64>) {
    let mut rng = rand::rngs::StdRng::seed_from_u64(seed ^ 0xDEADBEEF);
    let mut begin = Vec::with_capacity(n);
    let mut end = Vec::with_capacity(n);
    for _ in 0..n {
        let s = rng.gen_range(0..100_000u64);
        let len = rng.gen_range(0..500u64);
        begin.push(s);
        end.push(s + len);
    }
    (begin, end)
}

#[test]
fn simd_vs_cpu_distance_mask_parity() {
    env::remove_var("GEODB_BACKEND");
    let n = 100_000;
    let (px, py, pz) = gen_positions(42, n);
    let (qx, qy, qz) = (0.15_f32, -0.4_f32, 0.9_f32);
    let r2 = 25.0_f32;

    let cpu = best_available_backend(Some(BackendKind::Cpu));
    let simd = best_available_backend(Some(BackendKind::Simd));

    let mut m_cpu = vec![0u8; n];
    let mut m_simd = vec![0u8; n];

    cpu.distance_filter(
        DistanceMetric::L2Squared,
        &px,
        &py,
        &pz,
        qx,
        qy,
        qz,
        r2,
        &mut m_cpu,
    )
    .unwrap();
    simd.distance_filter(
        DistanceMetric::L2Squared,
        &px,
        &py,
        &pz,
        qx,
        qy,
        qz,
        r2,
        &mut m_simd,
    )
    .unwrap();

    assert_eq!(m_cpu, m_simd, "SIMD distance mask must match CPU");
}

#[test]
fn simd_vs_cpu_temporal_mask_parity() {
    let n = 100_000;
    let (begin, end) = gen_windows(7, n);
    let (win_begin, win_end) = (10_000_u64, 20_000_u64);

    let cpu = best_available_backend(Some(BackendKind::Cpu));
    let simd = best_available_backend(Some(BackendKind::Simd));

    let mut m_cpu = vec![0u8; n];
    let mut m_simd = vec![0u8; n];

    cpu.temporal_overlap_filter(&begin, &end, win_begin, win_end, &mut m_cpu)
        .unwrap();
    simd.temporal_overlap_filter(&begin, &end, win_begin, win_end, &mut m_simd)
        .unwrap();

    assert_eq!(m_cpu, m_simd, "SIMD temporal mask must match CPU");
}

#[test]
fn simd_vs_cpu_spatiotemporal_fused_parity_and_mask_equivalence() {
    let n = 200_000;
    let (px, py, pz) = gen_positions(99, n);
    let (begin, end) = gen_windows(99, n);
    let (qx, qy, qz) = (3.0_f32, 4.0_f32, -2.0_f32);
    let r2 = 100.0_f32;
    let (win_begin, win_end) = (30_000_u64, 60_000_u64);

    let cpu = best_available_backend(Some(BackendKind::Cpu));
    let simd = best_available_backend(Some(BackendKind::Simd));

    let mut cpu_fused = vec![0u8; n];
    let mut simd_fused = vec![0u8; n];
    let mut cpu_dist = vec![0u8; n];
    let mut cpu_temp = vec![0u8; n];
    let mut cpu_and = vec![0u8; n];

    cpu.spatiotemporal_l2_mask(
        &px,
        &py,
        &pz,
        &begin,
        &end,
        qx,
        qy,
        qz,
        r2,
        win_begin,
        win_end,
        &mut cpu_fused,
    )
    .unwrap();
    simd.spatiotemporal_l2_mask(
        &px,
        &py,
        &pz,
        &begin,
        &end,
        qx,
        qy,
        qz,
        r2,
        win_begin,
        win_end,
        &mut simd_fused,
    )
    .unwrap();

    cpu.distance_filter(
        DistanceMetric::L2Squared,
        &px,
        &py,
        &pz,
        qx,
        qy,
        qz,
        r2,
        &mut cpu_dist,
    )
    .unwrap();
    cpu.temporal_overlap_filter(&begin, &end, win_begin, win_end, &mut cpu_temp)
        .unwrap();
    for i in 0..n {
        cpu_and[i] = cpu_dist[i] & cpu_temp[i];
    }

    assert_eq!(
        cpu_fused, simd_fused,
        "SIMD fused mask must match CPU fused"
    );
    assert_eq!(
        cpu_fused, cpu_and,
        "Fused mask must equal CPU (distance & temporal)"
    );
}

#[test]
fn simd_handles_odd_lengths_and_nans() {
    let n = 1025;
    let mut px = vec![0.0f32; n];
    let mut py = vec![0.0f32; n];
    let mut pz = vec![0.0f32; n];
    px[3] = f32::NAN;
    py[3] = 1.0;
    pz[3] = 2.0;

    let cpu = best_available_backend(Some(BackendKind::Cpu));
    let simd = best_available_backend(Some(BackendKind::Simd));

    let mut cpu_mask = vec![0u8; n];
    let mut simd_mask = vec![0u8; n];

    cpu.distance_filter(
        DistanceMetric::L2Squared,
        &px,
        &py,
        &pz,
        0.0,
        0.0,
        0.0,
        1.0,
        &mut cpu_mask,
    )
    .unwrap();
    simd.distance_filter(
        DistanceMetric::L2Squared,
        &px,
        &py,
        &pz,
        0.0,
        0.0,
        0.0,
        1.0,
        &mut simd_mask,
    )
    .unwrap();
    assert_eq!(cpu_mask, simd_mask);

    let mut zero_mask = [];
    cpu.distance_filter(
        DistanceMetric::L2Squared,
        &[],
        &[],
        &[],
        0.0,
        0.0,
        0.0,
        1.0,
        &mut zero_mask,
    )
    .unwrap();
    simd.distance_filter(
        DistanceMetric::L2Squared,
        &[],
        &[],
        &[],
        0.0,
        0.0,
        0.0,
        1.0,
        &mut zero_mask,
    )
    .unwrap();
}

#[test]
fn env_backend_selection_prefers_simd_when_requested() {
    env::set_var("GEODB_BACKEND", "simd");
    let backend = best_available_backend(None);
    let (px, py, pz) = gen_positions(5, 10_000);
    let mut mask = vec![0u8; px.len()];
    backend
        .distance_filter(
            DistanceMetric::L2Squared,
            &px,
            &py,
            &pz,
            1.0,
            2.0,
            3.0,
            9.0,
            &mut mask,
        )
        .unwrap();
    env::remove_var("GEODB_BACKEND");
}

#[cfg(feature = "simd-fused")]
const FUSED_LEN: usize = 128;

proptest! {
    #[test]
    fn fused_spatiotemporal_property(
        px in prop::collection::vec(any_spatial_float(), FUSED_LEN),
        py in prop::collection::vec(any_spatial_float(), FUSED_LEN),
        pz in prop::collection::vec(any_spatial_float(), FUSED_LEN),
        tb in prop::collection::vec(any::<u64>(), FUSED_LEN),
        te in prop::collection::vec(any::<u64>(), FUSED_LEN),
        qx in any_spatial_float(),
        qy in any_spatial_float(),
        qz in any_spatial_float(),
        radius_sq in any::<f32>(),
        window_start in any::<u64>(),
        window_len in 0u64..=1_000,
    ) {
        let len = FUSED_LEN;

        let mut cpu_mask = vec![0u8; len];
        let mut fused_mask = vec![0u8; len];
        let mut cpu_dist = vec![0u8; len];
        let mut simd_dist = vec![0u8; len];
        let mut cpu_temp = vec![0u8; len];
        let mut simd_temp = vec![0u8; len];

        let win_end = window_start.saturating_add(window_len);
        let r2 = radius_sq.abs();

        let cpu = best_available_backend(Some(BackendKind::Cpu));
        let simd = best_available_backend(Some(BackendKind::Simd));

        cpu.spatiotemporal_l2_mask(
            &px,
            &py,
            &pz,
            &tb,
            &te,
            qx,
            qy,
            qz,
            r2,
            window_start,
            win_end,
            &mut cpu_mask,
        )
        .unwrap();

        simd.spatiotemporal_l2_mask(
            &px,
            &py,
            &pz,
            &tb,
            &te,
            qx,
            qy,
            qz,
            r2,
            window_start,
            win_end,
            &mut fused_mask,
        )
        .unwrap();

        cpu.distance_filter(
            DistanceMetric::L2Squared,
            &px,
            &py,
            &pz,
            qx,
            qy,
            qz,
            r2,
            &mut cpu_dist,
        )
        .unwrap();

        simd.distance_filter(
            DistanceMetric::L2Squared,
            &px,
            &py,
            &pz,
            qx,
            qy,
            qz,
            r2,
            &mut simd_dist,
        )
        .unwrap();

        cpu.temporal_overlap_filter(&tb, &te, window_start, win_end, &mut cpu_temp)
            .unwrap();
        simd.temporal_overlap_filter(&tb, &te, window_start, win_end, &mut simd_temp)
            .unwrap();

        for i in 0..len {
            prop_assert_eq!(
                cpu_dist[i],
                simd_dist[i],
                "distance mask mismatch at lane {}", i
            );
            prop_assert_eq!(
                cpu_temp[i],
                simd_temp[i],
                "temporal mask mismatch at lane {}", i
            );
        }

        prop_assert_eq!(cpu_mask, fused_mask);
    }
}

fn any_spatial_float() -> impl Strategy<Value = f32> {
    prop_oneof![
        Just(f32::NAN),
        Just(f32::INFINITY),
        Just(f32::NEG_INFINITY),
        any::<f32>(),
    ]
}
