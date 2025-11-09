// TLS Configuration Module
//
// Defines security policies, cipher suites, and protocol versions

use anyhow::Result;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ClientConfig, RootCertStore, ServerConfig};

/// TLS protocol version
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TlsVersion {
    /// TLS 1.2 (legacy support)
    Tls12,
    /// TLS 1.3 (recommended)
    Tls13,
}

/// Security policy level
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecurityPolicy {
    /// Maximum compatibility (TLS 1.2+, all safe cipher suites)
    Compatible,
    /// Modern security (TLS 1.2+, strong cipher suites only)
    Modern,
    /// Strict security (TLS 1.3 only, strongest cipher suites)
    Strict,
}

/// TLS configuration builder
pub struct TlsConfigBuilder {
    min_version: TlsVersion,
    security_policy: SecurityPolicy,
    require_client_auth: bool,
    client_ca_roots: Vec<CertificateDer<'static>>,
    alpn_protocols: Vec<Vec<u8>>,
}

impl TlsConfigBuilder {
    /// Create new TLS configuration builder with defaults
    pub fn new() -> Self {
        Self {
            min_version: TlsVersion::Tls12,
            security_policy: SecurityPolicy::Modern,
            require_client_auth: false,
            client_ca_roots: Vec::new(),
            alpn_protocols: vec![],
        }
    }

    /// Set minimum TLS protocol version
    pub fn min_version(mut self, version: TlsVersion) -> Self {
        self.min_version = version;
        self
    }

    /// Set security policy
    pub fn security_policy(mut self, policy: SecurityPolicy) -> Self {
        self.security_policy = policy;
        self
    }

    /// Require client authentication (mTLS)
    pub fn require_client_auth(mut self, require: bool) -> Self {
        self.require_client_auth = require;
        self
    }

    /// Add trusted CA certificate for client authentication
    pub fn add_client_ca_cert(mut self, cert: CertificateDer<'static>) -> Self {
        self.client_ca_roots.push(cert);
        self
    }

    /// Add ALPN protocol
    ///
    /// # Example
    /// ```
    /// builder.add_alpn_protocol("h2".as_bytes().to_vec());
    /// builder.add_alpn_protocol("http/1.1".as_bytes().to_vec());
    /// ```
    pub fn add_alpn_protocol(mut self, protocol: Vec<u8>) -> Self {
        self.alpn_protocols.push(protocol);
        self
    }

    /// Build server configuration
    pub fn build_server(
        self,
        certs: Vec<CertificateDer<'static>>,
        key: PrivateKeyDer<'static>,
    ) -> Result<ServerConfig> {
        // Create crypto provider (aws-lc-rs recommended)
        let provider = rustls::crypto::aws_lc_rs::default_provider();

        // Build server config based on client auth requirement
        let mut config = if self.require_client_auth {
            let mut root_store = RootCertStore::empty();
            for cert in self.client_ca_roots {
                root_store.add(cert)?;
            }

            // Build config with client auth
            ServerConfig::builder_with_provider(provider.into())
                .with_safe_default_protocol_versions()?
                .with_client_cert_verifier(
                    rustls::server::WebPkiClientVerifier::builder(root_store.into()).build()?,
                )
                .with_single_cert(certs, key)?
        } else {
            // Build config without client auth
            ServerConfig::builder_with_provider(provider.into())
                .with_safe_default_protocol_versions()?
                .with_no_client_auth()
                .with_single_cert(certs, key)?
        };

        // Configure ALPN
        if !self.alpn_protocols.is_empty() {
            config.alpn_protocols = self.alpn_protocols;
        }

        Ok(config)
    }

    /// Build client configuration
    pub fn build_client(
        self,
        root_certs: Option<Vec<CertificateDer<'static>>>,
    ) -> Result<ClientConfig> {
        // Create crypto provider
        let provider = rustls::crypto::aws_lc_rs::default_provider();

        // Create root certificate store
        let mut root_store = RootCertStore::empty();

        if let Some(certs) = root_certs {
            // Use provided certificates
            for cert in certs {
                root_store.add(cert)?;
            }
        } else {
            // Use system root certificates
            let native_certs = rustls_native_certs::load_native_certs();
            for cert in native_certs.certs {
                root_store.add(cert)?;
            }
            // Log errors but don't fail if some certs couldn't be loaded
            if !native_certs.errors.is_empty() {
                eprintln!(
                    "Warning: {} errors loading native certificates",
                    native_certs.errors.len()
                );
            }
        }

        // Build client config
        let mut config = ClientConfig::builder_with_provider(provider.into())
            .with_safe_default_protocol_versions()?
            .with_root_certificates(root_store)
            .with_no_client_auth();

        // Configure ALPN
        if !self.alpn_protocols.is_empty() {
            config.alpn_protocols = self.alpn_protocols;
        }

        Ok(config)
    }

    /// Build client configuration with client certificate (mTLS)
    pub fn build_client_with_auth(
        self,
        root_certs: Option<Vec<CertificateDer<'static>>>,
        client_certs: Vec<CertificateDer<'static>>,
        client_key: PrivateKeyDer<'static>,
    ) -> Result<ClientConfig> {
        // Create crypto provider
        let provider = rustls::crypto::aws_lc_rs::default_provider();

        // Create root certificate store
        let mut root_store = RootCertStore::empty();

        if let Some(certs) = root_certs {
            for cert in certs {
                root_store.add(cert)?;
            }
        } else {
            let native_certs = rustls_native_certs::load_native_certs();
            for cert in native_certs.certs {
                root_store.add(cert)?;
            }
            // Log errors but don't fail if some certs couldn't be loaded
            if !native_certs.errors.is_empty() {
                eprintln!(
                    "Warning: {} errors loading native certificates",
                    native_certs.errors.len()
                );
            }
        }

        // Build client config with client certificate
        let mut config = ClientConfig::builder_with_provider(provider.into())
            .with_safe_default_protocol_versions()?
            .with_root_certificates(root_store)
            .with_client_auth_cert(client_certs, client_key)?;

        // Configure ALPN
        if !self.alpn_protocols.is_empty() {
            config.alpn_protocols = self.alpn_protocols;
        }

        Ok(config)
    }
}

impl Default for TlsConfigBuilder {
    fn default() -> Self {
        Self::new()
    }
}

/// Get recommended cipher suites for security policy
pub fn get_cipher_suites_for_policy(policy: SecurityPolicy) -> Vec<&'static str> {
    match policy {
        SecurityPolicy::Compatible => vec![
            // TLS 1.3
            "TLS13_AES_256_GCM_SHA384",
            "TLS13_AES_128_GCM_SHA256",
            "TLS13_CHACHA20_POLY1305_SHA256",
            // TLS 1.2
            "TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384",
            "TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256",
            "TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384",
            "TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256",
        ],
        SecurityPolicy::Modern => vec![
            // TLS 1.3 only modern ciphers
            "TLS13_AES_256_GCM_SHA384",
            "TLS13_CHACHA20_POLY1305_SHA256",
            // TLS 1.2 strong ciphers
            "TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384",
            "TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384",
        ],
        SecurityPolicy::Strict => vec![
            // TLS 1.3 only, strongest ciphers
            "TLS13_AES_256_GCM_SHA384",
            "TLS13_CHACHA20_POLY1305_SHA256",
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tls::certificate::CertificateManager;

    #[test]
    fn test_config_builder_default() {
        let builder = TlsConfigBuilder::new();
        assert_eq!(builder.min_version, TlsVersion::Tls12);
        assert_eq!(builder.security_policy, SecurityPolicy::Modern);
        assert!(!builder.require_client_auth);
    }

    #[test]
    fn test_config_builder_customization() {
        let builder = TlsConfigBuilder::new()
            .min_version(TlsVersion::Tls13)
            .security_policy(SecurityPolicy::Strict)
            .require_client_auth(true)
            .add_alpn_protocol(b"h2".to_vec());

        assert_eq!(builder.min_version, TlsVersion::Tls13);
        assert_eq!(builder.security_policy, SecurityPolicy::Strict);
        assert!(builder.require_client_auth);
        assert_eq!(builder.alpn_protocols.len(), 1);
    }

    #[test]
    fn test_build_server_config() {
        let mut cert_mgr = CertificateManager::new().unwrap();
        let (certs, key) = cert_mgr
            .generate_self_signed_certificate("Test", vec!["localhost".to_string()], 365)
            .unwrap();

        let config = TlsConfigBuilder::new().build_server(certs, key).unwrap();

        assert!(config.alpn_protocols.is_empty());
    }

    #[test]
    fn test_build_client_config() {
        let config = TlsConfigBuilder::new().build_client(None).unwrap();

        assert!(config.alpn_protocols.is_empty());
    }

    #[test]
    fn test_cipher_suites() {
        let compatible = get_cipher_suites_for_policy(SecurityPolicy::Compatible);
        let modern = get_cipher_suites_for_policy(SecurityPolicy::Modern);
        let strict = get_cipher_suites_for_policy(SecurityPolicy::Strict);

        assert!(compatible.len() > modern.len());
        assert!(modern.len() > strict.len());
        assert_eq!(strict.len(), 2); // TLS 1.3 only
    }
}
