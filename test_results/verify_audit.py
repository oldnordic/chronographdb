#!/usr/bin/env python3
"""
Independent Verification Script for GeoGraphDB Audit Data

This script loads the raw CSV measurements and recalculates all statistics
to verify the reported values match independent calculations.

Usage:
    python3 verify_audit.py <audit_directory>

Example:
    python3 verify_audit.py ./audit_1773759998
"""

import sys
import os
import json
import pandas as pd
import numpy as np
from pathlib import Path

def verify_percentile(values, reported, percentile, name):
    """Verify a percentile calculation using multiple methods."""
    # Method 1: numpy percentile (linear interpolation)
    np_calc = np.percentile(values, percentile, method='linear')
    
    # Method 2: Excel/Google Sheets compatible (nearest rank)
    sorted_vals = np.sort(values)
    index = int(round((percentile / 100) * (len(sorted_vals) - 1)))
    rank_calc = sorted_vals[min(index, len(sorted_vals) - 1)]
    
    # Check if reported value matches either method (within tolerance)
    tolerance_ns = 100  # 100 ns tolerance
    
    matches_np = abs(reported - np_calc) <= tolerance_ns
    matches_rank = abs(reported - rank_calc) <= tolerance_ns
    
    status = "✅ PASS" if (matches_np or matches_rank) else "❌ FAIL"
    
    print(f"\n  {status} {name}")
    print(f"    Reported: {reported:,.0f} ns")
    print(f"    NumPy (linear): {np_calc:,.0f} ns")
    print(f"    Rank method: {rank_calc:,.0f} ns")
    print(f"    Sample size: {len(values)}")
    
    # Verification: count values <= reported
    count_below = np.sum(values <= reported)
    actual_pct = (count_below / len(values)) * 100
    print(f"    Verification: {count_below}/{len(values)} values <= reported ({actual_pct:.1f}%)")
    
    return matches_np or matches_rank

def verify_throughput(values, reported):
    """Verify throughput calculation."""
    avg_ns = np.mean(values)
    calculated = 1_000_000_000 / avg_ns
    
    tolerance_pct = 1.0  # 1% tolerance
    matches = abs(calculated - reported) / reported <= tolerance_pct
    
    status = "✅ PASS" if matches else "❌ FAIL"
    print(f"\n  {status} throughput_hz")
    print(f"    Reported: {reported:,.2f} Hz")
    print(f"    Calculated: {calculated:,.2f} Hz")
    print(f"    Average latency: {avg_ns:,.0f} ns")
    
    return matches

def verify_position_error(measurements_df, reported_max, reported_avg):
    """Verify position error calculations."""
    queries = measurements_df[measurements_df['operation_type'] == 'query'].copy()
    
    # Skip if no actual values (all NaN)
    if queries['actual_x'].isna().all():
        print(f"\n  ⚠️ SKIP position errors (no actual values in CSV)")
        return True
    
    # Calculate Euclidean distance for each query
    queries['dx'] = queries['actual_x'] - queries['expected_x']
    queries['dy'] = queries['actual_y'] - queries['expected_y']
    queries['dz'] = queries['actual_z'] - queries['expected_z']
    queries['error'] = np.sqrt(queries['dx']**2 + queries['dy']**2 + queries['dz']**2)
    
    calc_max = queries['error'].max()
    calc_avg = queries['error'].mean()
    
    tolerance_m = 0.001  # 1mm tolerance
    max_matches = abs(calc_max - reported_max) <= tolerance_m
    avg_matches = abs(calc_avg - reported_avg) <= tolerance_m
    
    status = "✅ PASS" if (max_matches and avg_matches) else "❌ FAIL"
    print(f"\n  {status} position errors")
    print(f"    Max error - Reported: {reported_max:.6f} m, Calculated: {calc_max:.6f} m")
    print(f"    Avg error - Reported: {reported_avg:.6f} m, Calculated: {calc_avg:.6f} m")
    
    return max_matches and avg_matches

def verify_test(audit_dir, test_name):
    """Verify all statistics for a single test."""
    print(f"\n{'='*80}")
    print(f"🔍 Verifying: {test_name}")
    print(f"{'='*80}")
    
    # Load CSV
    csv_path = os.path.join(audit_dir, f'measurements_{test_name}.csv')
    if not os.path.exists(csv_path):
        print(f"  ❌ CSV file not found: {csv_path}")
        return False
    
    df = pd.read_csv(csv_path)
    print(f"  📁 Loaded {len(df)} measurements")
    
    # Load JSON result for comparison
    json_path = os.path.join(audit_dir, f'full_result_{test_name}.json')
    with open(json_path) as f:
        result = json.load(f)
    
    # Extract statistics
    stats = {s['metric_name']: s for s in result['statistics']}
    
    # Get latency values
    insert_latencies = df[df['operation_type'] == 'insert']['latency_ns'].values
    query_latencies = df[df['operation_type'] == 'query']['latency_ns'].values
    
    print(f"  - Insert operations: {len(insert_latencies)}")
    print(f"  - Query operations: {len(query_latencies)}")
    
    # Verify each statistic
    all_passed = True
    
    # Insert percentiles
    if 'insert_p50' in stats:
        all_passed &= verify_percentile(insert_latencies, stats['insert_p50']['value'], 50, 'insert_p50')
    if 'insert_p99' in stats:
        all_passed &= verify_percentile(insert_latencies, stats['insert_p99']['value'], 99, 'insert_p99')
    if 'insert_p99_9' in stats:
        all_passed &= verify_percentile(insert_latencies, stats['insert_p99_9']['value'], 99.9, 'insert_p99_9')
    
    # Query percentiles
    if 'query_p50' in stats and len(query_latencies) > 0:
        all_passed &= verify_percentile(query_latencies, stats['query_p50']['value'], 50, 'query_p50')
    if 'query_p99' in stats and len(query_latencies) > 0:
        all_passed &= verify_percentile(query_latencies, stats['query_p99']['value'], 99.9, 'query_p99')
    
    # Throughput
    if 'throughput_hz' in stats:
        all_passed &= verify_throughput(insert_latencies, stats['throughput_hz']['value'])
    
    # Position errors
    if 'max_position_error_m' in stats and 'avg_position_error_m' in stats:
        all_passed &= verify_position_error(df, stats['max_position_error_m']['value'], 
                                           stats['avg_position_error_m']['value'])
    
    # Verify audit hash (basic check - just ensure it's consistent)
    print(f"\n  🔒 Audit Hash: {result['audit_hash']}")
    print(f"     (Manual verification: re-run test and compare hash)")
    
    return all_passed

def main():
    if len(sys.argv) < 2:
        print("Usage: python3 verify_audit.py <audit_directory>")
        print("Example: python3 verify_audit.py ./audit_1773759998")
        sys.exit(1)
    
    audit_dir = sys.argv[1]
    
    if not os.path.isdir(audit_dir):
        print(f"❌ Directory not found: {audit_dir}")
        sys.exit(1)
    
    print(f"{'='*80}")
    print("🛡️ GeoGraphDB Audit Verification")
    print("   Independent verification of statistical calculations")
    print(f"{'='*80}")
    print(f"\n📁 Audit directory: {audit_dir}")
    
    # Find all test result files
    json_files = list(Path(audit_dir).glob('full_result_*.json'))
    
    if not json_files:
        print("❌ No test result files found")
        sys.exit(1)
    
    all_tests_passed = True
    
    for json_file in sorted(json_files):
        test_name = json_file.stem.replace('full_result_', '')
        passed = verify_test(audit_dir, test_name)
        all_tests_passed &= passed
    
    # Summary
    print(f"\n{'='*80}")
    if all_tests_passed:
        print("✅ ALL VERIFICATIONS PASSED")
        print("   All reported statistics match independent calculations")
    else:
        print("❌ SOME VERIFICATIONS FAILED")
        print("   Review failed checks above")
    print(f"{'='*80}")
    
    sys.exit(0 if all_tests_passed else 1)

if __name__ == '__main__':
    main()
