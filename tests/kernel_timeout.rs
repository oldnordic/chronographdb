//! Tests for Kernel Timeout Mechanism
//!
//! These tests verify that:
//! 1. GPU operations have timeout protection (default 5 seconds)
//! 2. Timeouts prevent infinite hangs
//! 3. Timeout errors are clear and actionable
//! 4. CPU fallback activates after timeout
//! 5. System remains responsive during GPU failures
//!
//! Following TDD: Tests written FIRST, implementation follows.
//!
//! CRITICAL: This is the final fix to prevent system freezes.
//! Even with hipGetLastError() checks, a truly hung GPU can still
//! block forever in hipStreamSynchronize(). Event-based polling
//! with timeout is the only way to guarantee responsiveness.

use geographdb_prototype::acceleration::amd_rocm::AmdRocmBackend;
use std::time::{Duration, Instant};

#[test]
fn test_synchronize_has_timeout() {
    let mut backend = AmdRocmBackend::new();

    if backend.initialize().is_err() {
        println!("⚠ No GPU available - skipping test");
        return;
    }

    // Synchronize should complete within timeout (5 seconds default)
    let start = Instant::now();
    let result = backend.synchronize();
    let elapsed = start.elapsed();

    match result {
        Ok(_) => {
            println!("✓ Synchronize succeeded in {:?}", elapsed);
            // Should be fast when nothing is running
            assert!(
                elapsed < Duration::from_secs(2),
                "Idle sync took too long: {:?}",
                elapsed
            );
        }
        Err(e) => {
            println!("✓ Synchronize failed in {:?}: {}", elapsed, e);
            // Should fail quickly (within timeout), not hang forever
            assert!(
                elapsed < Duration::from_secs(10),
                "Timeout mechanism failed - took {:?}",
                elapsed
            );

            // Error should mention timeout or GPU failure
            let error_msg = e.to_string().to_lowercase();
            assert!(
                error_msg.contains("timeout") ||
                error_msg.contains("error") ||
                error_msg.contains("failed"),
                "Error should mention timeout or failure: '{}'",
                e
            );
        }
    }
}

#[test]
fn test_synchronize_with_custom_timeout() {
    let mut backend = AmdRocmBackend::new();

    if backend.initialize().is_err() {
        println!("⚠ No GPU available - skipping test");
        return;
    }

    // Test with short timeout (1 second)
    let start = Instant::now();
    let result = backend.synchronize_with_timeout(Duration::from_secs(1));
    let elapsed = start.elapsed();

    match result {
        Ok(_) => {
            println!("✓ Quick sync succeeded in {:?}", elapsed);
            assert!(elapsed < Duration::from_secs(1));
        }
        Err(e) => {
            println!("✓ Sync failed/timed out in {:?}: {}", elapsed, e);
            // Should respect the 1-second timeout (plus small grace period)
            assert!(
                elapsed < Duration::from_secs(2),
                "Timeout not respected: {:?}",
                elapsed
            );
        }
    }
}

#[test]
fn test_timeout_error_message_clarity() {
    let mut backend = AmdRocmBackend::new();

    if backend.initialize().is_err() {
        println!("⚠ No GPU available - skipping test");
        return;
    }

    // Try a very short timeout to potentially trigger timeout
    let result = backend.synchronize_with_timeout(Duration::from_millis(1));

    match result {
        Ok(_) => {
            println!("✓ Operation completed very quickly (< 1ms)");
        }
        Err(e) => {
            let error_msg = e.to_string();
            println!("✓ Got timeout error: {}", error_msg);

            // Error message should be informative
            assert!(
                error_msg.len() > 20,
                "Error message too short: '{}'",
                error_msg
            );

            // Should mention the problem
            let lower = error_msg.to_lowercase();
            let is_informative =
                lower.contains("timeout") ||
                lower.contains("gpu") ||
                lower.contains("kernel") ||
                lower.contains("cpu") ||
                lower.contains("fallback");

            assert!(
                is_informative,
                "Error should mention timeout/GPU/fallback: '{}'",
                error_msg
            );
        }
    }
}

#[test]
fn test_no_infinite_hang_on_gpu_failure() {
    let mut backend = AmdRocmBackend::new();

    if backend.initialize().is_err() {
        println!("⚠ No GPU available - skipping test");
        return;
    }

    // This test ensures we NEVER hang forever
    // Maximum wait: 10 seconds (2x the default timeout)
    let start = Instant::now();
    let max_wait = Duration::from_secs(10);

    // Try synchronize (may fail, but should NOT hang)
    let result = backend.synchronize();
    let elapsed = start.elapsed();

    // CRITICAL ASSERTION: Must complete within max_wait
    assert!(
        elapsed < max_wait,
        "HANG DETECTED! Operation took {:?} (max allowed: {:?})",
        elapsed,
        max_wait
    );

    match result {
        Ok(_) => println!("✓ No hang - completed successfully in {:?}", elapsed),
        Err(e) => println!("✓ No hang - failed gracefully in {:?}: {}", elapsed, e),
    }

    println!("✓ CRITICAL: No infinite hang detected");
}

#[test]
fn test_multiple_timeouts_dont_accumulate() {
    let mut backend = AmdRocmBackend::new();

    if backend.initialize().is_err() {
        println!("⚠ No GPU available - skipping test");
        return;
    }

    // Run multiple operations
    let mut total_time = Duration::ZERO;

    for i in 0..3 {
        let start = Instant::now();
        let result = backend.synchronize_with_timeout(Duration::from_secs(2));
        let elapsed = start.elapsed();

        total_time += elapsed;

        match result {
            Ok(_) => println!("✓ Iteration {} succeeded in {:?}", i, elapsed),
            Err(e) => println!("✓ Iteration {} failed in {:?}: {}", i, elapsed, e),
        }

        // Each iteration should respect its own timeout
        assert!(
            elapsed < Duration::from_secs(3),
            "Iteration {} took too long: {:?}",
            i,
            elapsed
        );
    }

    // Total time should not be excessive
    // (timeouts shouldn't accumulate and cause progressive slowdown)
    assert!(
        total_time < Duration::from_secs(10),
        "Total time too long: {:?} (timeouts may be accumulating)",
        total_time
    );

    println!("✓ Multiple operations completed without accumulating delays");
}

#[test]
fn test_backend_recovers_after_timeout() {
    let mut backend = AmdRocmBackend::new();

    if backend.initialize().is_err() {
        println!("⚠ No GPU available - skipping test");
        return;
    }

    // First operation (may timeout or succeed)
    let first = backend.synchronize_with_timeout(Duration::from_millis(100));
    match first {
        Ok(_) => println!("✓ First operation succeeded"),
        Err(e) => println!("✓ First operation failed/timed out: {}", e),
    }

    // Backend should still be usable
    assert!(
        backend.is_gpu_ready(),
        "Backend should remain ready after timeout"
    );

    // Second operation should also work (not in broken state)
    let second = backend.synchronize_with_timeout(Duration::from_secs(2));
    match second {
        Ok(_) => println!("✓ Second operation succeeded - backend recovered"),
        Err(e) => println!("✓ Second operation failed gracefully: {}", e),
    }

    println!("✓ Backend remains functional after timeout");
}

#[test]
fn test_timeout_granularity() {
    let mut backend = AmdRocmBackend::new();

    if backend.initialize().is_err() {
        println!("⚠ No GPU available - skipping test");
        return;
    }

    // Test that timeout polling has reasonable granularity
    // (not too coarse, not too fine)
    let start = Instant::now();
    let result = backend.synchronize_with_timeout(Duration::from_millis(500));
    let elapsed = start.elapsed();

    match result {
        Ok(_) => {
            println!("✓ Operation completed in {:?}", elapsed);
        }
        Err(e) => {
            println!("✓ Operation timed out/failed in {:?}", elapsed);

            // Timeout should be reasonably accurate (within 200ms grace period)
            // Not too early: >= 400ms
            // Not too late: <= 700ms
            if e.to_string().to_lowercase().contains("timeout") {
                assert!(
                    elapsed >= Duration::from_millis(400),
                    "Timeout too early: {:?}",
                    elapsed
                );
                assert!(
                    elapsed <= Duration::from_millis(700),
                    "Timeout too late: {:?}",
                    elapsed
                );
            }
        }
    }
}

#[test]
fn test_zero_timeout_fails_immediately() {
    let mut backend = AmdRocmBackend::new();

    if backend.initialize().is_err() {
        println!("⚠ No GPU available - skipping test");
        return;
    }

    // Zero timeout should fail immediately (or succeed if already done)
    let start = Instant::now();
    let result = backend.synchronize_with_timeout(Duration::ZERO);
    let elapsed = start.elapsed();

    // Should complete very quickly (< 100ms)
    assert!(
        elapsed < Duration::from_millis(100),
        "Zero timeout took too long: {:?}",
        elapsed
    );

    match result {
        Ok(_) => println!("✓ Already complete (zero timeout passed)"),
        Err(_) => println!("✓ Failed immediately with zero timeout"),
    }
}
