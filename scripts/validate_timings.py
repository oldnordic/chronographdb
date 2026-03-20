#!/usr/bin/env python3
"""
Validates Rust benchmark timings against NumPy.

Percentile method: floor nearest-rank = np.percentile(..., method='lower')
This matches the Rust implementation exactly.

Usage: python3 scripts/validate_timings.py <json_file>
"""
import sys
import json
import numpy as np
from collections import defaultdict


def pct_lower(arr: np.ndarray, p: float) -> float:
    """floor nearest-rank — matches Rust pct_ns() exactly."""
    return float(np.percentile(arr, p, method='lower'))


def validate_run(run: dict) -> dict:
    raw = np.array(run.get("raw_ns", run.get("raw_ns_sample", [])), dtype=np.float64)
    n = len(raw)
    timer_oh = run.get("timer_overhead_ns", 0)
    amortised = run.get("amortised", False)
    label = run["label"]

    assert np.all(raw >= 0), f"Negative timings in {label} run {run['run_id']}"

    median = np.median(raw)
    n_outliers = int(np.sum(raw > median * 1000))

    # Compute percentiles with our floor nearest-rank method
    np_p50 = pct_lower(raw, 50.0)
    np_p90 = pct_lower(raw, 90.0)
    np_p95 = pct_lower(raw, 95.0)
    np_p99 = pct_lower(raw, 99.0)

    rust_p50 = run["p50_ns"]
    rust_p99 = run["p99_ns"]

    # Rust must match NumPy floor nearest-rank exactly
    p50_match = (rust_p50 == np_p50)
    p99_match = (run["p99_ns"] == pct_lower(raw, 99.0))

    # Signal-to-noise: subtract timer overhead
    signal_p50 = max(0, np_p50 - timer_oh) if not amortised else np_p50

    cv = float(np.std(raw) / np.mean(raw) * 100) if np.mean(raw) > 0 else 0.0

    return {
        "label":        label,
        "run_id":       run["run_id"],
        "n":            n,
        "amortised":    amortised,
        "timer_oh":     timer_oh,
        "rust_p50":     rust_p50,
        "rust_p99":     rust_p99,
        "np_p50":       np_p50,
        "np_p90":       np_p90,
        "np_p95":       np_p95,
        "np_p99":       np_p99,
        "signal_p50":   signal_p50,
        "p50_match":    p50_match,
        "p99_match":    p99_match,
        "n_outliers":   n_outliers,
        "cv_pct":       cv,
        "bytes_copied": run.get("bytes_copied", 0),
        "nodes/chunk":  run.get("nodes_per_chunk", 0),
        "bytes/node":   run.get("bytes_per_node", 0),
        "optimizer_check": run.get("optimizer_check", ""),
    }


def section(title: str):
    print(f"\n{'='*70}\n{title}\n{'='*70}")


def main():
    if len(sys.argv) < 2:
        print(f"Usage: {sys.argv[0]} <json_file>"); sys.exit(1)

    with open(sys.argv[1]) as f:
        data = json.load(f)

    print(f"\nValidating {len(data)} entries — NumPy {np.__version__}")
    print(f"Percentile method: floor nearest-rank (np.percentile method='lower')")

    by_label = defaultdict(list)
    for run in data:
        by_label[run["label"]].append(run)

    all_pass = True
    summary_rows = []

    for label, runs in by_label.items():
        section(f"LABEL: {label}  ({len(runs)} runs)")
        analysed = [validate_run(r) for r in runs]

        amortised = analysed[0]["amortised"]
        timer_oh  = analysed[0]["timer_oh"]

        # ── Percentile match check ────────────────────────────────────────────
        print(f"\n  {'Run':>3}  {'Rust P50':>10}  {'NumPy P50':>10}  {'Match':>6}  "
              f"{'Signal P50':>12}  {'CV%':>7}  {'Outliers':>9}")
        print(f"  {'-'*3}  {'-'*10}  {'-'*10}  {'-'*6}  {'-'*12}  {'-'*7}  {'-'*9}")
        for a in analysed:
            match_sym = "✓" if a["p50_match"] else "✗"
            amort_tag = " (amortised)" if a["amortised"] else ""
            print(f"  {a['run_id']:>3}  {a['rust_p50']:>9.0f}  {a['np_p50']:>9.1f}  "
                  f"  {match_sym:>5}  "
                  f"  {a['signal_p50']:>10.0f}  "
                  f"  {a['cv_pct']:>6.1f}%  "
                  f"  {a['n_outliers']:>8}")
            if not a["p50_match"]:
                diff = abs(a["rust_p50"] - a["np_p50"])
                print(f"    ✗ BUG: Rust P50={a['rust_p50']} ≠ NumPy-lower P50={a['np_p50']} "
                      f"(diff={diff:.0f} ns)")
                all_pass = False

        # ── Reproducibility ───────────────────────────────────────────────────
        p50s = [a["np_p50"] for a in analysed]
        cv_across = float(np.std(p50s) / np.mean(p50s) * 100) if np.mean(p50s) > 0 else 0
        p50_range = max(p50s) - min(p50s)
        print(f"\n  Reproducibility: P50 range={p50_range:.0f} ns  CV={cv_across:.1f}%  "
              f"values={[int(x) for x in p50s]}")
        if   cv_across < 5:  print(f"  ✓ EXCELLENT (CV < 5%)")
        elif cv_across < 20: print(f"  ✓ ACCEPTABLE (CV < 20%)")
        else:                print(f"  ⚠ HIGH VARIANCE (CV={cv_across:.1f}%) — not stable"); all_pass = False

        # ── Timer overhead note ───────────────────────────────────────────────
        avg_p50 = float(np.mean(p50s))
        avg_signal = float(np.mean([a["signal_p50"] for a in analysed]))
        if not amortised and avg_p50 < timer_oh * 3:
            print(f"\n  ⚠ NEAR NOISE FLOOR: P50={avg_p50:.0f} ns ≈ {avg_p50/timer_oh:.1f}× timer overhead ({timer_oh} ns)")
            print(f"     Signal ≈ {avg_signal:.0f} ns — use amortised measurement for precise values")
        elif amortised:
            print(f"\n  ✓ Amortised: timer overhead ({timer_oh} ns) divided across {1000} ops")
            print(f"     Reported values already have overhead amortised")

        # ── Optimizer check ───────────────────────────────────────────────────
        checksums = set(a["optimizer_check"] for a in analysed)
        if len(checksums) == 1 and "checksum=0" in checksums:
            print(f"  ⚠ OPTIMIZER CONCERN: all runs produced checksum=0 — may be dead-code eliminated")
            all_pass = False
        else:
            print(f"  ✓ Optimizer check: non-zero checksums {checksums}")

        # ── Bandwidth (for Vec path) ──────────────────────────────────────────
        if analysed[0]["bytes_copied"] > 0:
            bpc  = analysed[0]["bytes_copied"]
            p50s_sec = avg_p50 / 1e9
            bw_gb_s  = bpc / p50s_sec / 1e9
            print(f"\n  Bytes copied/call: {bpc:,} B")
            print(f"  Copy bandwidth:    {bw_gb_s:.1f} GB/s  (P50={avg_p50:.0f} ns)")

        # Summary row
        summary_rows.append({
            "label":     label,
            "p50_ns":    int(np.mean(p50s)),
            "p99_ns":    int(np.mean([a["np_p99"] for a in analysed])),
            "cv_pct":    round(cv_across, 1),
            "signal_ns": int(avg_signal),
            "bytes":     analysed[0]["bytes_copied"],
            "samples":   analysed[0]["n"],
            "amortised": amortised,
            "all_match": all(a["p50_match"] for a in analysed),
        })

    # ── Final summary ─────────────────────────────────────────────────────────
    section("FINAL SUMMARY (averaged across runs, all values in nanoseconds)")
    print(f"\n  {'Label':<38}  {'P50':>7}  {'P99':>7}  {'Signal':>8}  {'CV%':>5}  {'bytes':>8}  {'match':>5}")
    print(f"  {'-'*38}  {'-'*7}  {'-'*7}  {'-'*8}  {'-'*5}  {'-'*8}  {'-'*5}")
    for r in summary_rows:
        match_sym = "✓" if r["all_match"] else "✗"
        amort_tag = "†" if r["amortised"] else " "
        print(f"  {r['label']:<38}  {r['p50_ns']:>6}  {r['p99_ns']:>6}  "
              f"  {r['signal_ns']:>7}  {r['cv_pct']:>5}  {r['bytes']:>8}  {match_sym:>5}{amort_tag}")
    print(f"\n  † amortised = timer overhead divided across 1000 ops")

    section("VERDICT")
    if all_pass:
        print("\n  ✓ ALL CHECKS PASSED")
        print("  ✓ Rust floor nearest-rank matches NumPy method='lower' exactly")
        print("  ✓ Results reproducible")
        print("  ✓ Optimizer not eliminating work (non-zero checksums)")
    else:
        print("\n  ✗ ISSUES FOUND — see warnings above")

    print(f"\n  Percentile note:")
    print(f"    Rust pct_ns() uses floor() nearest-rank.")
    print(f"    NumPy method='lower' is identical.")
    print(f"    NumPy default ('linear') uses interpolation — may differ by <1 ns at large N.")
    print()


if __name__ == "__main__":
    main()
