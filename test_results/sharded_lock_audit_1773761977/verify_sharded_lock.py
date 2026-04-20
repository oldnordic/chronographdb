#!/usr/bin/env python3
"""
ShardedLock Audit Verification Script

Independently verifies statistics from JSON audit files using NumPy.
"""

import sys
import json
import numpy as np
from pathlib import Path

def verify_audit(filepath):
    print(f"\n{'='*80}")
    print(f"📄 {Path(filepath).name}")
    print(f"{'='*80}")
    
    with open(filepath) as f:
        audit = json.load(f)
    
    # Load raw measurements
    measurements = audit['raw_measurements']
    latencies = np.array([m['latency_ns'] for m in measurements])
    
    print(f"\n  📊 Raw measurements: {len(measurements)}")
    print(f"  🔧 Implementation: {audit['config']['implementation']}")
    print(f"  🧵 Threads: {audit['config']['num_threads']}")
    
    # Verify statistics
    stats = audit['result']['stats']
    all_passed = True
    
    print(f"\n  📈 STATISTICAL VERIFICATION:")
    
    # P99
    np_p99 = np.percentile(latencies, 99, method='linear')
    reported_p99 = stats['p99_ns']
    tolerance = max(reported_p99 * 0.01, 100)  # 1% or 100ns
    passed = abs(np_p99 - reported_p99) <= tolerance
    status = "✅" if passed else "❌"
    print(f"    {status} P99: Reported={reported_p99:,} ns, NumPy={np_p99:,.0f} ns")
    all_passed &= passed
    
    # P50
    np_p50 = np.percentile(latencies, 50, method='linear')
    reported_p50 = stats['p50_ns']
    passed = abs(np_p50 - reported_p50) <= tolerance
    status = "✅" if passed else "❌"
    print(f"    {status} P50: Reported={reported_p50:,} ns, NumPy={np_p50:,.0f} ns")
    all_passed &= passed
    
    # Mean
    np_mean = np.mean(latencies)
    reported_mean = stats['mean_ns']
    passed = abs(np_mean - reported_mean) <= reported_mean * 0.01
    status = "✅" if passed else "❌"
    print(f"    {status} Mean: Reported={reported_mean:.0f} ns, NumPy={np_mean:.0f} ns")
    all_passed &= passed
    
    # Std Dev (sample)
    np_std = np.std(latencies, ddof=1)
    reported_std = stats['std_dev_ns']
    passed = abs(np_std - reported_std) <= reported_std * 0.05
    status = "✅" if passed else "❌"
    print(f"    {status} Std Dev: Reported={reported_std:.0f} ns, NumPy={np_std:.0f} ns")
    all_passed &= passed
    
    # Throughput
    total_time_sec = audit['result']['total_time_ms'] / 1000.0
    np_throughput = len(measurements) / total_time_sec
    reported_throughput = audit['result']['ops_per_second']
    passed = abs(np_throughput - reported_throughput) <= reported_throughput * 0.01
    status = "✅" if passed else "❌"
    print(f"    {status} Throughput: Reported={reported_throughput:.0f}, NumPy={np_throughput:.0f}")
    all_passed &= passed
    
    # Coefficient of Variation
    np_cv = np_std / np_mean
    reported_cv = stats['cv']
    passed = abs(np_cv - reported_cv) <= reported_cv * 0.01
    status = "✅" if passed else "❌"
    print(f"    {status} CV: Reported={reported_cv:.4f}, NumPy={np_cv:.4f}")
    all_passed &= passed
    
    return all_passed

def compare_results(dir_path):
    single_path = Path(dir_path) / "audit_single_rwlock.json"
    sharded_path = Path(dir_path) / "audit_sharded_lock.json"
    
    if not single_path.exists() or not sharded_path.exists():
        print("❌ Both audit files required for comparison")
        return
    
    with open(single_path) as f:
        single = json.load(f)
    with open(sharded_path) as f:
        sharded = json.load(f)
    
    print(f"\n{'='*80}")
    print("📊 COMPARISON SUMMARY")
    print(f"{'='*80}")
    
    single_throughput = single['result']['ops_per_second']
    sharded_throughput = sharded['result']['ops_per_second']
    speedup = sharded_throughput / single_throughput
    
    single_p99 = single['result']['stats']['p99_ns']
    sharded_p99 = sharded['result']['stats']['p99_ns']
    latency_improvement = (1.0 - sharded_p99 / single_p99) * 100.0
    
    print(f"\n  Speedup: {speedup:.2f}×")
    print(f"  Latency reduction: {latency_improvement:.1f}%")
    
    if speedup > 4.0:
        print(f"  ✅ EXCELLENT: Speedup > 4×")
    elif speedup > 2.0:
        print(f"  ✅ GOOD: Speedup > 2×")
    else:
        print(f"  ⚠️  MODERATE: Speedup < 2×")

def main():
    if len(sys.argv) < 2:
        print("Usage: python3 verify_sharded_lock.py <audit_directory>")
        sys.exit(1)
    
    audit_dir = sys.argv[1]
    
    # Verify each audit file
    all_passed = True
    for audit_file in Path(audit_dir).glob("audit_*.json"):
        passed = verify_audit(audit_file)
        all_passed &= passed
    
    # Compare results
    compare_results(audit_dir)
    
    print(f"\n{'='*80}")
    if all_passed:
        print("✅ ALL VERIFICATIONS PASSED")
        print("   All statistics match NumPy calculations")
    else:
        print("❌ SOME VERIFICATIONS FAILED")
    print(f"{'='*80}")
    
    sys.exit(0 if all_passed else 1)

if __name__ == '__main__':
    main()
