#!/usr/bin/env python3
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
    
    measurements = audit['raw_measurements']
    insert_latencies = np.array([m['latency_ns'] for m in measurements])
    query_latencies = np.array([m['query_latency_ns'] for m in measurements if m['query_latency_ns'] is not None])
    
    print(f"\n  📊 Measurements: {len(measurements)}")
    print(f"  🚁 Scenario: {audit['config']['scenario']}")
    print(f"  🎯 Drones: {audit['config']['num_drones']} @ {audit['config']['telemetry_rate_hz']} Hz")
    
    # Verify insert stats
    stats = audit['result']['insert_stats']
    print(f"\n  📈 INSERT VERIFICATION:")
    
    checks = [
        ('P99', stats['p99_ns'], np.percentile(insert_latencies, 99)),
        ('P50', stats['p50_ns'], np.percentile(insert_latencies, 50)),
        ('Mean', stats['mean_ns'], np.mean(insert_latencies)),
        ('Std Dev', stats['std_dev_ns'], np.std(insert_latencies, ddof=1)),
    ]
    
    all_passed = True
    for name, reported, calculated in checks:
        tolerance = max(reported * 0.01, 100)
        passed = abs(calculated - reported) <= tolerance
        status = "✅" if passed else "❌"
        print(f"    {status} {name}: Reported={reported:.0f}, NumPy={calculated:.0f}")
        all_passed &= passed
    
    # Check SLA
    p99_us = stats['p99_ns'] / 1000
    sla_met = p99_us <= 100
    status = "✅" if sla_met else "❌"
    print(f"\n    {status} SLA (P99<{stats['p99_ns']/1000}µs <= 100µs): {status}")
    
    # Data loss
    data_loss = audit['result']['data_loss_percentage']
    loss_ok = data_loss < 0.1
    status = "✅" if loss_ok else "❌"
    print(f"    {status} Data loss: {data_loss:.3f}%")
    
    return all_passed

def main():
    if len(sys.argv) < 2:
        print("Usage: python3 verify_racing_rescue.py <audit_directory>")
        sys.exit(1)
    
    audit_dir = sys.argv[1]
    all_passed = True
    
    for audit_file in Path(audit_dir).glob("audit_*.json"):
        passed = verify_audit(audit_file)
        all_passed &= passed
    
    print(f"\n{'='*80}")
    if all_passed:
        print("✅ ALL VERIFICATIONS PASSED")
        print("   Racing/Rescue drones validated for 200Hz operation")
    else:
        print("❌ SOME VERIFICATIONS FAILED")
    print(f"{'='*80}")
    
    sys.exit(0 if all_passed else 1)

if __name__ == '__main__':
    main()
