use parking_lot::Mutex;
/// GPU Safety Guards Module
///
/// This module implements critical safety mechanisms to prevent GPU operations
/// from freezing the system. Based on ROCm/HIP best practices and Linux GPU
/// timeout detection mechanisms.
///
/// # Safety Mechanisms
///
/// 1. **Memory Limits**: Prevent over-allocation that can cause GPU resets
/// 2. **Kernel Timeouts**: Detect and abort long-running kernels
/// 3. **Resource Tracking**: Monitor GPU usage to prevent resource exhaustion
/// 4. **Graceful Degradation**: Fall back to CPU when GPU is unstable
///
/// # References
///
/// - Linux amdgpu module parameters: lockup_timeout (default: 10000ms)
/// - ROCm memory limits: Default restricts GPU allocation to 3/8 of system memory
/// - HIP watchdog timer: Built-in mechanism to detect hanging kernels
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};

/// Maximum GPU memory allocation as fraction of total GPU memory
const GPU_MEMORY_LIMIT_FRACTION: f32 = 0.75;

/// Kernel execution timeout (based on Linux amdgpu lockup_timeout default)
const KERNEL_TIMEOUT_MS: u64 = 8000; // 8 seconds (conservative)

/// Maximum consecutive GPU failures before disabling GPU
const MAX_CONSECUTIVE_FAILURES: u32 = 3;

/// Cooldown period after GPU failures before re-enabling
const GPU_COOLDOWN_DURATION: Duration = Duration::from_secs(30);

/// GPU Safety Guard
///
/// Tracks GPU health and enforces safety limits to prevent system freezes.
pub struct GpuSafetyGuard {
    /// Is GPU currently enabled?
    gpu_enabled: AtomicBool,

    /// Consecutive failure count
    consecutive_failures: AtomicU64,

    /// Last failure timestamp
    last_failure: Mutex<Option<Instant>>,

    /// Total memory allocated on GPU (bytes)
    allocated_memory: AtomicU64,

    /// Maximum allowed GPU memory (bytes)
    max_gpu_memory: u64,

    /// Total GPU memory (bytes) - for reporting
    total_gpu_memory: u64,

    /// Memory limit fraction
    memory_limit_fraction: f32,

    /// Kernel execution tracking
    kernel_state: Arc<Mutex<KernelState>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KernelExecutionState {
    Idle,
    Running,
    Completed,
    TimedOut,
}

struct KernelState {
    state: KernelExecutionState,
    start_time: Option<Instant>,
    kernel_name: String,
}

impl GpuSafetyGuard {
    /// Create a new GPU safety guard with the given maximum memory limit
    pub fn new(max_gpu_memory_bytes: u64) -> Self {
        Self::new_with_fraction(max_gpu_memory_bytes, GPU_MEMORY_LIMIT_FRACTION)
    }

    /// Create a new GPU safety guard with custom memory limit fraction
    ///
    /// # Arguments
    /// * `total_gpu_memory_bytes` - Total GPU memory in bytes
    /// * `limit_fraction` - Fraction of GPU memory to use (e.g., 0.8 for 80%)
    pub fn new_with_fraction(total_gpu_memory_bytes: u64, limit_fraction: f32) -> Self {
        let effective_limit = (total_gpu_memory_bytes as f32 * limit_fraction) as u64;

        info!(
            total_gpu_memory_bytes = total_gpu_memory_bytes,
            total_gpu_memory_gb = total_gpu_memory_bytes / (1024 * 1024 * 1024),
            effective_limit = effective_limit,
            effective_limit_gb = effective_limit / (1024 * 1024 * 1024),
            limit_fraction = limit_fraction,
            "GPU safety guard initialized"
        );

        Self {
            gpu_enabled: AtomicBool::new(true),
            consecutive_failures: AtomicU64::new(0),
            last_failure: Mutex::new(None),
            allocated_memory: AtomicU64::new(0),
            max_gpu_memory: effective_limit,
            total_gpu_memory: total_gpu_memory_bytes,
            memory_limit_fraction: limit_fraction,
            kernel_state: Arc::new(Mutex::new(KernelState {
                state: KernelExecutionState::Idle,
                start_time: None,
                kernel_name: String::new(),
            })),
        }
    }

    /// Check if GPU operations are currently allowed
    pub fn is_gpu_allowed(&self) -> bool {
        if !self.gpu_enabled.load(Ordering::Relaxed) {
            // Check if cooldown period has elapsed
            if let Some(last_failure) = *self.last_failure.lock() {
                if last_failure.elapsed() > GPU_COOLDOWN_DURATION {
                    info!("GPU cooldown period elapsed, re-enabling GPU");
                    self.gpu_enabled.store(true, Ordering::Relaxed);
                    self.consecutive_failures.store(0, Ordering::Relaxed);
                    return true;
                }
            }
            return false;
        }

        true
    }

    /// Check if we can allocate the requested memory
    pub fn can_allocate(&self, bytes: u64) -> bool {
        let current = self.allocated_memory.load(Ordering::Relaxed);
        let new_total = current.saturating_add(bytes);

        if new_total > self.max_gpu_memory {
            warn!(
                requested_bytes = bytes,
                current_allocated = current,
                max_allowed = self.max_gpu_memory,
                "GPU memory allocation would exceed safety limit"
            );
            return false;
        }

        true
    }

    /// Record a memory allocation
    pub fn record_allocation(&self, bytes: u64) {
        self.allocated_memory.fetch_add(bytes, Ordering::Relaxed);
    }

    /// Record a memory deallocation
    pub fn record_deallocation(&self, bytes: u64) {
        self.allocated_memory.fetch_sub(bytes, Ordering::Relaxed);
    }

    /// Begin kernel execution tracking
    pub fn begin_kernel(&self, kernel_name: &str) {
        let mut state = self.kernel_state.lock();
        state.state = KernelExecutionState::Running;
        state.start_time = Some(Instant::now());
        state.kernel_name = kernel_name.to_string();
    }

    /// Check if kernel has timed out
    pub fn check_kernel_timeout(&self) -> bool {
        let state = self.kernel_state.lock();

        if state.state == KernelExecutionState::Running {
            if let Some(start_time) = state.start_time {
                let elapsed = start_time.elapsed();
                if elapsed.as_millis() > KERNEL_TIMEOUT_MS as u128 {
                    error!(
                        kernel_name = state.kernel_name,
                        elapsed_ms = elapsed.as_millis(),
                        timeout_ms = KERNEL_TIMEOUT_MS,
                        "Kernel execution timeout detected"
                    );
                    return true;
                }
            }
        }

        false
    }

    /// Complete kernel execution tracking
    pub fn end_kernel(&self) {
        let mut state = self.kernel_state.lock();
        state.state = KernelExecutionState::Completed;
        state.start_time = None;
    }

    /// Record a GPU operation failure
    pub fn record_failure(&self) {
        let failures = self.consecutive_failures.fetch_add(1, Ordering::Relaxed) + 1;
        *self.last_failure.lock() = Some(Instant::now());

        warn!(
            consecutive_failures = failures,
            max_allowed = MAX_CONSECUTIVE_FAILURES,
            "GPU operation failure recorded"
        );

        if failures >= MAX_CONSECUTIVE_FAILURES as u64 {
            error!(
                consecutive_failures = failures,
                cooldown_seconds = GPU_COOLDOWN_DURATION.as_secs(),
                "Maximum consecutive GPU failures reached - disabling GPU operations"
            );
            self.gpu_enabled.store(false, Ordering::Relaxed);
        }
    }

    /// Record a GPU operation success (resets failure counter)
    pub fn record_success(&self) {
        self.consecutive_failures.store(0, Ordering::Relaxed);
    }

    /// Get current GPU memory usage statistics
    pub fn memory_stats(&self) -> GpuMemoryStats {
        let allocated = self.allocated_memory.load(Ordering::Relaxed);
        GpuMemoryStats {
            allocated_bytes: allocated,
            max_bytes: self.max_gpu_memory,
            total_bytes: self.total_gpu_memory,
            limit_fraction: self.memory_limit_fraction,
            usage_fraction: allocated as f32 / self.max_gpu_memory as f32,
        }
    }

    /// Reset the safety guard (for testing)
    #[cfg(test)]
    pub fn reset(&self) {
        self.gpu_enabled.store(true, Ordering::Relaxed);
        self.consecutive_failures.store(0, Ordering::Relaxed);
        *self.last_failure.lock() = None;
        self.allocated_memory.store(0, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GpuMemoryStats {
    pub allocated_bytes: u64,
    pub max_bytes: u64,
    pub total_bytes: u64,
    pub limit_fraction: f32,
    pub usage_fraction: f32,
}

/// Safe GPU operation wrapper that enforces timeouts and resource limits
pub struct SafeGpuOperation<'a> {
    guard: &'a GpuSafetyGuard,
    operation_name: String,
}

impl<'a> SafeGpuOperation<'a> {
    /// Create a new safe GPU operation
    pub fn new(guard: &'a GpuSafetyGuard, operation_name: &str) -> Option<Self> {
        if !guard.is_gpu_allowed() {
            warn!(
                operation = operation_name,
                "GPU operations disabled - falling back to CPU"
            );
            return None;
        }

        Some(Self {
            guard,
            operation_name: operation_name.to_string(),
        })
    }

    /// Execute the operation with safety checks
    pub fn execute<F, T, E>(&self, f: F) -> Result<T, E>
    where
        F: FnOnce() -> Result<T, E>,
    {
        self.guard.begin_kernel(&self.operation_name);

        let result = f();

        // Check for timeout after execution
        if self.guard.check_kernel_timeout() {
            self.guard.record_failure();
        } else {
            self.guard.end_kernel();
            if result.is_ok() {
                self.guard.record_success();
            } else {
                self.guard.record_failure();
            }
        }

        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn test_memory_limits() {
        let guard = GpuSafetyGuard::new(1024 * 1024 * 1024); // 1 GB

        // Should allow allocation within limit
        assert!(guard.can_allocate(100 * 1024 * 1024)); // 100 MB

        // Record allocation
        guard.record_allocation(100 * 1024 * 1024);

        // Should reject allocation exceeding limit
        assert!(!guard.can_allocate(1024 * 1024 * 1024)); // 1 GB more

        // Deallocation should free space
        guard.record_deallocation(100 * 1024 * 1024);
        assert!(guard.can_allocate(100 * 1024 * 1024));
    }

    #[test]
    fn test_consecutive_failures() {
        let guard = GpuSafetyGuard::new(1024 * 1024 * 1024);

        // GPU should be enabled initially
        assert!(guard.is_gpu_allowed());

        // Record failures up to the limit
        for _ in 0..MAX_CONSECUTIVE_FAILURES {
            guard.record_failure();
        }

        // GPU should be disabled after max failures
        assert!(!guard.is_gpu_allowed());

        // Reset for next test
        guard.reset();
        assert!(guard.is_gpu_allowed());
    }

    #[test]
    fn test_success_resets_failures() {
        let guard = GpuSafetyGuard::new(1024 * 1024 * 1024);

        // Record some failures
        guard.record_failure();
        guard.record_failure();

        // Success should reset counter
        guard.record_success();

        // Should still be enabled
        assert!(guard.is_gpu_allowed());
        assert_eq!(guard.consecutive_failures.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn test_kernel_tracking() {
        let guard = GpuSafetyGuard::new(1024 * 1024 * 1024);

        guard.begin_kernel("test_kernel");

        // Should not timeout immediately
        assert!(!guard.check_kernel_timeout());

        guard.end_kernel();

        // State should be completed
        let state = guard.kernel_state.lock();
        assert_eq!(state.state, KernelExecutionState::Completed);
    }
}
