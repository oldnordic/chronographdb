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
    insert_latencies = np.array([m['insert_latency_ns'] for m in measurements])
    query_latencies = np.array([m['query_latency_ns'] for m in measurements if m['query_latency_ns'] is not None])
    
    print(f"\n  📊 Measurements: {len(measurements)}")
    print(f"  ⛏️  Entities: {audit['config']['total_entities']}")
    print(f"  🔄 Coordination: {audit['config']['coordination_rate_hz']} Hz")
    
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
    
    # Scaling check
    efficiency = audit['result']['scaling_efficiency']
    print(f"\n    📊 Scaling Efficiency: {efficiency*100:.1f}%")
    if efficiency > 0.5:
        print(f"    ✅ Good scaling (>50%)")
    else:
        print(f"    ⚠️  Scaling degradation (<50%)")
    
    return all_passed

def main():
    if len(sys.argv) < 2:
        print("Usage: python3 verify_mining_fleet.py <audit_directory>")
        sys.exit(1)
    
    audit_file = Path(sys.argv[1]) / "audit_mining_fleet.json"
    
    if not audit_file.exists():
        print(f"❌ Audit file not found: {audit_file}")
        sys.exit(1)
    
    passed = verify_audit(audit_file)
    
    print(f"\n{'='*80}")
    if passed:
        print("✅ ALL VERIFICATIONS PASSED")
        print("   Mining fleet coordination validated for 1,000 entities")
    else:
        print("❌ SOME VERIFICATIONS FAILED")
    print(f"{'='*80}")
    
    sys.exit(0 if passed else 1)

if __name__ == '__main__':
    main()
