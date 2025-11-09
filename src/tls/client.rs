// TLS Client Configuration Module
//
// Handles TLS client setup, connector creation, and connection establishment

use anyhow::{Context, Result};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use rustls::ClientConfig;
use std::fs;
use std::sync::Arc;
use tokio_rustls::TlsConnector;

use super::config::{SecurityPolicy, TlsConfigBuilder};

/// TLS client configuration wrapper
pub struct TlsClientConfig {
    config: Arc<ClientConfig>,
    connector: TlsConnector,
}

impl TlsClientConfig {
    /// Create new TLS client configuration (server authentication only)
    ///
    /// # Arguments
    /// * `ca_cert_path` - Optional path to CA certificate for server validation
    pub fn new(ca_cert_path: Option<&str>) -> Result<Self> {
        let root_certs = if let Some(path) = ca_cert_path {
            Some(Self::load_ca_certificates(path)?)
        } else {
            None
        };

        let config = TlsConfigBuilder::new()
            .security_policy(SecurityPolicy::Modern)
            .build_client(root_certs)
            .context("Failed to build TLS client configuration")?;

        let config_arc = Arc::new(config);
        let connector = TlsConnector::from(config_arc.clone());

        Ok(Self {
            config: config_arc,
            connector,
        })
    }

    /// Create TLS client with client certificate authentication (mTLS)
    ///
    /// # Arguments
    /// * `client_cert` - Client certificate chain
    /// * `client_key` - Client private key
    /// * `ca_cert_path` - Optional path to CA certificate for server validation
    pub fn new_with_client_auth(
        client_cert: Vec<CertificateDer<'static>>,
        client_key: PrivateKeyDer<'static>,
        ca_cert_path: Option<&str>,
    ) -> Result<Self> {
        let root_certs = if let Some(path) = ca_cert_path {
            Some(Self::load_ca_certificates(path)?)
        } else {
            None
        };

        let config = TlsConfigBuilder::new()
            .security_policy(SecurityPolicy::Modern)
            .build_client_with_auth(root_certs, client_cert, client_key)
            .context("Failed to build TLS client configuration with mTLS")?;

        let config_arc = Arc::new(config);
        let connector = TlsConnector::from(config_arc.clone());

        Ok(Self {
            config: config_arc,
            connector,
        })
    }

    /// Create TLS client with custom builder
    pub fn new_with_builder(builder: TlsConfigBuilder, ca_cert_path: Option<&str>) -> Result<Self> {
        let root_certs = if let Some(path) = ca_cert_path {
            Some(Self::load_ca_certificates(path)?)
        } else {
            None
        };

        let config = builder
            .build_client(root_certs)
            .context("Failed to build TLS client configuration")?;

        let config_arc = Arc::new(config);
        let connector = TlsConnector::from(config_arc.clone());

        Ok(Self {
            config: config_arc,
            connector,
        })
    }

    /// Load CA certificates from PEM file
    fn load_ca_certificates(path: &str) -> Result<Vec<CertificateDer<'static>>> {
        let pem =
            fs::read_to_string(path).context(format!("Failed to read CA certificate: {}", path))?;

        let certs = rustls_pemfile::certs(&mut pem.as_bytes())
            .collect::<Result<Vec<_>, _>>()
            .context("Failed to parse CA certificate PEM")?;

        if certs.is_empty() {
            anyhow::bail!("No CA certificates found in file: {}", path);
        }

        Ok(certs)
    }

    /// Get TLS connector for establishing connections
    pub fn get_connector(&self) -> TlsConnector {
        self.connector.clone()
    }

    /// Connect to a TLS server
    ///
    /// # Arguments
    /// * `addr` - Server address (e.g., "example.com:443")
    pub async fn connect(
        &self,
        addr: &str,
    ) -> Result<tokio_rustls::client::TlsStream<tokio::net::TcpStream>> {
        // Parse server name from address
        let host = addr
            .split(':')
            .next()
            .ok_or_else(|| anyhow::anyhow!("Invalid address format"))?;

        let server_name = ServerName::try_from(host.to_string()).context("Invalid server name")?;

        // Connect TCP
        let stream = tokio::net::TcpStream::connect(addr)
            .await
            .context(format!("Failed to connect to {}", addr))?;

        // Perform TLS handshake
        let tls_stream = self
            .connector
            .connect(server_name, stream)
            .await
            .context("TLS handshake failed")?;

        Ok(tls_stream)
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

/// TLS client builder for convenient configuration
pub struct TlsClientBuilder {
    security_policy: SecurityPolicy,
    ca_cert_path: Option<String>,
    client_cert: Option<Vec<CertificateDer<'static>>>,
    client_key: Option<PrivateKeyDer<'static>>,
    alpn_protocols: Vec<Vec<u8>>,
}

impl TlsClientBuilder {
    /// Create new TLS client builder
    pub fn new() -> Self {
        Self {
            security_policy: SecurityPolicy::Modern,
            ca_cert_path: None,
            client_cert: None,
            client_key: None,
            alpn_protocols: Vec::new(),
        }
    }

    /// Set security policy
    pub fn with_security_policy(mut self, policy: SecurityPolicy) -> Self {
        self.security_policy = policy;
        self
    }

    /// Set CA certificate path for server validation
    pub fn with_ca_cert(mut self, path: impl Into<String>) -> Self {
        self.ca_cert_path = Some(path.into());
        self
    }

    /// Set client certificate for mTLS
    pub fn with_client_cert(
        mut self,
        cert: Vec<CertificateDer<'static>>,
        key: PrivateKeyDer<'static>,
    ) -> Self {
        self.client_cert = Some(cert);
        self.client_key = Some(key);
        self
    }

    /// Add ALPN protocol
    pub fn with_alpn(mut self, protocol: &[u8]) -> Self {
        self.alpn_protocols.push(protocol.to_vec());
        self
    }

    /// Build TLS client configuration
    pub fn build(self) -> Result<TlsClientConfig> {
        let mut builder = TlsConfigBuilder::new().security_policy(self.security_policy);

        // Add ALPN protocols
        for protocol in self.alpn_protocols {
            builder = builder.add_alpn_protocol(protocol);
        }

        if let (Some(cert), Some(key)) = (self.client_cert, self.client_key) {
            // Build with client auth
            let root_certs = if let Some(path) = &self.ca_cert_path {
                Some(TlsClientConfig::load_ca_certificates(path)?)
            } else {
                None
            };

            let config = builder.build_client_with_auth(root_certs, cert, key)?;
            let config_arc = Arc::new(config);
            let connector = TlsConnector::from(config_arc.clone());

            Ok(TlsClientConfig {
                config: config_arc,
                connector,
            })
        } else {
            // Build without client auth
            TlsClientConfig::new_with_builder(builder, self.ca_cert_path.as_deref())
        }
    }
}

impl Default for TlsClientBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tls::certificate::CertificateManager;

    #[test]
    fn test_tls_client_config_creation() {
        let client_cfg = TlsClientConfig::new(None).unwrap();
        let _connector = client_cfg.get_connector();
    }

    #[test]
    fn test_tls_client_config_with_mtls() {
        let mut cert_mgr = CertificateManager::new().unwrap();
        let (certs, key) = cert_mgr
            .generate_self_signed_certificate("Test Client", vec!["localhost".to_string()], 365)
            .unwrap();

        let client_cfg = TlsClientConfig::new_with_client_auth(certs, key, None).unwrap();
        let _connector = client_cfg.get_connector();
    }

    #[test]
    fn test_tls_client_builder() {
        let client_cfg = TlsClientBuilder::new()
            .with_security_policy(SecurityPolicy::Strict)
            .with_alpn(b"h2")
            .build()
            .unwrap();

        let protocols = client_cfg.get_alpn_protocols();
        assert_eq!(protocols.len(), 1);
        assert_eq!(protocols[0], "h2");
    }

    #[test]
    fn test_tls_client_builder_with_mtls() {
        let mut cert_mgr = CertificateManager::new().unwrap();
        let (certs, key) = cert_mgr
            .generate_self_signed_certificate("Test Client", vec!["localhost".to_string()], 365)
            .unwrap();

        let client_cfg = TlsClientBuilder::new()
            .with_client_cert(certs, key)
            .build()
            .unwrap();

        let _connector = client_cfg.get_connector();
    }
}
