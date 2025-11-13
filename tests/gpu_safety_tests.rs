/// GPU Safety Tests
///
/// Tests for GPU safety mechanisms that prevent system freezes
use geographdb_prototype::acceleration::gpu_safety::{GpuSafetyGuard, SafeGpuOperation};

#[test]
fn test_safety_guard_prevents_over_allocation() {
    // Create guard with 100 MB limit
    let guard = GpuSafetyGuard::new(100 * 1024 * 1024);

    // Should allow small allocation
    assert!(
        guard.can_allocate(10 * 1024 * 1024),
        "Should allow 10 MB allocation"
    );

    // Record the allocation
    guard.record_allocation(10 * 1024 * 1024);

    // Should still have space
    assert!(
        guard.can_allocate(50 * 1024 * 1024),
        "Should allow 50 MB allocation"
    );

    // Should reject allocation that exceeds limit (considering 75% limit fraction)
    assert!(
        !guard.can_allocate(100 * 1024 * 1024),
        "Should reject 100 MB allocation when already at 10MB"
    );
}

#[test]
fn test_safety_guard_failure_tracking() {
    let guard = GpuSafetyGuard::new(1024 * 1024 * 1024);

    // Initially should be enabled
    assert!(guard.is_gpu_allowed(), "GPU should be enabled initially");

    // Record failures
    guard.record_failure();
    assert!(
        guard.is_gpu_allowed(),
        "GPU should still be enabled after 1 failure"
    );

    guard.record_failure();
    assert!(
        guard.is_gpu_allowed(),
        "GPU should still be enabled after 2 failures"
    );

    guard.record_failure();
    // After 3 failures, GPU should be disabled
    assert!(
        !guard.is_gpu_allowed(),
        "GPU should be disabled after 3 failures"
    );
}

#[test]
fn test_safety_guard_success_resets_failures() {
    let guard = GpuSafetyGuard::new(1024 * 1024 * 1024);

    // Record some failures
    guard.record_failure();
    guard.record_failure();

    // Success should reset
    guard.record_success();

    // Should still be enabled
    assert!(
        guard.is_gpu_allowed(),
        "GPU should be enabled after success"
    );

    // Should be able to record more failures before hitting limit
    guard.record_failure();
    guard.record_failure();
    assert!(guard.is_gpu_allowed(), "GPU should still be enabled");
}

#[test]
fn test_safe_gpu_operation_wrapper() {
    let guard = GpuSafetyGuard::new(1024 * 1024 * 1024);

    // Create safe operation
    let op = SafeGpuOperation::new(&guard, "test_operation");
    assert!(op.is_some(), "Should be able to create safe operation");

    // Execute a successful operation
    let op = op.unwrap();
    let result: Result<i32, &str> = op.execute(|| Ok(42));
    assert_eq!(result.unwrap(), 42, "Operation should succeed");

    // Verify success was recorded
    assert!(
        guard.is_gpu_allowed(),
        "GPU should still be enabled after successful operation"
    );
}

#[test]
fn test_safe_gpu_operation_disabled() {
    let guard = GpuSafetyGuard::new(1024 * 1024 * 1024);

    // Disable GPU by recording max failures
    guard.record_failure();
    guard.record_failure();
    guard.record_failure();

    // Should not be able to create safe operation
    let op = SafeGpuOperation::new(&guard, "test_operation");
    assert!(
        op.is_none(),
        "Should not be able to create operation when GPU is disabled"
    );
}

#[test]
fn test_memory_stats() {
    let guard = GpuSafetyGuard::new(1024 * 1024 * 1024); // 1 GB

    let stats = guard.memory_stats();
    assert_eq!(stats.allocated_bytes, 0, "Initially no memory allocated");

    guard.record_allocation(100 * 1024 * 1024); // 100 MB
    let stats = guard.memory_stats();
    assert_eq!(
        stats.allocated_bytes,
        100 * 1024 * 1024,
        "Should track allocation"
    );

    // Usage fraction should be 100MB / (1GB * 0.75) ≈ 0.133
    assert!(
        stats.usage_fraction > 0.13 && stats.usage_fraction < 0.14,
        "Usage fraction should be around 0.133, got {}",
        stats.usage_fraction
    );

    guard.record_deallocation(100 * 1024 * 1024);
    let stats = guard.memory_stats();
    assert_eq!(stats.allocated_bytes, 0, "Should track deallocation");
}
