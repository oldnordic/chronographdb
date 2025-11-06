// Key Derivation Function (KDF) Module
//
// Implements HKDF (HMAC-based Key Derivation Function) for deriving
// cryptographic keys from master key material with domain separation.
//
// Use cases:
// - Derive separate keys for different subsystems from single master key
// - Create database-specific encryption keys
// - Generate keys for different data types with domain separation

use anyhow::{Result, Context};
use hkdf::Hkdf;
use sha2::Sha256;

/// HKDF-SHA256 key derivation
pub struct KeyDerivation {
    master_key: Vec<u8>,
}

impl KeyDerivation {
    /// Create new key derivation from master key
    pub fn new(master_key: Vec<u8>) -> Self {
        Self { master_key }
    }

    /// Derive key with context information
    ///
    /// # Arguments
    /// * `info` - Context/domain information (e.g., "database-nodes", "database-edges")
    /// * `output_len` - Desired key length in bytes
    ///
    /// # Security
    /// - Uses HKDF-SHA256 for cryptographically secure derivation
    /// - Different `info` values produce independent keys
    /// - Salt is optional but recommended (None uses all-zeros)
    pub fn derive_key(&self, info: &[u8], output_len: usize) -> Result<Vec<u8>> {
        self.derive_key_with_salt(None, info, output_len)
    }

    /// Derive key with custom salt
    ///
    /// # Arguments
    /// * `salt` - Optional salt (use application-specific constant)
    /// * `info` - Context/domain information
    /// * `output_len` - Desired key length in bytes
    pub fn derive_key_with_salt(
        &self,
        salt: Option<&[u8]>,
        info: &[u8],
        output_len: usize,
    ) -> Result<Vec<u8>> {
        // HKDF extract step
        let hk = Hkdf::<Sha256>::new(salt, &self.master_key);

        // HKDF expand step
        let mut output = vec![0u8; output_len];
        hk.expand(info, &mut output)
            .map_err(|e| anyhow::anyhow!("HKDF expansion failed: {:?}", e))?;

        Ok(output)
    }

    /// Derive multiple keys at once with different contexts
    ///
    /// More efficient than calling derive_key multiple times.
    pub fn derive_multiple_keys(
        &self,
        derivations: Vec<(&[u8], usize)>,
    ) -> Result<Vec<Vec<u8>>> {
        derivations
            .into_iter()
            .map(|(info, len)| self.derive_key(info, len))
            .collect()
    }
}

/// Pre-defined domain separators for common use cases
pub mod domains {
    /// Domain separator for node encryption
    pub const NODES: &[u8] = b"geographdb-nodes-v1";

    /// Domain separator for edge encryption
    pub const EDGES: &[u8] = b"geographdb-edges-v1";

    /// Domain separator for property encryption
    pub const PROPERTIES: &[u8] = b"geographdb-properties-v1";

    /// Domain separator for metadata encryption
    pub const METADATA: &[u8] = b"geographdb-metadata-v1";

    /// Domain separator for index encryption
    pub const INDICES: &[u8] = b"geographdb-indices-v1";

    /// Domain separator for WAL encryption
    pub const WAL: &[u8] = b"geographdb-wal-v1";

    /// Domain separator for checkpoint encryption
    pub const CHECKPOINT: &[u8] = b"geographdb-checkpoint-v1";

    /// Domain separator for backup encryption
    pub const BACKUP: &[u8] = b"geographdb-backup-v1";
}

/// Application-specific salt for GeoGraphDB
///
/// This is a constant salt used across all key derivations for consistency.
/// In production, consider making this configurable per-deployment.
pub const GEOGRAPHDB_SALT: &[u8] = b"GeoGraphDB-2025-HKDF-Salt-v1";

/// Convenience function to derive key for specific domain
///
/// # Example
/// ```
/// let master_key = vec![0x42u8; 32];
/// let node_key = derive_domain_key(&master_key, domains::NODES, 32)?;
/// let edge_key = derive_domain_key(&master_key, domains::EDGES, 32)?;
/// ```
pub fn derive_domain_key(
    master_key: &[u8],
    domain: &[u8],
    output_len: usize,
) -> Result<Vec<u8>> {
    let kdf = KeyDerivation::new(master_key.to_vec());
    kdf.derive_key_with_salt(Some(GEOGRAPHDB_SALT), domain, output_len)
}

/// Derive versioned key (includes version number in domain)
///
/// Useful for supporting multiple encryption schemes simultaneously.
pub fn derive_versioned_key(
    master_key: &[u8],
    domain: &[u8],
    version: u32,
    output_len: usize,
) -> Result<Vec<u8>> {
    let mut versioned_domain = domain.to_vec();
    versioned_domain.extend_from_slice(b"-version-");
    versioned_domain.extend_from_slice(version.to_string().as_bytes());

    derive_domain_key(master_key, &versioned_domain, output_len)
}

/// Hierarchical key derivation for multi-level isolation
///
/// Derives a sub-key from master, then derives final key from sub-key.
/// Useful for tenant isolation or per-database keys.
///
/// # Example
/// ```
/// // Derive per-tenant keys
/// let tenant_a_key = derive_hierarchical_key(
///     &master_key,
///     b"tenant-a",
///     domains::NODES,
///     32,
/// )?;
/// ```
pub fn derive_hierarchical_key(
    master_key: &[u8],
    intermediate_context: &[u8],
    final_context: &[u8],
    output_len: usize,
) -> Result<Vec<u8>> {
    // First level: derive intermediate key
    let intermediate_key = derive_domain_key(master_key, intermediate_context, 32)?;

    // Second level: derive final key from intermediate
    derive_domain_key(&intermediate_key, final_context, output_len)
}

/// Key derivation with additional entropy source
///
/// Combines master key with additional entropy (e.g., timestamp, nonce).
/// Useful for generating session-specific keys.
pub fn derive_key_with_entropy(
    master_key: &[u8],
    entropy: &[u8],
    domain: &[u8],
    output_len: usize,
) -> Result<Vec<u8>> {
    // Combine master key with entropy
    let mut combined = master_key.to_vec();
    combined.extend_from_slice(entropy);

    let kdf = KeyDerivation::new(combined);
    kdf.derive_key_with_salt(Some(GEOGRAPHDB_SALT), domain, output_len)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn generate_test_master_key() -> Vec<u8> {
        vec![0x42u8; 32]
    }

    #[test]
    fn test_key_derivation_basic() {
        let master_key = generate_test_master_key();
        let kdf = KeyDerivation::new(master_key);

        let derived = kdf.derive_key(b"test-context", 32).unwrap();
        assert_eq!(derived.len(), 32);
    }

    #[test]
    fn test_key_derivation_different_lengths() {
        let master_key = generate_test_master_key();
        let kdf = KeyDerivation::new(master_key);

        let key_16 = kdf.derive_key(b"context", 16).unwrap();
        let key_32 = kdf.derive_key(b"context", 32).unwrap();
        let key_64 = kdf.derive_key(b"context", 64).unwrap();

        assert_eq!(key_16.len(), 16);
        assert_eq!(key_32.len(), 32);
        assert_eq!(key_64.len(), 64);
    }

    #[test]
    fn test_key_derivation_deterministic() {
        let master_key = generate_test_master_key();
        let kdf = KeyDerivation::new(master_key);

        let key1 = kdf.derive_key(b"context", 32).unwrap();
        let key2 = kdf.derive_key(b"context", 32).unwrap();

        // Same inputs should produce same output
        assert_eq!(key1, key2);
    }

    #[test]
    fn test_key_derivation_different_contexts() {
        let master_key = generate_test_master_key();
        let kdf = KeyDerivation::new(master_key);

        let key_nodes = kdf.derive_key(domains::NODES, 32).unwrap();
        let key_edges = kdf.derive_key(domains::EDGES, 32).unwrap();

        // Different contexts should produce different keys
        assert_ne!(key_nodes, key_edges);
    }

    #[test]
    fn test_key_derivation_with_salt() {
        let master_key = generate_test_master_key();
        let kdf = KeyDerivation::new(master_key);

        let key_no_salt = kdf.derive_key(b"context", 32).unwrap();
        let key_with_salt = kdf.derive_key_with_salt(Some(b"salt"), b"context", 32).unwrap();

        // Different salts should produce different keys
        assert_ne!(key_no_salt, key_with_salt);
    }

    #[test]
    fn test_derive_multiple_keys() {
        let master_key = generate_test_master_key();
        let kdf = KeyDerivation::new(master_key);

        let derivations = vec![
            (domains::NODES, 32),
            (domains::EDGES, 32),
            (domains::PROPERTIES, 32),
        ];

        let keys = kdf.derive_multiple_keys(derivations).unwrap();

        assert_eq!(keys.len(), 3);
        assert_eq!(keys[0].len(), 32);
        assert_eq!(keys[1].len(), 32);
        assert_eq!(keys[2].len(), 32);

        // All keys should be different
        assert_ne!(keys[0], keys[1]);
        assert_ne!(keys[1], keys[2]);
        assert_ne!(keys[0], keys[2]);
    }

    #[test]
    fn test_derive_domain_key() {
        let master_key = generate_test_master_key();

        let key_nodes = derive_domain_key(&master_key, domains::NODES, 32).unwrap();
        let key_edges = derive_domain_key(&master_key, domains::EDGES, 32).unwrap();

        assert_eq!(key_nodes.len(), 32);
        assert_eq!(key_edges.len(), 32);
        assert_ne!(key_nodes, key_edges);
    }

    #[test]
    fn test_derive_versioned_key() {
        let master_key = generate_test_master_key();

        let key_v1 = derive_versioned_key(&master_key, domains::NODES, 1, 32).unwrap();
        let key_v2 = derive_versioned_key(&master_key, domains::NODES, 2, 32).unwrap();

        // Different versions should produce different keys
        assert_ne!(key_v1, key_v2);
    }

    #[test]
    fn test_derive_hierarchical_key() {
        let master_key = generate_test_master_key();

        let tenant_a = derive_hierarchical_key(
            &master_key,
            b"tenant-a",
            domains::NODES,
            32,
        ).unwrap();

        let tenant_b = derive_hierarchical_key(
            &master_key,
            b"tenant-b",
            domains::NODES,
            32,
        ).unwrap();

        // Different tenants should have different keys
        assert_ne!(tenant_a, tenant_b);
    }

    #[test]
    fn test_derive_key_with_entropy() {
        let master_key = generate_test_master_key();
        let entropy1 = b"entropy-source-1";
        let entropy2 = b"entropy-source-2";

        let key1 = derive_key_with_entropy(&master_key, entropy1, domains::NODES, 32).unwrap();
        let key2 = derive_key_with_entropy(&master_key, entropy2, domains::NODES, 32).unwrap();

        // Different entropy should produce different keys
        assert_ne!(key1, key2);
    }

    #[test]
    fn test_domain_separators_uniqueness() {
        let master_key = generate_test_master_key();

        let keys = vec![
            derive_domain_key(&master_key, domains::NODES, 32).unwrap(),
            derive_domain_key(&master_key, domains::EDGES, 32).unwrap(),
            derive_domain_key(&master_key, domains::PROPERTIES, 32).unwrap(),
            derive_domain_key(&master_key, domains::METADATA, 32).unwrap(),
            derive_domain_key(&master_key, domains::INDICES, 32).unwrap(),
            derive_domain_key(&master_key, domains::WAL, 32).unwrap(),
            derive_domain_key(&master_key, domains::CHECKPOINT, 32).unwrap(),
            derive_domain_key(&master_key, domains::BACKUP, 32).unwrap(),
        ];

        // All domain keys should be unique
        for i in 0..keys.len() {
            for j in (i + 1)..keys.len() {
                assert_ne!(keys[i], keys[j], "Keys {} and {} are not unique", i, j);
            }
        }
    }

    #[test]
    fn test_hkdf_maximum_output_length() {
        let master_key = generate_test_master_key();
        let kdf = KeyDerivation::new(master_key);

        // HKDF-SHA256 can produce up to 255 * 32 = 8160 bytes
        let large_key = kdf.derive_key(b"large", 1024).unwrap();
        assert_eq!(large_key.len(), 1024);
    }

    #[test]
    fn test_kdf_with_different_master_keys() {
        let master_key1 = vec![0x11u8; 32];
        let master_key2 = vec![0x22u8; 32];

        let key1 = derive_domain_key(&master_key1, domains::NODES, 32).unwrap();
        let key2 = derive_domain_key(&master_key2, domains::NODES, 32).unwrap();

        // Different master keys should produce different derived keys
        assert_ne!(key1, key2);
    }

    #[test]
    fn test_hierarchical_independence() {
        let master_key = generate_test_master_key();

        // Direct derivation
        let direct = derive_domain_key(&master_key, domains::NODES, 32).unwrap();

        // Hierarchical derivation through intermediate
        let hierarchical = derive_hierarchical_key(
            &master_key,
            b"intermediate",
            domains::NODES,
            32,
        ).unwrap();

        // Should be different even with same final context
        assert_ne!(direct, hierarchical);
    }

    #[test]
    fn test_kdf_empty_context() {
        let master_key = generate_test_master_key();
        let kdf = KeyDerivation::new(master_key);

        // Empty context should still work
        let key = kdf.derive_key(b"", 32).unwrap();
        assert_eq!(key.len(), 32);
    }

    #[test]
    fn test_kdf_consistency_across_instances() {
        let master_key = generate_test_master_key();

        let kdf1 = KeyDerivation::new(master_key.clone());
        let kdf2 = KeyDerivation::new(master_key);

        let key1 = kdf1.derive_key(b"context", 32).unwrap();
        let key2 = kdf2.derive_key(b"context", 32).unwrap();

        // Different KDF instances with same master key should produce same results
        assert_eq!(key1, key2);
    }
}
