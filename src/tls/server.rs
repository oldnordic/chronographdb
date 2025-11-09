// TLS Server Configuration Module
//
// Handles TLS server setup, acceptor creation, and connection handling

use anyhow::{Context, Result};
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::ServerConfig;
use std::sync::Arc;
use tokio_rustls::TlsAcceptor;

use super::config::{SecurityPolicy, TlsConfigBuilder};

/// TLS server configuration wrapper
pub struct TlsServerConfig {
    config: Arc<ServerConfig>,
    acceptor: TlsAcceptor,
}

impl TlsServerConfig {
    /// Create new TLS server configuration
    ///
    /// # Arguments
    /// * `certs` - Server certificate chain
    /// * `key` - Server private key
    /// * `require_client_auth` - Whether to require client certificates (mTLS)
    pub fn new(
        certs: Vec<CertificateDer<'static>>,
        key: PrivateKeyDer<'static>,
        require_client_auth: bool,
    ) -> Result<Self> {
        let config = TlsConfigBuilder::new()
            .security_policy(SecurityPolicy::Modern)
            .require_client_auth(require_client_auth)
            .build_server(certs, key)
            .context("Failed to build TLS server configuration")?;

        let config_arc = Arc::new(config);
        let acceptor = TlsAcceptor::from(config_arc.clone());

        Ok(Self {
            config: config_arc,
            acceptor,
        })
    }

    /// Create TLS server with custom configuration builder
    pub fn new_with_builder(
        builder: TlsConfigBuilder,
        certs: Vec<CertificateDer<'static>>,
        key: PrivateKeyDer<'static>,
    ) -> Result<Self> {
        let config = builder
            .build_server(certs, key)
            .context("Failed to build TLS server configuration")?;

        let config_arc = Arc::new(config);
        let acceptor = TlsAcceptor::from(config_arc.clone());

        Ok(Self {
            config: config_arc,
            acceptor,
        })
    }

    /// Get TLS acceptor for accepting connections
    pub fn get_acceptor(&self) -> TlsAcceptor {
        self.acceptor.clone()
    }

    /// Reload certificates (for certificate rotation)
    pub fn reload_certificates(
        &mut self,
        certs: Vec<CertificateDer<'static>>,
        key: PrivateKeyDer<'static>,
    ) -> Result<()> {
        // Create new config with updated certificates
        let new_config = TlsConfigBuilder::new()
            .security_policy(SecurityPolicy::Modern)
            .build_server(certs, key)
            .context("Failed to rebuild TLS configuration with new certificates")?;

        // Update config and acceptor
        self.config = Arc::new(new_config);
        self.acceptor = TlsAcceptor::from(self.config.clone());

        Ok(())
    }

    /// Get supported ALPN protocols
    pub fn get_alpn_protocols(&self) -> Vec<String> {
        self.config
            .alpn_protocols
            .iter()
            .map(|p| String::from_utf8_lossy(p).to_string())
            .collect()
    }
}

/// TLS server listener wrapper
///
/// Wraps a TCP listener and handles TLS accept operations
pub struct TlsListener {
    inner: tokio::net::TcpListener,
    acceptor: TlsAcceptor,
}

impl TlsListener {
    /// Create new TLS listener
    pub fn new(listener: tokio::net::TcpListener, acceptor: TlsAcceptor) -> Self {
        Self {
            inner: listener,
            acceptor,
        }
    }

    /// Accept a TLS connection
    ///
    /// Returns the TLS stream and peer address
    pub async fn accept(
        &self,
    ) -> Result<(
        tokio_rustls::server::TlsStream<tokio::net::TcpStream>,
        std::net::SocketAddr,
    )> {
        // Accept TCP connection
        let (stream, addr) = self
            .inner
            .accept()
            .await
            .context("Failed to accept TCP connection")?;

        // Perform TLS handshake
        let tls_stream = self
            .acceptor
            .accept(stream)
            .await
            .context("TLS handshake failed")?;

        Ok((tls_stream, addr))
    }

    /// Get local address
    pub fn local_addr(&self) -> Result<std::net::SocketAddr> {
        self.inner
            .local_addr()
            .context("Failed to get local address")
    }
}

/// TLS server builder
pub struct TlsServerBuilder {
    bind_addr: String,
    config_builder: TlsConfigBuilder,
    certs: Option<Vec<CertificateDer<'static>>>,
    key: Option<PrivateKeyDer<'static>>,
}

impl TlsServerBuilder {
    /// Create new TLS server builder
    pub fn new(bind_addr: impl Into<String>) -> Self {
        Self {
            bind_addr: bind_addr.into(),
            config_builder: TlsConfigBuilder::new(),
            certs: None,
            key: None,
        }
    }

    /// Set certificates and private key
    pub fn with_certificates(
        mut self,
        certs: Vec<CertificateDer<'static>>,
        key: PrivateKeyDer<'static>,
    ) -> Self {
        self.certs = Some(certs);
        self.key = Some(key);
        self
    }

    /// Set security policy
    pub fn with_security_policy(mut self, policy: SecurityPolicy) -> Self {
        self.config_builder = self.config_builder.security_policy(policy);
        self
    }

    /// Require client authentication
    pub fn with_client_auth(mut self) -> Self {
        self.config_builder = self.config_builder.require_client_auth(true);
        self
    }

    /// Add ALPN protocol
    pub fn with_alpn(mut self, protocol: &[u8]) -> Self {
        self.config_builder = self.config_builder.add_alpn_protocol(protocol.to_vec());
        self
    }

    /// Build and start TLS listener
    pub async fn build(self) -> Result<TlsListener> {
        let certs = self
            .certs
            .ok_or_else(|| anyhow::anyhow!("Certificates not provided"))?;
        let key = self
            .key
            .ok_or_else(|| anyhow::anyhow!("Private key not provided"))?;

        let server_config = TlsServerConfig::new_with_builder(self.config_builder, certs, key)?;

        let listener = tokio::net::TcpListener::bind(&self.bind_addr)
            .await
            .context(format!("Failed to bind to address: {}", self.bind_addr))?;

        Ok(TlsListener::new(listener, server_config.get_acceptor()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tls::certificate::CertificateManager;

    #[test]
    fn test_tls_server_config_creation() {
        let mut cert_mgr = CertificateManager::new().unwrap();
        let (certs, key) = cert_mgr
            .generate_self_signed_certificate("Test Server", vec!["localhost".to_string()], 365)
            .unwrap();

        let server_cfg = TlsServerConfig::new(certs, key, false).unwrap();
        let _acceptor = server_cfg.get_acceptor();
    }

    #[test]
    fn test_tls_server_config_with_client_auth() {
        let mut cert_mgr = CertificateManager::new().unwrap();

        // Generate server certificate
        let (server_certs, server_key) = cert_mgr
            .generate_self_signed_certificate("Test Server", vec!["localhost".to_string()], 365)
            .unwrap();

        // Generate CA certificate for client auth
        let (ca_cert, _ca_key) = cert_mgr.generate_ca_certificate("Test CA", 365).unwrap();
        let ca_cert_der = rustls::pki_types::CertificateDer::from(ca_cert.der().to_vec());

        // Build server config with client auth using builder
        let builder = crate::tls::config::TlsConfigBuilder::new()
            .require_client_auth(true)
            .add_client_ca_cert(ca_cert_der);

        let server_cfg =
            TlsServerConfig::new_with_builder(builder, server_certs, server_key).unwrap();
        let _acceptor = server_cfg.get_acceptor();
    }

    #[test]
    fn test_certificate_reload() {
        let mut cert_mgr = CertificateManager::new().unwrap();
        let (certs1, key1) = cert_mgr
            .generate_self_signed_certificate("Test Server 1", vec!["localhost".to_string()], 365)
            .unwrap();

        let mut server_cfg = TlsServerConfig::new(certs1, key1, false).unwrap();

        // Generate new certificate
        let (certs2, key2) = cert_mgr
            .generate_self_signed_certificate("Test Server 2", vec!["localhost".to_string()], 365)
            .unwrap();

        // Reload certificates
        server_cfg.reload_certificates(certs2, key2).unwrap();
    }

    #[tokio::test]
    async fn test_tls_server_builder() {
        let mut cert_mgr = CertificateManager::new().unwrap();
        let (certs, key) = cert_mgr
            .generate_self_signed_certificate("Test Server", vec!["localhost".to_string()], 365)
            .unwrap();

        // Use a random available port
        let listener = TlsServerBuilder::new("127.0.0.1:0")
            .with_certificates(certs, key)
            .with_security_policy(SecurityPolicy::Modern)
            .build()
            .await
            .unwrap();

        let addr = listener.local_addr().unwrap();
        assert!(addr.port() > 0);
    }
}
