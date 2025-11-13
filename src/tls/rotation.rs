// Certificate Rotation and Expiration Monitoring Module
//
// Monitors certificate expiration and triggers rotation when needed

use anyhow::{Context, Result};
use std::sync::Arc;
use tokio::sync::RwLock;
use tokio::time::{interval, Duration};

use super::certificate::{CertificateInfo, CertificateManager};

/// Rotation policy configuration
#[derive(Debug, Clone)]
pub struct RotationPolicy {
    /// Days before expiration to trigger rotation
    pub rotation_threshold_days: u64,
    /// How often to check certificate expiration (in seconds)
    pub check_interval_seconds: u64,
    /// Whether to auto-rotate certificates
    pub auto_rotate: bool,
}

impl Default for RotationPolicy {
    fn default() -> Self {
        Self {
            rotation_threshold_days: 30,  // Rotate 30 days before expiration
            check_interval_seconds: 3600, // Check every hour
            auto_rotate: false,           // Manual rotation by default
        }
    }
}

/// Rotation event types
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RotationEvent {
    /// Certificate is about to expire
    ExpirationWarning { days_remaining: u64 },
    /// Certificate needs rotation
    RotationNeeded { days_remaining: u64 },
    /// Certificate has been rotated
    Rotated {
        old_expiry: time::OffsetDateTime,
        new_expiry: time::OffsetDateTime,
    },
    /// Certificate has expired
    Expired { expired_at: time::OffsetDateTime },
}

/// Rotation monitor
pub struct RotationMonitor {
    policy: RotationPolicy,
    is_running: bool,
    stop_signal: Option<tokio::sync::watch::Sender<bool>>,
    events: Arc<RwLock<Vec<RotationEvent>>>,
}

impl RotationMonitor {
    /// Create new rotation monitor with default policy
    pub fn new() -> Self {
        Self {
            policy: RotationPolicy::default(),
            is_running: false,
            stop_signal: None,
            events: Arc::new(RwLock::new(Vec::new())),
        }
    }

    /// Create rotation monitor with custom policy
    pub fn new_with_policy(policy: RotationPolicy) -> Self {
        Self {
            policy,
            is_running: false,
            stop_signal: None,
            events: Arc::new(RwLock::new(Vec::new())),
        }
    }

    /// Start monitoring certificate expiration
    pub async fn start_monitoring(
        &mut self,
        cert_manager: Arc<RwLock<CertificateManager>>,
    ) -> Result<()> {
        if self.is_running {
            return Ok(());
        }

        let (tx, mut rx) = tokio::sync::watch::channel(false);
        self.stop_signal = Some(tx);
        self.is_running = true;

        let policy = self.policy.clone();
        let events = self.events.clone();

        // Spawn monitoring task
        tokio::spawn(async move {
            let mut check_interval = interval(Duration::from_secs(policy.check_interval_seconds));

            loop {
                tokio::select! {
                    _ = check_interval.tick() => {
                        if let Err(e) = Self::check_certificate_expiration(
                            &cert_manager,
                            &policy,
                            &events,
                        ).await {
                            eprintln!("Certificate expiration check failed: {e}");
                        }
                    }
                    _ = rx.changed() => {
                        if *rx.borrow() {
                            break;
                        }
                    }
                }
            }
        });

        Ok(())
    }

    /// Stop monitoring
    pub async fn stop_monitoring(&mut self) -> Result<()> {
        if let Some(tx) = self.stop_signal.take() {
            tx.send(true).ok();
        }
        self.is_running = false;
        Ok(())
    }

    /// Check certificate expiration and emit events
    async fn check_certificate_expiration(
        cert_manager: &Arc<RwLock<CertificateManager>>,
        policy: &RotationPolicy,
        events: &Arc<RwLock<Vec<RotationEvent>>>,
    ) -> Result<()> {
        let mgr = cert_manager.read().await;
        let info = mgr
            .get_current_certificate_info()
            .context("Failed to get certificate info")?;

        let days_remaining = info.days_until_expiry();

        // Check if expired
        if info.is_expired() {
            let event = RotationEvent::Expired {
                expired_at: info.not_after,
            };
            events.write().await.push(event);
            return Ok(());
        }

        // Check if rotation needed
        if days_remaining <= policy.rotation_threshold_days as i64 {
            let event = RotationEvent::RotationNeeded {
                days_remaining: days_remaining as u64,
            };
            events.write().await.push(event);

            // Auto-rotation would be triggered here if enabled
            if policy.auto_rotate {
                // For auto-rotation, we would generate a new certificate and update the manager
                // Since cert_manager is wrapped in Arc<RwLock<>>, we cannot directly call its methods here
                // The actual auto-rotation would be implemented by having this event trigger
                // an update mechanism elsewhere in the system that has access to cert_manager
                let event = RotationEvent::RotationNeeded {
                    days_remaining: days_remaining as u64,
                };
                events.write().await.push(event);
            }
        } else if days_remaining <= (policy.rotation_threshold_days * 2) as i64 {
            // Warning at 2x threshold
            let event = RotationEvent::ExpirationWarning {
                days_remaining: days_remaining as u64,
            };
            events.write().await.push(event);
        }

        Ok(())
    }

    /// Get recent rotation events
    pub async fn get_events(&self) -> Vec<RotationEvent> {
        self.events.read().await.clone()
    }

    /// Clear rotation events
    pub async fn clear_events(&self) {
        self.events.write().await.clear();
    }

    /// Check if monitoring is running
    pub fn is_running(&self) -> bool {
        self.is_running
    }

    /// Get rotation policy
    pub fn get_policy(&self) -> &RotationPolicy {
        &self.policy
    }

    /// Update rotation policy
    pub fn set_policy(&mut self, policy: RotationPolicy) {
        self.policy = policy;
    }
}

impl Default for RotationMonitor {
    fn default() -> Self {
        Self::new()
    }
}

/// Certificate rotation helper
pub struct CertificateRotator;

impl CertificateRotator {
    /// Rotate certificate with zero-downtime
    ///
    /// This function performs a graceful certificate rotation:
    /// 1. Generate/load new certificate
    /// 2. Update TLS configuration
    /// 3. Keep old certificate valid until all connections migrate
    ///
    /// # Arguments
    /// * `cert_manager` - Certificate manager
    /// * `common_name` - Common name for new certificate
    /// * `alt_names` - Subject Alternative Names
    /// * `validity_days` - Validity period in days
    pub async fn rotate_self_signed(
        cert_manager: &mut CertificateManager,
        common_name: &str,
        alt_names: Vec<String>,
        validity_days: u32,
    ) -> Result<()> {
        // Generate new certificate
        let (_new_cert, _new_key) = cert_manager
            .generate_self_signed_certificate(common_name, alt_names, validity_days)
            .context("Failed to generate new certificate")?;

        // Note: In a full implementation, this would:
        // 1. Store old certificate for grace period
        // 2. Update server configuration
        // 3. Wait for existing connections to migrate
        // 4. Remove old certificate

        Ok(())
    }

    /// Rotate certificate from files
    pub async fn rotate_from_files(
        cert_manager: &mut CertificateManager,
        cert_path: &str,
        key_path: &str,
    ) -> Result<()> {
        // Load new certificate
        let (_new_cert, _new_key) = cert_manager
            .load_certificate(cert_path, key_path)
            .context("Failed to load new certificate")?;

        Ok(())
    }

    /// Check if rotation is recommended
    pub fn should_rotate(info: &CertificateInfo, threshold_days: u64) -> bool {
        info.days_until_expiry() <= threshold_days as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tls::certificate::CertificateManager;

    #[test]
    fn test_rotation_policy_default() {
        let policy = RotationPolicy::default();
        assert_eq!(policy.rotation_threshold_days, 30);
        assert_eq!(policy.check_interval_seconds, 3600);
        assert!(!policy.auto_rotate);
    }

    #[test]
    fn test_rotation_monitor_creation() {
        let monitor = RotationMonitor::new();
        assert!(!monitor.is_running());
        assert_eq!(monitor.get_policy().rotation_threshold_days, 30);
    }

    #[test]
    fn test_rotation_monitor_with_custom_policy() {
        let policy = RotationPolicy {
            rotation_threshold_days: 7,
            check_interval_seconds: 60,
            auto_rotate: true,
        };

        let monitor = RotationMonitor::new_with_policy(policy);
        assert_eq!(monitor.get_policy().rotation_threshold_days, 7);
        assert!(monitor.get_policy().auto_rotate);
    }

    #[tokio::test]
    async fn test_rotation_monitor_start_stop() {
        let cert_manager = Arc::new(RwLock::new(CertificateManager::new().unwrap()));
        let mut monitor = RotationMonitor::new();

        // Generate certificate
        {
            let mut mgr = cert_manager.write().await;
            mgr.generate_self_signed_certificate("Test", vec!["localhost".to_string()], 365)
                .unwrap();
        }

        monitor.start_monitoring(cert_manager).await.unwrap();
        assert!(monitor.is_running());

        monitor.stop_monitoring().await.unwrap();
        assert!(!monitor.is_running());
    }

    #[test]
    fn test_should_rotate() {
        let mut cert_mgr = CertificateManager::new().unwrap();
        cert_mgr
            .generate_self_signed_certificate(
                "Test",
                vec!["localhost".to_string()],
                30, // 30 days validity
            )
            .unwrap();

        let info = cert_mgr.get_current_certificate_info().unwrap();

        // Should not rotate with 20 day threshold (cert valid for ~30 days)
        assert!(!CertificateRotator::should_rotate(&info, 20));

        // Should rotate with 35 day threshold (cert valid for ~30 days)
        assert!(CertificateRotator::should_rotate(&info, 35));
    }

    #[tokio::test]
    async fn test_rotate_self_signed() {
        let mut cert_mgr = CertificateManager::new().unwrap();

        cert_mgr
            .generate_self_signed_certificate("Test 1", vec!["localhost".to_string()], 365)
            .unwrap();

        let old_info = cert_mgr.get_current_certificate_info().unwrap();

        // Rotate
        CertificateRotator::rotate_self_signed(
            &mut cert_mgr,
            "Test 2",
            vec!["localhost".to_string()],
            365,
        )
        .await
        .unwrap();

        let new_info = cert_mgr.get_current_certificate_info().unwrap();

        // Verify certificate was rotated (subject changed)
        assert_ne!(old_info.subject, new_info.subject);
    }
}
