use geographdb_prototype::acceleration::compute_backend::{
    BackendKind, ComputeBackend, CpuComputeBackend,
};
#[cfg(feature = "simd-backend")]
use geographdb_prototype::acceleration::simd_backend::SimdComputeBackend;
#[cfg(feature = "gpu-acceleration")]
use geographdb_prototype::acceleration::vulkan_backend::VulkanBackend;
use geographdb_prototype::logging::init_logging;
use std::sync::Once;

static INIT_LOG: Once = Once::new();

fn expected_mask() -> [u8; 4] {
    [0, 1, 0, 1]
}

type GoldenInput = ([f32; 4], [f32; 4], [f32; 4], [u64; 4], [u64; 4]);

fn inputs() -> GoldenInput {
    (
        [0.0, 3.0, 5.0, -2.0],
        [0.0, 4.0, 1.0, 2.0],
        [0.0, 0.0, 0.0, 0.0],
        [10, 20, 30, 40],
        [15, 27, 35, 45],
    )
}

#[test]
fn golden_masks_cpu() {
    INIT_LOG.call_once(init_logging);
    let backend = CpuComputeBackend::new();
    assert_mask(&backend, BackendKind::Cpu);
}

#[cfg(feature = "simd-backend")]
#[test]
fn golden_masks_simd() {
    INIT_LOG.call_once(init_logging);
    let backend = SimdComputeBackend::new();
    assert_mask(&backend, BackendKind::Simd);
}

#[cfg(feature = "gpu-acceleration")]
#[test]
fn golden_masks_vulkan() {
    INIT_LOG.call_once(init_logging);
    let mut backend = VulkanBackend::new();
    match backend.initialize() {
        Ok(_) if backend.compute_available() => {
            assert_mask(&backend, BackendKind::Vulkan);
        }
        _ => eprintln!("Skipping Vulkan golden test (GPU unavailable)"),
    }
}

fn assert_mask<B: ComputeBackend>(backend: &B, kind: BackendKind) {
    let (px, py, pz, tb, te) = inputs();
    let mut mask = [0u8; 4];
    backend
        .spatiotemporal_l2_mask(
            &px, &py, &pz, &tb, &te, 0.0, 0.0, 0.0, 25.0, 18, 42, &mut mask,
        )
        .expect("mask computation");
    assert_eq!(mask, expected_mask(), "backend {:?} mismatch", kind);
}
