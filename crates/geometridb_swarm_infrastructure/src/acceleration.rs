//! Hardware Acceleration Module: Stable SIMD (AVX2 / NEON)
//!
//! Provides production-grade optimized primitives for spatial operations 
//! using stable target-specific intrinsics. Compatible with x86_64 and AArch64.

#[cfg(target_arch = "x86_64")]
use std::arch::x86_64::*;

#[cfg(target_arch = "aarch64")]
use std::arch::aarch64::*;

pub enum InstructionSet {
    Avx2,
    Sse2,
    Neon,
    Scalar,
}

pub struct HardwareDetector;

impl HardwareDetector {
    pub fn detect() -> InstructionSet {
        #[cfg(target_arch = "x86_64")]
        {
            if is_x86_feature_detected!("avx2") { return InstructionSet::Avx2; }
            if is_x86_feature_detected!("sse2") { return InstructionSet::Sse2; }
        }
        
        #[cfg(target_arch = "aarch64")]
        {
            // NEON is mandatory on AArch64
            return InstructionSet::Neon;
        }

        InstructionSet::Scalar
    }

    pub fn print_info() {
        match Self::detect() {
            InstructionSet::Avx2 => println!("🚀 Hardware: x86_64 + AVX2 (Stable)"),
            InstructionSet::Sse2 => println!("🚀 Hardware: x86_64 + SSE2 (Stable)"),
            InstructionSet::Neon => println!("🚀 Hardware: ARM AArch64 + NEON (Stable)"),
            InstructionSet::Scalar => println!("🐢 Hardware: Scalar Fallback"),
        }
    }
}

/// Batch distance check using stable intrinsics.
pub fn batch_distance_filter(
    query_pos: (f32, f32, f32),
    nodes_x: &[f32],
    nodes_y: &[f32],
    nodes_z: &[f32],
    radius_sq: f32,
) -> Vec<bool> {
    let n = nodes_x.len();
    let mut results = vec![false; n];
    let is = HardwareDetector::detect();

    match is {
        #[cfg(target_arch = "x86_64")]
        InstructionSet::Avx2 => unsafe {
            batch_distance_avx2(query_pos, nodes_x, nodes_y, nodes_z, radius_sq, &mut results);
        },
        #[cfg(target_arch = "aarch64")]
        InstructionSet::Neon => unsafe {
            batch_distance_neon(query_pos, nodes_x, nodes_y, nodes_z, radius_sq, &mut results);
        },
        _ => {
            // Scalar Fallback
            for i in 0..n {
                let dx = nodes_x[i] - query_pos.0;
                let dy = nodes_y[i] - query_pos.1;
                let dz = nodes_z[i] - query_pos.2;
                let d2 = dx*dx + dy*dy + dz*dz;
                results[i] = d2 <= radius_sq;
            }
        }
    }

    results
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn batch_distance_avx2(
    q: (f32, f32, f32),
    xs: &[f32], ys: &[f32], zs: &[f32],
    r2: f32,
    out: &mut [bool],
) {
    let qx = _mm256_set1_ps(q.0);
    let qy = _mm256_set1_ps(q.1);
    let qz = _mm256_set1_ps(q.2);
    let r2v = _mm256_set1_ps(r2);
    
    let mut i = 0;
    while i + 8 <= xs.len() {
        let vx = _mm256_loadu_ps(xs.as_ptr().add(i));
        let vy = _mm256_loadu_ps(ys.as_ptr().add(i));
        let vz = _mm256_loadu_ps(zs.as_ptr().add(i));
        
        let dx = _mm256_sub_ps(vx, qx);
        let dy = _mm256_sub_ps(vy, qy);
        let dz = _mm256_sub_ps(vz, qz);
        
        let d2 = _mm256_add_ps(_mm256_add_ps(_mm256_mul_ps(dx, dx), _mm256_mul_ps(dy, dy)), _mm256_mul_ps(dz, dz));
        
        // Compare d2 <= r2
        let mask = _mm256_cmp_ps(d2, r2v, _CMP_LE_OQ);
        let mask_bits = _mm256_movemask_ps(mask);
        
        for j in 0..8 {
            out[i + j] = (mask_bits >> j) & 1 != 0;
        }
        i += 8;
    }
    
    // Remainder
    for j in i..xs.len() {
        let dx = xs[j] - q.0;
        let dy = ys[j] - q.1;
        let dz = zs[j] - q.2;
        out[j] = (dx*dx + dy*dy + dz*dz) <= r2;
    }
}

#[cfg(target_arch = "aarch64")]
unsafe fn batch_distance_neon(
    q: (f32, f32, f32),
    xs: &[f32], ys: &[f32], zs: &[f32],
    r2: f32,
    out: &mut [bool],
) {
    let qx = vdupq_n_f32(q.0);
    let qy = vdupq_n_f32(q.1);
    let qz = vdupq_n_f32(q.2);
    let r2v = vdupq_n_f32(r2);
    
    let mut i = 0;
    while i + 4 <= xs.len() {
        let vx = vld1q_f32(xs.as_ptr().add(i));
        let vy = vld1q_f32(ys.as_ptr().add(i));
        let vz = vld1q_f32(zs.as_ptr().add(i));
        
        let dx = vsubq_f32(vx, qx);
        let dy = vsubq_f32(vy, qy);
        let dz = vsubq_f32(vz, qz);
        
        let d2 = vaddq_f32(vaddq_f32(vmulq_f32(dx, dx), vmulq_f32(dy, dy)), vmulq_f32(dz, dz));
        
        // Compare d2 <= r2
        let mask = vcleq_f32(d2, r2v);
        
        // Extract 4 lanes
        let m_data: [u32; 4] = std::mem::transmute(mask);
        for j in 0..4 {
            out[i + j] = m_data[j] != 0;
        }
        i += 4;
    }
    
    // Remainder
    for j in i..xs.len() {
        let dx = xs[j] - q.0;
        let dy = ys[j] - q.1;
        let dz = zs[j] - q.2;
        out[j] = (dx*dx + dy*dy + dz*dz) <= r2;
    }
}
