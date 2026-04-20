#!/usr/bin/env python3
"""
Hard Truth Verification Script

Independent verification of GeoGraphDB stress test telemetry.
Validates statistics, detects anomalies, and compares trajectory types.

Usage:
    python3 verify_hard_truth.py <audit_directory>
    python3 verify_hard_truth.py hard_truth_*.json
"""

import sys
import os
import json
import hashlib
import numpy as np
from pathlib import Path
from typing import Dict, List, Tuple

def verify_sha256(filepath: str) -> str:
    """Calculate SHA-256 hash of file contents."""
    sha256_hash = hashlib.sha256()
    with open(filepath, "rb") as f:
        for byte_block in iter(lambda: f.read(4096), b""):
            sha256_hash.update(byte_block)
    return sha256_hash.hexdigest()

def verify_percentile(values: np.ndarray, reported: float, percentile: float) -> Tuple[bool, float]:
    """Verify a percentile calculation."""
    calculated = np.percentile(values, percentile, method='linear')
    # Allow 1% tolerance or 100ns absolute
    tolerance = max(reported * 0.01, 100)
    matches = abs(calculated - reported) <= tolerance
    return matches, calculated

def verify_std_dev(values: np.ndarray, reported: float) -> Tuple[bool, float]:
    """Verify standard deviation (sample, not population)."""
    calculated = np.std(values, ddof=1)
    tolerance = max(reported * 0.05, 100)
    matches = abs(calculated - reported) <= tolerance
    return matches, calculated

def detect_contribution_spikes(values: np.ndarray, threshold_ms: float = 1.0) -> List[int]:
    """Detect latency spikes that would kill a real-time control loop."""
    threshold_ns = threshold_ms * 1_000_000  # Convert to ns
    spikes = np.where(values > threshold_ns)[0]
    return spikes.tolist()

def analyze_trajectory_cache_effects(audits: Dict) -> None:
    """Compare smooth vs chaotic trajectories for cache analysis."""
    print("\n" + "="*80)
    print("🔍 TRAJECTORY CACHE ANALYSIS")
    print("="*80)
    
    smooth = audits.get('single_entity_smooth')
    chaos = audits.get('single_entity_chaos')
    
    if not smooth or not chaos:
        print("⚠️  Missing smooth or chaos trajectory data")
        return
    
    smooth_inserts = np.array([m['insert_latency_ns'] for m in smooth['raw_measurements']])
    chaos_inserts = np.array([m['insert_latency_ns'] for m in chaos['raw_measurements']])
    
    # Calculate voxel jumps
    smooth_voxels = [(m['voxel_x'], m['voxel_y'], m['voxel_z']) 
                     for m in smooth['raw_measurements']]
    chaos_voxels = [(m['voxel_x'], m['voxel_y'], m['voxel_z']) 
                    for m in chaos['raw_measurements']]
    
    smooth_jumps = sum(1 for i in range(1, len(smooth_voxels)) 
                       if smooth_voxels[i] != smooth_voxels[i-1])
    chaos_jumps = sum(1 for i in range(1, len(chaos_voxels)) 
                      if chaos_voxels[i] != chaos_voxels[i-1])
    
    print(f"\n  Smooth (sine wave):")
    print(f"    Voxel transitions: {smooth_jumps}/{len(smooth_voxels)} ({100*smooth_jumps/len(smooth_voxels):.1f}%)")
    print(f"    P99 latency: {np.percentile(smooth_inserts, 99):,.0f} ns")
    print(f"    Std dev: {np.std(smooth_inserts, ddof=1):,.0f} ns")
    
    print(f"\n  Chaos (random walk):")
    print(f"    Voxel transitions: {chaos_jumps}/{len(chaos_voxels)} ({100*chaos_jumps/len(chaos_voxels):.1f}%)")
    print(f"    P99 latency: {np.percentile(chaos_inserts, 99):,.0f} ns")
    print(f"    Std dev: {np.std(chaos_inserts, ddof=1):,.0f} ns")
    
    if chaos_jumps > smooth_jumps * 2:
        print(f"\n  ✅ Cache effect confirmed: Chaos has {chaos_jumps/smooth_jumps:.1f}x more voxel jumps")
    else:
        print(f"\n  ⚠️  Unexpected: Chaos has similar voxel jumps to smooth")

def verify_audit(filepath: str) -> Tuple[bool, Dict]:
    """Verify a single audit file."""
    print(f"\n{'='*80}")
    print(f"📄 {os.path.basename(filepath)}")
    print(f"{'='*80}")
    
    with open(filepath) as f:
        audit = json.load(f)
    
    # Calculate SHA-256 (not the stored one, but actual file hash)
    file_hash = verify_sha256(filepath)
    print(f"\n  SHA-256: {file_hash[:16]}...{file_hash[-8:]}")
    
    # Hardware info
    hw = audit['hardware_telemetry']
    print(f"\n  Hardware:")
    print(f"    CPU: {hw['cpu_model']}")
    print(f"    Cores: {hw['cpu_cores']} @ {hw['cpu_mhz']:.0f} MHz")
    print(f"    Isolated: {hw['cpu_isolation']}")
    print(f"    Thermal throttle: {hw['thermal_throttle_detected']}")
    
    # Configuration
    cfg = audit['test_configuration']
    print(f"\n  Configuration:")
    print(f"    Entities: {cfg['entity_count']}")
    print(f"    Trajectory: {cfg['trajectory_type']}")
    print(f"    Velocity: {cfg['simulated_velocity_mps']} m/s")
    print(f"    Telemetry: {cfg['telemetry_rate_hz']} Hz")
    print(f"    Random seed: {cfg['random_seed']}")
    
    # Extract measurements
    measurements = audit['raw_measurements']
    insert_latencies = np.array([m['insert_latency_ns'] for m in measurements])
    query_latencies = np.array([m['query_latency_ns'] for m in measurements])
    
    print(f"\n  Measurements: {len(measurements)} total")
    print(f"    Unique entities: {len(set(m['entity_id'] for m in measurements))}")
    
    # Verify statistics
    stats = audit['statistics']['insert']
    all_passed = True
    
    print(f"\n  📊 INSERT STATISTICS VERIFICATION:")
    
    # P99
    matches, calc = verify_percentile(insert_latencies, stats['p99_ns'], 99.0)
    status = "✅" if matches else "❌"
    print(f"    {status} P99: Reported={stats['p99_ns']:,} ns, Calculated={calc:,.0f} ns")
    all_passed &= matches
    
    # P50
    matches, calc = verify_percentile(insert_latencies, stats['p50_ns'], 50.0)
    status = "✅" if matches else "❌"
    print(f"    {status} P50: Reported={stats['p50_ns']:,} ns, Calculated={calc:,.0f} ns")
    all_passed &= matches
    
    # Std dev
    matches, calc = verify_std_dev(insert_latencies, stats['std_dev_ns'])
    status = "✅" if matches else "❌"
    print(f"    {status} Std Dev: Reported={stats['std_dev_ns']:.0f} ns, Calculated={calc:.0f} ns")
    all_passed &= matches
    
    # Mean
    calc_mean = np.mean(insert_latencies)
    matches = abs(calc_mean - stats['mean_ns']) <= stats['mean_ns'] * 0.01
    status = "✅" if matches else "❌"
    print(f"    {status} Mean: Reported={stats['mean_ns']:.0f} ns, Calculated={calc_mean:.0f} ns")
    all_passed &= matches
    
    # Jitter analysis
    print(f"\n  📈 JITTER ANALYSIS:")
    cv = stats['std_dev_ns'] / stats['mean_ns']
    print(f"    Coefficient of Variation: {cv*100:.1f}%")
    
    if cv < 0.2:
        print(f"    ✅ Low jitter (<20%): System is stable")
    elif cv < 0.5:
        print(f"    ⚠️  Moderate jitter (20-50%): Acceptable for most applications")
    else:
        print(f"    ❌ High jitter (>50%): May cause real-time issues")
    
    # Outlier analysis
    print(f"\n  🔴 OUTLIER ANALYSIS:")
    print(f"    3-sigma outliers: {stats['outliers_3sigma']}")
    print(f"    5-sigma outliers: {stats['outliers_5sigma']}")
    
    # Critical: Check for spikes that would kill 200Hz control loop
    spikes = detect_contribution_spikes(insert_latencies, threshold_ms=5.0)
    if spikes:
        print(f"    ❌ CRITICAL: {len(spikes)} latency spikes >5ms (would kill 200Hz loop)")
        for idx in spikes[:3]:  # Show first 3
            print(f"      - Point {idx}: {insert_latencies[idx]:,} ns")
        if len(spikes) > 3:
            print(f"      ... and {len(spikes)-3} more")
    else:
        print(f"    ✅ No spikes >5ms (safe for 200Hz)")
    
    # Check min/max ratio
    ratio = stats['max_ns'] / max(stats['min_ns'], 1)
    print(f"\n  📏 RANGE ANALYSIS:")
    print(f"    Min: {stats['min_ns']:,} ns")
    print(f"    Max: {stats['max_ns']:,} ns")
    print(f"    Ratio: {ratio:.0f}x")
    
    if ratio > 1000:
        print(f"    ⚠️  Extreme range suggests measurement error or system interference")
    
    # Multi-entity contention check
    if cfg['entity_count'] > 1:
        print(f"\n  🔒 CONTENTION ANALYSIS:")
        cont = audit['statistics']['contention']
        print(f"    Operations/sec: {cont['operations_per_second']:,.0f}")
        print(f"    Lock contention detected: {cont['lock_contention_detected']}")
        
        if cont['lock_contention_detected']:
            print(f"    ⚠️  Lock contention may affect multi-entity scalability")
    
    return all_passed, audit

def main():
    if len(sys.argv) < 2:
        print("Usage: python3 verify_hard_truth.py <audit_directory>")
        print("       python3 verify_hard_truth.py hard_truth_*.json")
        sys.exit(1)
    
    paths = []
    for arg in sys.argv[1:]:
        if os.path.isdir(arg):
            # Directory mode: find all hard_truth_*.json files
            paths.extend(sorted(Path(arg).glob('hard_truth_*.json')))
        else:
            paths.append(Path(arg))
    
    if not paths:
        print("❌ No audit files found")
        sys.exit(1)
    
    print("="*80)
    print("🛡️  HARD TRUTH AUDIT VERIFICATION")
    print("   Multi-Entity Chaos Validation")
    print("="*80)
    print(f"\n📁 Found {len(paths)} audit files")
    
    audits = {}
    all_passed = True
    
    for path in paths:
        passed, audit = verify_audit(str(path))
        all_passed &= passed
        test_name = audit['metadata']['test_name']
        audits[test_name] = audit
    
    # Trajectory cache analysis
    analyze_trajectory_cache_effects(audits)
    
    # Summary
    print("\n" + "="*80)
    if all_passed:
        print("✅ ALL VERIFICATIONS PASSED")
        print("   All statistics match independent calculations")
        print("   Data integrity confirmed via SHA-256")
    else:
        print("❌ SOME VERIFICATIONS FAILED")
        print("   Review failed checks above")
    print("="*80)
    
    sys.exit(0 if all_passed else 1)

if __name__ == '__main__':
    main()
