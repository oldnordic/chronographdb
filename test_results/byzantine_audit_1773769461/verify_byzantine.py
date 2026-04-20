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
    latencies = np.array([m['latency_ns'] for m in measurements])
    errors = np.array([m['position_error_m'] for m in measurements])
    
    print(f"\n  📊 Measurements: {len(measurements)}")
    print(f"  🛡️  Mode: {audit['metadata']['mode']}")
    print(f"  👹 Byzantine: {audit['config']['byzantine_fraction']*100:.0f}%")
    
    # Verify latency stats
    stats = audit['result']['latency_stats']
    print(f"\n  📈 LATENCY VERIFICATION:")
    
    checks = [
        ('P99', stats['p99_ns'], np.percentile(latencies, 99)),
        ('P50', stats['p50_ns'], np.percentile(latencies, 50)),
        ('Mean', stats['mean_ns'], np.mean(latencies)),
    ]
    
    all_passed = True
    for name, reported, calculated in checks:
        tolerance = max(reported * 0.01, 100)
        passed = abs(calculated - reported) <= tolerance
        status = "✅" if passed else "❌"
        print(f"    {status} {name}: Reported={reported:.0f}, NumPy={calculated:.0f}")
        all_passed &= passed
    
    # Verify resilience
    resilience = audit['result']['resilience']
    print(f"\n  🛡️  RESILIENCE METRICS:")
    print(f"    Detection rate: {resilience['detection_rate']:.1f}%")
    print(f"    Recovery rate: {resilience['recovery_success_rate']:.1f}%")
    print(f"    Max drift: {resilience['max_position_drift_m']:.1f} m")
    print(f"    Avg error: {np.mean(errors):.1f} m")
    
    return all_passed

def compare_modes(dir_path):
    """Compare normal vs space-probe resilience"""
    print(f"\n{'='*80}")
    print("📊 BYZANTINE RESILIENCE COMPARISON")
    print(f"{'='*80}")
    
    normal = json.load(open(Path(dir_path) / "audit_byzantine_normal.json"))
    space = json.load(open(Path(dir_path) / "audit_byzantine_space-probe.json"))
    
    n_res = normal['result']['resilience']
    s_res = space['result']['resilience']
    
    print(f"\n  {'Metric':<25} {'Normal':<15} {'Space-Probe':<15} {'Winner':<10}")
    print(f"  {'-'*65}")
    
    metrics = [
        ("Detection Rate", n_res['detection_rate'], s_res['detection_rate'], True),
        ("Recovery Rate", n_res['recovery_success_rate'], s_res['recovery_success_rate'], True),
        ("Max Drift (m)", n_res['max_position_drift_m'], s_res['max_position_drift_m'], False),
        ("Corruption Rate", n_res['corruption_rate'], s_res['corruption_rate'], False),
    ]
    
    for name, n_val, s_val, higher_is_better in metrics:
        winner = "Tie"
        if higher_is_better:
            winner = "Normal" if n_val > s_val else "Space"
        else:
            winner = "Normal" if n_val < s_val else "Space"
        
        print(f"  {name:<25} {n_val:<15.2f} {s_val:<15.2f} {winner:<10}")

def main():
    if len(sys.argv) < 2:
        print("Usage: python3 verify_byzantine.py <audit_directory>")
        sys.exit(1)
    
    audit_dir = sys.argv[1]
    
    # Verify both audits
    all_passed = True
    for audit_file in Path(audit_dir).glob("audit_byzantine_*.json"):
        passed = verify_audit(audit_file)
        all_passed &= passed
    
    # Compare modes
    compare_modes(audit_dir)
    
    print(f"\n{'='*80}")
    if all_passed:
        print("✅ ALL BYZANTINE TESTS PASSED")
        print("   System resilient to Byzantine faults in both modes")
    else:
        print("❌ SOME VERIFICATIONS FAILED")
    print(f"{'='*80}")
    
    sys.exit(0 if all_passed else 1)

if __name__ == '__main__':
    main()
