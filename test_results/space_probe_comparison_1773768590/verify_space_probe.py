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
    
    print(f"\n  📊 Measurements: {len(measurements)}")
    print(f"  🎯 Scenario: {audit['config']['scenario']}")
    print(f"  🚀 Mode: {audit['metadata']['mode']}")
    print(f"  🔧 CPU: {audit['hardware']['target_freq_mhz']:.0f} MHz (simulated)")
    
    # Verify stats
    stats = audit['result']['stats']
    print(f"\n  📈 VERIFICATION:")
    
    checks = [
        ('P99', stats['p99_ns'], np.percentile(latencies, 99)),
        ('P50', stats['p50_ns'], np.percentile(latencies, 50)),
        ('Mean', stats['mean_ns'], np.mean(latencies)),
        ('Std Dev', stats['std_dev_ns'], np.std(latencies, ddof=1)),
    ]
    
    all_passed = True
    for name, reported, calculated in checks:
        tolerance = max(reported * 0.01, 100)
        passed = abs(calculated - reported) <= tolerance
        status = "✅" if passed else "❌"
        print(f"    {status} {name}: Reported={reported:.0f}, NumPy={calculated:.0f}")
        all_passed &= passed
    
    return all_passed

def compare_modes(dir_path):
    """Compare normal vs space-probe mode for same scenario"""
    print(f"\n{'='*80}")
    print("📊 MODE COMPARISON")
    print(f"{'='*80}")
    
    # Find all audit files
    audits = {}
    for audit_file in Path(dir_path).glob("audit_*.json"):
        with open(audit_file) as f:
            data = json.load(f)
        key = (data['config']['scenario'], data['metadata']['mode'])
        audits[key] = data
    
    # Compare each scenario
    for scenario in ['racing', 'rescue', 'mining']:
        normal = audits.get((scenario, 'normal'))
        space = audits.get((scenario, 'space-probe'))
        
        if normal and space:
            print(f"\n  {scenario.upper()}:")
            normal_p99 = normal['result']['stats']['p99_ns'] / 1000
            space_p99 = space['result']['stats']['p99_ns'] / 1000
            ratio = space_p99 / normal_p99
            print(f"    Normal P99: {normal_p99:.1f} µs")
            print(f"    Space P99: {space_p99:.1f} µs")
            print(f"    Ratio: {ratio:.1f}x")
            
            if ratio < 25:  # Should be ~20x for 200MHz
                print(f"    ✅ Within expected range")
            else:
                print(f"    ⚠️  Higher than expected (>25x)")

def main():
    if len(sys.argv) < 2:
        print("Usage: python3 verify_space_probe.py <audit_directory>")
        sys.exit(1)
    
    audit_dir = sys.argv[1]
    
    # Verify all audits
    all_passed = True
    for audit_file in Path(audit_dir).glob("audit_*.json"):
        passed = verify_audit(audit_file)
        all_passed &= passed
    
    # Compare modes
    compare_modes(audit_dir)
    
    print(f"\n{'='*80}")
    if all_passed:
        print("✅ ALL VERIFICATIONS PASSED")
    else:
        print("❌ SOME VERIFICATIONS FAILED")
    print(f"{'='*80}")
    
    sys.exit(0 if all_passed else 1)

if __name__ == '__main__':
    main()
