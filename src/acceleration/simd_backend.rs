#![cfg(feature = "simd-backend")]
#![cfg(feature = "simd-nightly")]

use core_simd::simd::cmp::SimdPartialOrd;
use core_simd::simd::{LaneCount, Mask, MaskElement, Simd, SupportedLaneCount};
use std::simd::StdFloat;

use crate::acceleration::compute_backend::{
    BitsetOp, ComputeBackend, ComputeError, DistanceMetric, SoADescriptor,
};
#[cfg(feature = "simd-fused")]
use crate::acceleration::simd_fused;

const U8_LANES: usize = 16;

pub struct SimdComputeBackend {
    desc: SoADescriptor,
}

impl SimdComputeBackend {
    pub fn new() -> Self {
        Self {
            desc: SoADescriptor {
                len: 0,
                align: 32,
                stride_bytes: 4,
            },
        }
    }

    fn validate_len(len: usize, others: &[usize]) -> Result<(), ComputeError> {
        if others.iter().all(|&l| l == len) {
            Ok(())
        } else {
            Err(ComputeError::DimensionMismatch("SoA length mismatch"))
        }
    }
}

impl ComputeBackend for SimdComputeBackend {
    fn descriptor(&self) -> SoADescriptor {
        self.desc
    }

    fn distance_filter(
        &self,
        metric: DistanceMetric,
        pos_x: &[f32],
        pos_y: &[f32],
        pos_z: &[f32],
        query_x: f32,
        query_y: f32,
        query_z: f32,
        radius_sq: f32,
        out_mask: &mut [u8],
    ) -> Result<(), ComputeError> {
        SimdComputeBackend::validate_len(pos_x.len(), &[pos_y.len(), pos_z.len(), out_mask.len()])?;

        match metric {
            DistanceMetric::L2Squared => distance_filter_l2_sq(
                pos_x, pos_y, pos_z, query_x, query_y, query_z, radius_sq, out_mask,
            )?,
        }
        Ok(())
    }

    fn temporal_overlap_filter(
        &self,
        ts_begin: &[u64],
        ts_end: &[u64],
        wnd_begin: u64,
        wnd_end: u64,
        out_mask: &mut [u8],
    ) -> Result<(), ComputeError> {
        if wnd_begin > wnd_end {
            return Err(ComputeError::InvalidParameters("window begin > end"));
        }
        SimdComputeBackend::validate_len(ts_begin.len(), &[ts_end.len(), out_mask.len()])?;

        temporal_overlap_filter_simd(ts_begin, ts_end, wnd_begin, wnd_end, out_mask)
    }

    fn bitset_op(
        &self,
        left: &[u8],
        right: &[u8],
        op: BitsetOp,
        out: &mut [u8],
    ) -> Result<(), ComputeError> {
        SimdComputeBackend::validate_len(left.len(), &[right.len(), out.len()])?;

        match op {
            BitsetOp::And => {
                let mut idx = 0;
                while idx + U8_LANES <= left.len() {
                    let l = Simd::<u8, U8_LANES>::from_slice(&left[idx..idx + U8_LANES]);
                    let r = Simd::<u8, U8_LANES>::from_slice(&right[idx..idx + U8_LANES]);
                    out[idx..idx + U8_LANES].copy_from_slice(&(l & r).to_array());
                    idx += U8_LANES;
                }

                for i in idx..left.len() {
                    out[i] = left[i] & right[i];
                }
            }
        }

        Ok(())
    }

    fn spatiotemporal_l2_mask(
        &self,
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
        if wnd_begin > wnd_end {
            return Err(ComputeError::InvalidParameters("window begin > end"));
        }

        SimdComputeBackend::validate_len(
            pos_x.len(),
            &[
                pos_y.len(),
                pos_z.len(),
                ts_begin.len(),
                ts_end.len(),
                out_mask.len(),
            ],
        )?;

        let n = out_mask.len();
        if n == 0 {
            return Ok(());
        }

        #[cfg(feature = "simd-fused")]
        {
            simd_fused::fused_spatiotemporal(
                pos_x, pos_y, pos_z, ts_begin, ts_end, query_x, query_y, query_z, radius_sq,
                wnd_begin, wnd_end, out_mask,
            )?;
        }

        #[cfg(not(feature = "simd-fused"))]
        {
            spatial_then_temporal(
                pos_x, pos_y, pos_z, ts_begin, ts_end, query_x, query_y, query_z, radius_sq,
                wnd_begin, wnd_end, out_mask,
            )?;
        }

        Ok(())
    }
}

pub(crate) fn spatial_then_temporal(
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
    let n = out_mask.len();
    if n == 0 {
        return Ok(());
    }

    let mut spatial_mask = vec![0u8; n];
    let mut temporal_mask = vec![0u8; n];
    distance_filter_l2_sq(
        pos_x,
        pos_y,
        pos_z,
        query_x,
        query_y,
        query_z,
        radius_sq,
        &mut spatial_mask,
    )?;
    temporal_overlap_filter_simd(ts_begin, ts_end, wnd_begin, wnd_end, &mut temporal_mask)?;

    for i in 0..n {
        out_mask[i] = spatial_mask[i] & temporal_mask[i];
    }
    Ok(())
}

fn distance_filter_l2_sq(
    pos_x: &[f32],
    pos_y: &[f32],
    pos_z: &[f32],
    query_x: f32,
    query_y: f32,
    query_z: f32,
    radius_sq: f32,
    out_mask: &mut [u8],
) -> Result<(), ComputeError> {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        if std::arch::is_x86_feature_detected!("avx512f") {
            unsafe {
                distance_filter_l2_sq_avx512(
                    pos_x, pos_y, pos_z, query_x, query_y, query_z, radius_sq, out_mask,
                )
            }
        } else if std::arch::is_x86_feature_detected!("avx2") {
            unsafe {
                distance_filter_l2_sq_avx2(
                    pos_x, pos_y, pos_z, query_x, query_y, query_z, radius_sq, out_mask,
                )
            }
        } else if std::arch::is_x86_feature_detected!("sse2") {
            unsafe {
                distance_filter_l2_sq_sse2(
                    pos_x, pos_y, pos_z, query_x, query_y, query_z, radius_sq, out_mask,
                )
            }
        } else {
            distance_filter_scalar(
                pos_x, pos_y, pos_z, query_x, query_y, query_z, radius_sq, out_mask,
            )
        }
    }
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    {
        unsafe {
            distance_filter_l2_sq_impl::<8>(
                pos_x, pos_y, pos_z, query_x, query_y, query_z, radius_sq, out_mask,
            )
        }
    }
}

fn temporal_overlap_filter_simd(
    ts_begin: &[u64],
    ts_end: &[u64],
    wnd_begin: u64,
    wnd_end: u64,
    out_mask: &mut [u8],
) -> Result<(), ComputeError> {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        if std::arch::is_x86_feature_detected!("avx512f") {
            unsafe {
                temporal_overlap_filter_avx512(ts_begin, ts_end, wnd_begin, wnd_end, out_mask)
            }
        } else if std::arch::is_x86_feature_detected!("avx2") {
            unsafe { temporal_overlap_filter_avx2(ts_begin, ts_end, wnd_begin, wnd_end, out_mask) }
        } else if std::arch::is_x86_feature_detected!("sse2") {
            unsafe { temporal_overlap_filter_sse2(ts_begin, ts_end, wnd_begin, wnd_end, out_mask) }
        } else {
            temporal_overlap_scalar(ts_begin, ts_end, wnd_begin, wnd_end, out_mask)
        }
    }
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    {
        temporal_overlap_scalar(ts_begin, ts_end, wnd_begin, wnd_end, out_mask)
    }
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[target_feature(enable = "avx512f", enable = "fma")]
unsafe fn distance_filter_l2_sq_avx512(
    pos_x: &[f32],
    pos_y: &[f32],
    pos_z: &[f32],
    query_x: f32,
    query_y: f32,
    query_z: f32,
    radius_sq: f32,
    out_mask: &mut [u8],
) -> Result<(), ComputeError> {
    distance_filter_l2_sq_impl::<16>(
        pos_x, pos_y, pos_z, query_x, query_y, query_z, radius_sq, out_mask,
    )
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[target_feature(enable = "avx2", enable = "fma")]
unsafe fn distance_filter_l2_sq_avx2(
    pos_x: &[f32],
    pos_y: &[f32],
    pos_z: &[f32],
    query_x: f32,
    query_y: f32,
    query_z: f32,
    radius_sq: f32,
    out_mask: &mut [u8],
) -> Result<(), ComputeError> {
    distance_filter_l2_sq_impl::<8>(
        pos_x, pos_y, pos_z, query_x, query_y, query_z, radius_sq, out_mask,
    )
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[target_feature(enable = "sse2")]
unsafe fn distance_filter_l2_sq_sse2(
    pos_x: &[f32],
    pos_y: &[f32],
    pos_z: &[f32],
    query_x: f32,
    query_y: f32,
    query_z: f32,
    radius_sq: f32,
    out_mask: &mut [u8],
) -> Result<(), ComputeError> {
    distance_filter_l2_sq_impl::<4>(
        pos_x, pos_y, pos_z, query_x, query_y, query_z, radius_sq, out_mask,
    )
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[target_feature(enable = "avx512f")]
unsafe fn temporal_overlap_filter_avx512(
    ts_begin: &[u64],
    ts_end: &[u64],
    wnd_begin: u64,
    wnd_end: u64,
    out_mask: &mut [u8],
) -> Result<(), ComputeError> {
    temporal_overlap_filter_impl::<8>(ts_begin, ts_end, wnd_begin, wnd_end, out_mask)
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[target_feature(enable = "avx2")]
unsafe fn temporal_overlap_filter_avx2(
    ts_begin: &[u64],
    ts_end: &[u64],
    wnd_begin: u64,
    wnd_end: u64,
    out_mask: &mut [u8],
) -> Result<(), ComputeError> {
    temporal_overlap_filter_impl::<4>(ts_begin, ts_end, wnd_begin, wnd_end, out_mask)
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[target_feature(enable = "sse2")]
unsafe fn temporal_overlap_filter_sse2(
    ts_begin: &[u64],
    ts_end: &[u64],
    wnd_begin: u64,
    wnd_end: u64,
    out_mask: &mut [u8],
) -> Result<(), ComputeError> {
    temporal_overlap_filter_impl::<2>(ts_begin, ts_end, wnd_begin, wnd_end, out_mask)
}

#[inline(always)]
unsafe fn distance_filter_l2_sq_impl<const LANES: usize>(
    pos_x: &[f32],
    pos_y: &[f32],
    pos_z: &[f32],
    query_x: f32,
    query_y: f32,
    query_z: f32,
    radius_sq: f32,
    out_mask: &mut [u8],
) -> Result<(), ComputeError>
where
    LaneCount<LANES>: SupportedLaneCount,
{
    let qx = Simd::<f32, LANES>::splat(query_x);
    let qy = Simd::<f32, LANES>::splat(query_y);
    let qz = Simd::<f32, LANES>::splat(query_z);
    let r2 = Simd::<f32, LANES>::splat(radius_sq);
    let mut idx = 0;
    let n = pos_x.len();

    while idx + LANES <= n {
        let xv = Simd::<f32, LANES>::from_slice(&pos_x[idx..idx + LANES]);
        let yv = Simd::<f32, LANES>::from_slice(&pos_y[idx..idx + LANES]);
        let zv = Simd::<f32, LANES>::from_slice(&pos_z[idx..idx + LANES]);

        let dx = xv - qx;
        let dy = yv - qy;
        let dz = zv - qz;
        let d2 = dx.mul_add(dx, dy.mul_add(dy, dz * dz));
        let mask = d2.simd_le(r2);
        write_mask(mask, out_mask, idx);
        idx += LANES;
    }

    while idx < n {
        let dx = pos_x[idx] - query_x;
        let dy = pos_y[idx] - query_y;
        let dz = pos_z[idx] - query_z;
        let d2 = dx * dx + dy * dy + dz * dz;
        out_mask[idx] = (d2 <= radius_sq) as u8;
        idx += 1;
    }

    Ok(())
}

#[inline(always)]
unsafe fn temporal_overlap_filter_impl<const LANES: usize>(
    ts_begin: &[u64],
    ts_end: &[u64],
    wnd_begin: u64,
    wnd_end: u64,
    out_mask: &mut [u8],
) -> Result<(), ComputeError>
where
    LaneCount<LANES>: SupportedLaneCount,
{
    let wb = Simd::<u64, LANES>::splat(wnd_begin);
    let we = Simd::<u64, LANES>::splat(wnd_end);
    let mut idx = 0;
    let n = ts_begin.len();

    while idx + LANES <= n {
        let tb = Simd::<u64, LANES>::from_slice(&ts_begin[idx..idx + LANES]);
        let te = Simd::<u64, LANES>::from_slice(&ts_end[idx..idx + LANES]);
        let left = tb.simd_le(we);
        let right = te.simd_ge(wb);
        write_mask(left & right, out_mask, idx);
        idx += LANES;
    }

    while idx < n {
        let overlaps = ts_begin[idx] <= wnd_end && ts_end[idx] >= wnd_begin;
        out_mask[idx] = overlaps as u8;
        idx += 1;
    }

    Ok(())
}

fn distance_filter_scalar(
    pos_x: &[f32],
    pos_y: &[f32],
    pos_z: &[f32],
    query_x: f32,
    query_y: f32,
    query_z: f32,
    radius_sq: f32,
    out_mask: &mut [u8],
) -> Result<(), ComputeError> {
    for ((&x, (&y, &z)), out) in pos_x
        .iter()
        .zip(pos_y.iter().zip(pos_z.iter()))
        .zip(out_mask.iter_mut())
    {
        let dx = x - query_x;
        let dy = y - query_y;
        let dz = z - query_z;
        let d2 = dx * dx + dy * dy + dz * dz;
        *out = (d2 <= radius_sq) as u8;
    }
    Ok(())
}

fn temporal_overlap_scalar(
    ts_begin: &[u64],
    ts_end: &[u64],
    wnd_begin: u64,
    wnd_end: u64,
    out_mask: &mut [u8],
) -> Result<(), ComputeError> {
    for i in 0..ts_begin.len() {
        let overlaps = ts_begin[i] <= wnd_end && ts_end[i] >= wnd_begin;
        out_mask[i] = overlaps as u8;
    }
    Ok(())
}

fn write_mask<const LANES: usize, T: MaskElement>(
    mask: Mask<T, LANES>,
    out: &mut [u8],
    offset: usize,
) where
    LaneCount<LANES>: SupportedLaneCount,
{
    let bits = mask.to_array();
    for (lane, bit) in bits.into_iter().enumerate() {
        out[offset + lane] = bit as u8;
    }
}
