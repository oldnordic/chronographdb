#![cfg(all(feature = "simd-fused", feature = "simd-nightly"))]

use core::simd::cmp::SimdPartialOrd;
use core::simd::{LaneCount, Mask, MaskElement, Simd, SupportedLaneCount};
use std::simd::StdFloat;

use crate::acceleration::compute_backend::ComputeError;

pub fn fused_spatiotemporal(
    pos_x: &[f32],
    pos_y: &[f32],
    pos_z: &[f32],
    ts_begin: &[u64],
    ts_end: &[u64],
    query_x: f32,
    query_y: f32,
    query_z: f32,
    radius_sq: f32,
    wnd_begin: u64,
    wnd_end: u64,
    out_mask: &mut [u8],
) -> Result<(), ComputeError> {
    if std::arch::is_x86_feature_detected!("avx512f") {
        unsafe {
            fused_spatiotemporal_avx512(
                pos_x, pos_y, pos_z, ts_begin, ts_end, query_x, query_y, query_z, radius_sq,
                wnd_begin, wnd_end, out_mask,
            )
        }
    } else if std::arch::is_x86_feature_detected!("avx2") {
        unsafe {
            fused_spatiotemporal_avx2(
                pos_x, pos_y, pos_z, ts_begin, ts_end, query_x, query_y, query_z, radius_sq,
                wnd_begin, wnd_end, out_mask,
            )
        }
    } else if std::arch::is_x86_feature_detected!("sse2") {
        #[cfg(target_feature = "sse2")]
        {
            unsafe {
                fused_spatiotemporal_sse2(
                    pos_x, pos_y, pos_z, ts_begin, ts_end, query_x, query_y, query_z, radius_sq,
                    wnd_begin, wnd_end, out_mask,
                )
            }
        }
        #[cfg(not(target_feature = "sse2"))]
        {
            fused_spatiotemporal_scalar(
                pos_x, pos_y, pos_z, ts_begin, ts_end, query_x, query_y, query_z, radius_sq,
                wnd_begin, wnd_end, out_mask,
            )
        }
    } else {
        fused_spatiotemporal_scalar(
            pos_x, pos_y, pos_z, ts_begin, ts_end, query_x, query_y, query_z, radius_sq, wnd_begin,
            wnd_end, out_mask,
        )
    }
}

#[target_feature(enable = "avx512f", enable = "fma")]
unsafe fn fused_spatiotemporal_avx512(
    pos_x: &[f32],
    pos_y: &[f32],
    pos_z: &[f32],
    ts_begin: &[u64],
    ts_end: &[u64],
    query_x: f32,
    query_y: f32,
    query_z: f32,
    radius_sq: f32,
    wnd_begin: u64,
    wnd_end: u64,
    out_mask: &mut [u8],
) -> Result<(), ComputeError> {
    fused_spatiotemporal_impl::<16>(
        pos_x, pos_y, pos_z, ts_begin, ts_end, query_x, query_y, query_z, radius_sq, wnd_begin,
        wnd_end, out_mask,
    )
}

#[target_feature(enable = "avx2", enable = "fma")]
unsafe fn fused_spatiotemporal_avx2(
    pos_x: &[f32],
    pos_y: &[f32],
    pos_z: &[f32],
    ts_begin: &[u64],
    ts_end: &[u64],
    query_x: f32,
    query_y: f32,
    query_z: f32,
    radius_sq: f32,
    wnd_begin: u64,
    wnd_end: u64,
    out_mask: &mut [u8],
) -> Result<(), ComputeError> {
    fused_spatiotemporal_impl::<8>(
        pos_x, pos_y, pos_z, ts_begin, ts_end, query_x, query_y, query_z, radius_sq, wnd_begin,
        wnd_end, out_mask,
    )
}

#[cfg(target_feature = "sse2")]
#[target_feature(enable = "sse2")]
unsafe fn fused_spatiotemporal_sse2(
    pos_x: &[f32],
    pos_y: &[f32],
    pos_z: &[f32],
    ts_begin: &[u64],
    ts_end: &[u64],
    query_x: f32,
    query_y: f32,
    query_z: f32,
    radius_sq: f32,
    wnd_begin: u64,
    wnd_end: u64,
    out_mask: &mut [u8],
) -> Result<(), ComputeError> {
    fused_spatiotemporal_impl::<4>(
        pos_x, pos_y, pos_z, ts_begin, ts_end, query_x, query_y, query_z, radius_sq, wnd_begin,
        wnd_end, out_mask,
    )
}

#[cold]
fn fused_spatiotemporal_scalar(
    pos_x: &[f32],
    pos_y: &[f32],
    pos_z: &[f32],
    ts_begin: &[u64],
    ts_end: &[u64],
    query_x: f32,
    query_y: f32,
    query_z: f32,
    radius_sq: f32,
    wnd_begin: u64,
    wnd_end: u64,
    out_mask: &mut [u8],
) -> Result<(), ComputeError> {
    let n = pos_x.len();
    for i in 0..n {
        let dx = pos_x[i] - query_x;
        let dy = pos_y[i] - query_y;
        let dz = pos_z[i] - query_z;
        let dist_sq = dx * dx + dy * dy + dz * dz;
        let spatial = dist_sq <= radius_sq;
        let overlaps = ts_begin[i] <= wnd_end && ts_end[i] >= wnd_begin;
        out_mask[i] = (spatial & overlaps) as u8;
    }
    Ok(())
}

#[inline(always)]
unsafe fn fused_spatiotemporal_impl<const LANES: usize>(
    pos_x: &[f32],
    pos_y: &[f32],
    pos_z: &[f32],
    ts_begin: &[u64],
    ts_end: &[u64],
    query_x: f32,
    query_y: f32,
    query_z: f32,
    radius_sq: f32,
    wnd_begin: u64,
    wnd_end: u64,
    out_mask: &mut [u8],
) -> Result<(), ComputeError>
where
    LaneCount<LANES>: SupportedLaneCount,
{
    let n = pos_x.len();
    let qx = Simd::<f32, LANES>::splat(query_x);
    let qy = Simd::<f32, LANES>::splat(query_y);
    let qz = Simd::<f32, LANES>::splat(query_z);
    let r2 = Simd::<f32, LANES>::splat(radius_sq);
    let wb = Simd::<u64, LANES>::splat(wnd_begin);
    let we = Simd::<u64, LANES>::splat(wnd_end);

    let align = if LANES >= 16 {
        64
    } else if LANES >= 8 {
        32
    } else {
        16
    };
    debug_assert_eq!(
        pos_x.as_ptr() as usize % align,
        0,
        "pos_x pointer not aligned to {align}"
    );
    debug_assert_eq!(
        pos_y.as_ptr() as usize % align,
        0,
        "pos_y pointer not aligned to {align}"
    );
    debug_assert_eq!(
        pos_z.as_ptr() as usize % align,
        0,
        "pos_z pointer not aligned to {align}"
    );
    let ts_align = if LANES >= 8 { 64 } else { 32 };
    debug_assert_eq!(
        ts_begin.as_ptr() as usize % ts_align,
        0,
        "ts_begin pointer not aligned to {ts_align}"
    );
    debug_assert_eq!(
        ts_end.as_ptr() as usize % ts_align,
        0,
        "ts_end pointer not aligned to {ts_align}"
    );

    let mut idx = 0;
    while idx + LANES <= n {
        let xv = Simd::<f32, LANES>::from_slice(&pos_x[idx..idx + LANES]);
        let yv = Simd::<f32, LANES>::from_slice(&pos_y[idx..idx + LANES]);
        let zv = Simd::<f32, LANES>::from_slice(&pos_z[idx..idx + LANES]);
        let dx = xv - qx;
        let dy = yv - qy;
        let dz = zv - qz;
        let dist_sq = dx.mul_add(dx, dy.mul_add(dy, dz * dz));
        let spatial_mask = dist_sq.simd_le(r2);

        let tb = Simd::<u64, LANES>::from_slice(&ts_begin[idx..idx + LANES]);
        let te = Simd::<u64, LANES>::from_slice(&ts_end[idx..idx + LANES]);
        let temporal_mask = tb.simd_le(we) & te.simd_ge(wb);

        store_combined_mask(spatial_mask, temporal_mask, out_mask, idx);
        idx += LANES;
    }

    while idx < n {
        let dx = pos_x[idx] - query_x;
        let dy = pos_y[idx] - query_y;
        let dz = pos_z[idx] - query_z;
        let dist_sq = dx * dx + dy * dy + dz * dz;
        let spatial = dist_sq <= radius_sq;
        let overlaps = ts_begin[idx] <= wnd_end && ts_end[idx] >= wnd_begin;
        out_mask[idx] = (spatial & overlaps) as u8;
        idx += 1;
    }

    Ok(())
}

fn store_combined_mask<const LANES: usize>(
    spatial: Mask<i32, LANES>,
    temporal: Mask<i64, LANES>,
    out: &mut [u8],
    offset: usize,
) where
    LaneCount<LANES>: SupportedLaneCount,
{
    let spatial_bits = spatial.to_array();
    let temporal_bits = temporal.to_array();
    for ((lane, &spatial_bit), &temporal_bit) in
        spatial_bits.iter().enumerate().zip(temporal_bits.iter())
    {
        out[offset + lane] = (spatial_bit as u8) & (temporal_bit as u8);
    }
}
