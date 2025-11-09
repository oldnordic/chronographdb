// TLS/SSL Module
//
// Provides production-grade TLS encryption for client connections with:
// - Certificate management (generation, loading, rotation)
// - TLS 1.2 and 1.3 support with modern cipher suites
// - Mutual TLS (mTLS) for client certificate validation
// - Certificate expiration monitoring and auto-renewal
// - Integration with tokio async runtime
//
// Architecture:
// - certificate.rs: X.509 certificate generation and management
// - server.rs: TLS server configuration and acceptor
// - client.rs: TLS client configuration and connector
// - rotation.rs: Certificate rotation and expiration monitoring
// - config.rs: TLS configuration with security policies

pub mod certificate;
pub mod client;
pub mod config;
pub mod rotation;
pub mod server;

use anyhow::{Context, Result};
use std::sync::Arc;
use tokio::sync::RwLock;

/// TLS Manager - Main entry point for TLS operations
pub struct TlsManager {
    cert_manager: Arc<RwLock<certificate::CertificateManager>>,
    server_config: Arc<RwLock<Option<server::TlsServerConfig>>>,
    client_config: Arc<RwLock<Option<client::TlsClientConfig>>>,
    rotation_monitor: Arc<RwLock<rotation::RotationMonitor>>,
}

impl TlsManager {
    /// Create new TLS manager with default configuration
    pub fn new() -> Result<Self> {
        Ok(Self {
            cert_manager: Arc::new(RwLock::new(certificate::CertificateManager::new()?)),
            server_config: Arc::new(RwLock::new(None)),
            client_config: Arc::new(RwLock::new(None)),
            rotation_monitor: Arc::new(RwLock::new(rotation::RotationMonitor::new())),
        })
    }

    /// Initialize TLS server with certificate and key
    pub async fn init_server(
        &self,
        cert_path: Option<&str>,
        key_path: Option<&str>,
        require_client_auth: bool,
    ) -> Result<()> {
        let mut cert_mgr = self.cert_manager.write().await;

        // Load or generate certificates
        let (cert, key) = if let (Some(cert_path), Some(key_path)) = (cert_path, key_path) {
            cert_mgr
                .load_certificate(cert_path, key_path)
                .context("Failed to load certificate and key")?
        } else {
            // Generate self-signed certificate for development
            cert_mgr
                .generate_self_signed_certificate(
                    "GeoGraphDB Server",
                    vec!["localhost".to_string(), "127.0.0.1".to_string()],
                    365, // Valid for 1 year
                )
                .context("Failed to generate self-signed certificate")?
        };

        // Create server config
        let server_cfg = server::TlsServerConfig::new(cert, key, require_client_auth)?;

        *self.server_config.write().await = Some(server_cfg);

        // Start rotation monitor
        let mut monitor = self.rotation_monitor.write().await;
        monitor.start_monitoring(self.cert_manager.clone()).await?;

        Ok(())
    }

    /// Initialize TLS client with optional client certificates
    pub async fn init_client(
        &self,
        client_cert_path: Option<&str>,
        client_key_path: Option<&str>,
        ca_cert_path: Option<&str>,
    ) -> Result<()> {
        let mut cert_mgr = self.cert_manager.write().await;

        let client_cfg =
            if let (Some(cert_path), Some(key_path)) = (client_cert_path, client_key_path) {
                // Load client certificate for mTLS
                let (cert, key) = cert_mgr.load_certificate(cert_path, key_path)?;
                client::TlsClientConfig::new_with_client_auth(cert, key, ca_cert_path)?
            } else {
                // Client without certificate (server-only authentication)
                client::TlsClientConfig::new(ca_cert_path)?
            };

        *self.client_config.write().await = Some(client_cfg);

        Ok(())
    }

    /// Get TLS server acceptor for accepting encrypted connections
    pub async fn get_server_acceptor(&self) -> Result<tokio_rustls::TlsAcceptor> {
        let config = self.server_config.read().await;
        match config.as_ref() {
            Some(cfg) => Ok(cfg.get_acceptor()),
            None => anyhow::bail!("TLS server not initialized. Call init_server() first."),
        }
    }

    /// Get TLS client connector for establishing encrypted connections
    pub async fn get_client_connector(&self) -> Result<tokio_rustls::TlsConnector> {
        let config = self.client_config.read().await;
        match config.as_ref() {
            Some(cfg) => Ok(cfg.get_connector()),
            None => anyhow::bail!("TLS client not initialized. Call init_client() first."),
        }
    }

    /// Reload certificates (for rotation)
    pub async fn reload_certificates(&self, cert_path: &str, key_path: &str) -> Result<()> {
        let mut cert_mgr = self.cert_manager.write().await;
        let (cert, key) = cert_mgr.load_certificate(cert_path, key_path)?;

        // Update server config with new certificates
        let mut server_cfg = self.server_config.write().await;
        if let Some(cfg) = server_cfg.as_mut() {
            cfg.reload_certificates(cert, key)?;
        }

        Ok(())
    }

    /// Get certificate expiration information
    pub async fn get_certificate_info(&self) -> Result<certificate::CertificateInfo> {
        let cert_mgr = self.cert_manager.read().await;
        cert_mgr.get_current_certificate_info()
    }

    /// Check if certificate needs rotation (within threshold)
    pub async fn needs_rotation(&self, days_threshold: u64) -> Result<bool> {
        let info = self.get_certificate_info().await?;
        Ok(info.days_until_expiry() < days_threshold as i64)
    }

    /// Stop rotation monitoring
    pub async fn stop_monitoring(&self) -> Result<()> {
        let mut monitor = self.rotation_monitor.write().await;
        monitor.stop_monitoring().await
    }
}

impl Default for TlsManager {
    fn default() -> Self {
        Self::new().expect("Failed to create TLS manager")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_tls_manager_creation() {
        let manager = TlsManager::new().unwrap();
        assert!(manager.server_config.read().await.is_none());
        assert!(manager.client_config.read().await.is_none());
    }

    #[tokio::test]
    async fn test_init_server_with_self_signed_cert() {
        let manager = TlsManager::new().unwrap();

        // Initialize server with self-signed certificate
        manager.init_server(None, None, false).await.unwrap();

        // Verify server config was created
        assert!(manager.server_config.read().await.is_some());

        // Verify we can get an acceptor
        let acceptor = manager.get_server_acceptor().await.unwrap();
        assert!(std::mem::size_of_val(&acceptor) > 0);
    }

    #[tokio::test]
    async fn test_certificate_info() {
        let manager = TlsManager::new().unwrap();
        manager.init_server(None, None, false).await.unwrap();

        let info = manager.get_certificate_info().await.unwrap();
        assert!(info.days_until_expiry() > 0);
        assert!(info.days_until_expiry() <= 365);
    }

    #[tokio::test]
    async fn test_needs_rotation() {
        let manager = TlsManager::new().unwrap();
        manager.init_server(None, None, false).await.unwrap();

        // Should not need rotation with 30 day threshold (cert valid for 365 days)
        assert!(!manager.needs_rotation(30).await.unwrap());

        // Should need rotation with 400 day threshold
        assert!(manager.needs_rotation(400).await.unwrap());
    }
}
