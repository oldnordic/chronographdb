use geographdb_prototype::acceleration::compute_backend::{
    BitsetOp, ComputeBackend, CpuComputeBackend, DistanceMetric,
};
use geographdb_prototype::acceleration::vulkan_backend::VulkanBackend;
use geographdb_prototype::logging::init_logging;
#[cfg(feature = "gpu-acceleration")]
use rand::rngs::StdRng;
#[cfg(feature = "gpu-acceleration")]
use rand::{Rng, SeedableRng};
use std::sync::Once;

fn manual_mask(
    backend: &CpuComputeBackend,
    xs: &[f32],
    ys: &[f32],
    zs: &[f32],
    begin: &[u64],
    end: &[u64],
) -> Vec<u8> {
    let mut dist = vec![0u8; xs.len()];
    backend
        .distance_filter(
            DistanceMetric::L2Squared,
            xs,
            ys,
            zs,
            0.0,
            0.0,
            0.0,
            25.0,
            &mut dist,
        )
        .unwrap();

    let mut temporal = vec![0u8; begin.len()];
    backend
        .temporal_overlap_filter(begin, end, 5, 30, &mut temporal)
        .unwrap();

    dist.into_iter().zip(temporal).map(|(d, t)| d & t).collect()
}

#[test]
fn cpu_distance_filter_marks_near_points() {
    INIT_LOGGER.call_once(init_logging);
    let backend = CpuComputeBackend::new();
    let ax = vec![0.0, 3.0, 10.0];
    let ay = vec![0.0, 4.0, 10.0];
    let az = vec![0.0, 0.0, 10.0];

    let mut mask = vec![0u8; ax.len()];
    backend
        .distance_filter(
            DistanceMetric::L2Squared,
            &ax,
            &ay,
            &az,
            0.0,
            0.0,
            0.0,
            25.0,
            &mut mask,
        )
        .unwrap();

    assert_eq!(mask, vec![1, 1, 0]);
}

#[test]
fn cpu_time_window_filter_marks_visible_ranges() {
    INIT_LOGGER.call_once(init_logging);
    let backend = CpuComputeBackend::new();
    let begin = vec![10, 20, 30];
    let end = vec![40, 25, 35];
    let mut mask = vec![0u8; begin.len()];

    backend
        .temporal_overlap_filter(&begin, &end, 15, 30, &mut mask)
        .unwrap();

    assert_eq!(mask, vec![1, 1, 1]);
}

#[test]
fn cpu_bitset_and_behaves_like_scalar() {
    INIT_LOGGER.call_once(init_logging);
    let backend = CpuComputeBackend::new();
    let left = vec![0b1101u8, 0b1010];
    let right = vec![0b0111u8, 0b1111];
    let mut out = vec![0u8; left.len()];

    backend
        .bitset_op(&left, &right, BitsetOp::And, &mut out)
        .unwrap();
    assert_eq!(out, vec![0b0101u8, 0b1010]);
}

#[test]
fn cpu_spatiotemporal_mask_matches_distance_and_temporal() {
    INIT_LOGGER.call_once(init_logging);
    let backend = CpuComputeBackend::new();
    let xs = vec![0.0, 3.0, 4.0, 8.0];
    let ys = vec![0.0, 4.0, 0.0, 8.0];
    let zs = vec![0.0, 0.0, 0.0, 0.0];
    let begin = vec![0, 10, 20, 30];
    let end = vec![15, 25, 35, 45];
    let mut fused = vec![0u8; xs.len()];

    backend
        .spatiotemporal_l2_mask(
            &xs, &ys, &zs, &begin, &end, 0.0, 0.0, 0.0, 25.0, 5, 30, &mut fused,
        )
        .unwrap();

    let manual = manual_mask(&backend, &xs, &ys, &zs, &begin, &end);
    assert_eq!(fused, manual);
}

#[test]
fn vulkan_backend_matches_cpu_distance_mask() {
    INIT_LOGGER.call_once(init_logging);
    let cpu = CpuComputeBackend::new();
    let mut vulkan = VulkanBackend::new();
    let _ = vulkan.initialize();

    let xs = vec![0.0, 1.0, 10.0];
    let ys = vec![0.0, 1.0, 0.0];
    let zs = vec![0.0, 0.0, 0.0];

    let mut cpu_mask = vec![0u8; xs.len()];
    let mut vk_mask = vec![0u8; xs.len()];

    cpu.distance_filter(
        DistanceMetric::L2Squared,
        &xs,
        &ys,
        &zs,
        0.0,
        0.0,
        0.0,
        4.0,
        &mut cpu_mask,
    )
    .unwrap();

    vulkan
        .distance_filter(
            DistanceMetric::L2Squared,
            &xs,
            &ys,
            &zs,
            0.0,
            0.0,
            0.0,
            4.0,
            &mut vk_mask,
        )
        .unwrap();

    assert_eq!(
        vk_mask, cpu_mask,
        "Vulkan backend should match CPU fallback"
    );
}

#[cfg(feature = "gpu-acceleration")]
#[test]
fn parity_spatiotemporal_cpu_vs_vulkan() {
    INIT_LOGGER.call_once(init_logging);
    let mut vulkan = VulkanBackend::new();
    if vulkan.initialize().is_err() || !vulkan.compute_available() {
        eprintln!("Skipping Vulkan parity test: GPU backend unavailable");
        return;
    }

    let cpu = CpuComputeBackend::new();
    let n = 8_192;
    let (xs, ys, zs) = seeded_positions(42, n);
    let (tb, te) = seeded_windows(1337, n);

    let mut cpu_mask = vec![0u8; n];
    let mut vk_mask = vec![0u8; n];

    cpu.spatiotemporal_l2_mask(
        &xs,
        &ys,
        &zs,
        &tb,
        &te,
        0.11,
        0.07,
        -0.05,
        16.0,
        1_000,
        50_000,
        &mut cpu_mask,
    )
    .unwrap();

    vulkan
        .spatiotemporal_l2_mask(
            &xs,
            &ys,
            &zs,
            &tb,
            &te,
            0.11,
            0.07,
            -0.05,
            16.0,
            1_000,
            50_000,
            &mut vk_mask,
        )
        .unwrap();

    assert_eq!(cpu_mask, vk_mask);
}

#[cfg(feature = "gpu-acceleration")]
fn seeded_positions(seed: u64, len: usize) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut xs = Vec::with_capacity(len);
    let mut ys = Vec::with_capacity(len);
    let mut zs = Vec::with_capacity(len);
    for _ in 0..len {
        xs.push(rng.gen_range(-1000.0..1000.0));
        ys.push(rng.gen_range(-1000.0..1000.0));
        zs.push(rng.gen_range(-100.0..100.0));
    }
    (xs, ys, zs)
}

#[cfg(feature = "gpu-acceleration")]
fn seeded_windows(seed: u64, len: usize) -> (Vec<u64>, Vec<u64>) {
    let mut rng = StdRng::seed_from_u64(seed);
    let mut begin = Vec::with_capacity(len);
    let mut end = Vec::with_capacity(len);
    for _ in 0..len {
        let start = rng.gen_range(0..100_000u64);
        let dur = rng.gen_range(10..10_000u64);
        begin.push(start);
        end.push(start + dur);
    }
    (begin, end)
}
static INIT_LOGGER: Once = Once::new();
