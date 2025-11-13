// Encrypted Storage Operations Module
//
// Provides high-level encrypted storage operations integrating:
// - Key management with rotation
// - Encryption/decryption with AES-256-GCM
// - Envelope encryption for large data
// - Key derivation for domain separation
//
// Use this module for storing encrypted data with automatic key versioning.

use anyhow::{Context, Result};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

use super::cipher::AesGcmCipher;
use super::envelope::{decrypt_with_envelope, encrypt_with_envelope, EncryptedEnvelope};
use super::kdf::{self, KeyDerivation};
use super::key_manager::KeyManager;

/// Domain-specific encrypted storage
///
/// Provides encrypted storage for a specific domain (e.g., nodes, edges)
/// with automatic key derivation from master key.
pub struct DomainStorage {
    domain: Vec<u8>,
    key_manager: Arc<RwLock<KeyManager>>,
    derived_keys: Arc<RwLock<HashMap<u32, Vec<u8>>>>,
}

impl DomainStorage {
    /// Create new domain storage
    ///
    /// # Arguments
    /// * `domain` - Domain separator (e.g., kdf::domains::NODES)
    /// * `key_manager` - Shared key manager
    pub fn new(domain: &[u8], key_manager: Arc<RwLock<KeyManager>>) -> Self {
        Self {
            domain: domain.to_vec(),
            key_manager,
            derived_keys: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Get derived key for specific master key version
    async fn get_derived_key(&self, master_key_version: u32) -> Result<Vec<u8>> {
        // Check cache first
        {
            let cache = self.derived_keys.read().await;
            if let Some(key) = cache.get(&master_key_version) {
                return Ok(key.clone());
            }
        }

        // Derive key from master
        let km = self.key_manager.read().await;
        let master_key = km.get_key_by_version(master_key_version)?;

        let derived = kdf::derive_domain_key(master_key, &self.domain, 32)
            .context("Failed to derive domain key")?;

        // Cache for future use
        {
            let mut cache = self.derived_keys.write().await;
            cache.insert(master_key_version, derived.clone());
        }

        Ok(derived)
    }

    /// Encrypt data for this domain
    pub async fn encrypt(&self, plaintext: &[u8]) -> Result<(Vec<u8>, u32)> {
        let km = self.key_manager.read().await;
        let version = km.get_current_version();
        drop(km);

        let key = self.get_derived_key(version).await?;
        let cipher = AesGcmCipher::new(key)?;
        let ciphertext = cipher.encrypt(plaintext)?;

        Ok((ciphertext, version))
    }

    /// Decrypt data for this domain
    pub async fn decrypt(&self, ciphertext: &[u8], key_version: u32) -> Result<Vec<u8>> {
        let key = self.get_derived_key(key_version).await?;
        let cipher = AesGcmCipher::new(key)?;
        cipher.decrypt(ciphertext)
    }

    /// Encrypt large data with envelope encryption
    pub async fn encrypt_large(&self, plaintext: &[u8]) -> Result<EncryptedEnvelope> {
        let km = self.key_manager.read().await;
        let version = km.get_current_version();
        drop(km);

        let key = self.get_derived_key(version).await?;
        encrypt_with_envelope(plaintext, &key, version)
    }

    /// Decrypt large data from envelope
    pub async fn decrypt_large(&self, envelope: &EncryptedEnvelope) -> Result<Vec<u8>> {
        let key = self.get_derived_key(envelope.key_version).await?;
        decrypt_with_envelope(envelope, &key)
    }

    /// Clear derived key cache (call after key rotation)
    pub async fn clear_key_cache(&self) {
        let mut cache = self.derived_keys.write().await;
        cache.clear();
    }
}

/// Multi-domain encrypted storage manager
///
/// Manages encrypted storage across multiple domains with shared key manager.
pub struct EncryptedStorageManager {
    key_manager: Arc<RwLock<KeyManager>>,
    domains: Arc<RwLock<HashMap<String, DomainStorage>>>,
}

impl EncryptedStorageManager {
    /// Create new encrypted storage manager
    pub fn new(key_manager: KeyManager) -> Self {
        Self {
            key_manager: Arc::new(RwLock::new(key_manager)),
            domains: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Get or create domain storage
    pub async fn get_domain(&self, domain_name: &str) -> Result<DomainStorage> {
        // Check if domain already exists
        {
            let domains = self.domains.read().await;
            if let Some(storage) = domains.get(domain_name) {
                return Ok(DomainStorage {
                    domain: storage.domain.clone(),
                    key_manager: storage.key_manager.clone(),
                    derived_keys: storage.derived_keys.clone(),
                });
            }
        }

        // Create new domain storage
        let domain_bytes = match domain_name {
            "nodes" => kdf::domains::NODES,
            "edges" => kdf::domains::EDGES,
            "properties" => kdf::domains::PROPERTIES,
            "metadata" => kdf::domains::METADATA,
            "indices" => kdf::domains::INDICES,
            "wal" => kdf::domains::WAL,
            "checkpoint" => kdf::domains::CHECKPOINT,
            "backup" => kdf::domains::BACKUP,
            _ => domain_name.as_bytes(),
        };

        let storage = DomainStorage::new(domain_bytes, self.key_manager.clone());

        // Cache domain storage
        {
            let mut domains = self.domains.write().await;
            domains.insert(
                domain_name.to_string(),
                DomainStorage {
                    domain: storage.domain.clone(),
                    key_manager: storage.key_manager.clone(),
                    derived_keys: storage.derived_keys.clone(),
                },
            );
        }

        Ok(storage)
    }

    /// Rotate master key
    ///
    /// After rotation, all domain storages can still decrypt old data
    /// and will automatically use new key for new encryptions.
    pub async fn rotate_key(&self) -> Result<u32> {
        let mut km = self.key_manager.write().await;
        let new_version = km.rotate_key()?;

        // Clear all domain key caches
        let domains = self.domains.read().await;
        for storage in domains.values() {
            storage.clear_key_cache().await;
        }

        Ok(new_version)
    }

    /// Get current key version
    pub async fn get_current_version(&self) -> u32 {
        let km = self.key_manager.read().await;
        km.get_current_version()
    }

    /// Export current master key (for backup)
    pub async fn export_master_key(&self) -> Result<Vec<u8>> {
        let km = self.key_manager.read().await;
        let version = km.get_current_version();
        km.export_key(version)
    }

    /// Get all available key versions
    pub async fn get_versions(&self) -> Vec<u32> {
        let km = self.key_manager.read().await;
        km.get_versions()
    }
}

/// Encrypted block storage
///
/// Stores fixed-size encrypted blocks with automatic padding.
pub struct EncryptedBlockStorage {
    domain: DomainStorage,
    block_size: usize,
}

impl EncryptedBlockStorage {
    /// Create new encrypted block storage
    ///
    /// # Arguments
    /// * `domain` - Domain storage to use
    /// * `block_size` - Fixed block size (data will be padded to this size)
    pub fn new(domain: DomainStorage, block_size: usize) -> Self {
        Self { domain, block_size }
    }

    /// Encrypt block with padding
    pub async fn encrypt_block(&self, data: &[u8]) -> Result<(Vec<u8>, u32)> {
        if data.len() > self.block_size {
            anyhow::bail!(
                "Data size {} exceeds block size {}",
                data.len(),
                self.block_size
            );
        }

        // Pad to block size
        let mut padded = data.to_vec();
        padded.resize(self.block_size, 0);

        self.domain.encrypt(&padded).await
    }

    /// Decrypt block and remove padding
    pub async fn decrypt_block(&self, ciphertext: &[u8], key_version: u32) -> Result<Vec<u8>> {
        let padded = self.domain.decrypt(ciphertext, key_version).await?;

        // Remove padding (find last non-zero byte)
        let unpadded_len = padded
            .iter()
            .rposition(|&b| b != 0)
            .map(|pos| pos + 1)
            .unwrap_or(0);

        Ok(padded[..unpadded_len].to_vec())
    }
}

/// Encrypted key-value store
///
/// Simple encrypted key-value storage with in-memory index.
/// Type alias for index entry: (encrypted_key, domain_id)
type IndexEntry = (Vec<u8>, u32);

pub struct EncryptedKvStore {
    domain: DomainStorage,
    index: Arc<RwLock<HashMap<String, IndexEntry>>>,
}

impl EncryptedKvStore {
    /// Create new encrypted key-value store
    pub fn new(domain: DomainStorage) -> Self {
        Self {
            domain,
            index: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Put encrypted value
    pub async fn put(&self, key: &str, value: &[u8]) -> Result<()> {
        let (ciphertext, version) = self.domain.encrypt(value).await?;

        let mut index = self.index.write().await;
        index.insert(key.to_string(), (ciphertext, version));

        Ok(())
    }

    /// Get decrypted value
    pub async fn get(&self, key: &str) -> Result<Option<Vec<u8>>> {
        let index = self.index.read().await;

        if let Some((ciphertext, version)) = index.get(key) {
            let plaintext = self.domain.decrypt(ciphertext, *version).await?;
            Ok(Some(plaintext))
        } else {
            Ok(None)
        }
    }

    /// Delete value
    pub async fn delete(&self, key: &str) -> Option<()> {
        let mut index = self.index.write().await;
        index.remove(key).map(|_| ())
    }

    /// List all keys
    pub async fn keys(&self) -> Vec<String> {
        let index = self.index.read().await;
        index.keys().cloned().collect()
    }

    /// Count entries
    pub async fn len(&self) -> usize {
        let index = self.index.read().await;
        index.len()
    }

    /// Check if empty
    pub async fn is_empty(&self) -> bool {
        let index = self.index.read().await;
        index.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_domain_storage() {
        let key_manager = KeyManager::new().unwrap();
        let km_arc = Arc::new(RwLock::new(key_manager));

        let storage = DomainStorage::new(kdf::domains::NODES, km_arc);

        let plaintext = b"Test data for domain storage";
        let (ciphertext, version) = storage.encrypt(plaintext).await.unwrap();

        assert_eq!(version, 1);
        assert_ne!(&ciphertext[..], plaintext);

        let decrypted = storage.decrypt(&ciphertext, version).await.unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[tokio::test]
    async fn test_domain_storage_large_data() {
        let key_manager = KeyManager::new().unwrap();
        let km_arc = Arc::new(RwLock::new(key_manager));

        let storage = DomainStorage::new(kdf::domains::EDGES, km_arc);

        let plaintext = vec![0x42u8; 1_000_000]; // 1MB
        let envelope = storage.encrypt_large(&plaintext).await.unwrap();

        assert_eq!(envelope.key_version, 1);

        let decrypted = storage.decrypt_large(&envelope).await.unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[tokio::test]
    async fn test_encrypted_storage_manager() {
        let key_manager = KeyManager::new().unwrap();
        let manager = EncryptedStorageManager::new(key_manager);

        let nodes = manager.get_domain("nodes").await.unwrap();
        let edges = manager.get_domain("edges").await.unwrap();

        let plaintext = b"Multi-domain test";

        let (ct_nodes, v1) = nodes.encrypt(plaintext).await.unwrap();
        let (ct_edges, v2) = edges.encrypt(plaintext).await.unwrap();

        assert_eq!(v1, v2); // Same key version
        assert_ne!(ct_nodes, ct_edges); // Different ciphertexts (different derived keys)

        let dec_nodes = nodes.decrypt(&ct_nodes, v1).await.unwrap();
        let dec_edges = edges.decrypt(&ct_edges, v2).await.unwrap();

        assert_eq!(dec_nodes, plaintext);
        assert_eq!(dec_edges, plaintext);
    }

    #[tokio::test]
    async fn test_key_rotation_with_storage() {
        let key_manager = KeyManager::new().unwrap();
        let manager = EncryptedStorageManager::new(key_manager);

        let storage = manager.get_domain("nodes").await.unwrap();

        // Encrypt with version 1
        let plaintext = b"Data before rotation";
        let (ct_v1, version_v1) = storage.encrypt(plaintext).await.unwrap();
        assert_eq!(version_v1, 1);

        // Rotate key
        let new_version = manager.rotate_key().await.unwrap();
        assert_eq!(new_version, 2);

        // New encryptions use version 2
        let (ct_v2, version_v2) = storage.encrypt(plaintext).await.unwrap();
        assert_eq!(version_v2, 2);

        // Old data still decryptable
        let dec_v1 = storage.decrypt(&ct_v1, version_v1).await.unwrap();
        assert_eq!(dec_v1, plaintext);

        // New data decryptable
        let dec_v2 = storage.decrypt(&ct_v2, version_v2).await.unwrap();
        assert_eq!(dec_v2, plaintext);
    }

    #[tokio::test]
    async fn test_encrypted_block_storage() {
        let key_manager = KeyManager::new().unwrap();
        let km_arc = Arc::new(RwLock::new(key_manager));
        let domain = DomainStorage::new(kdf::domains::NODES, km_arc);

        let block_storage = EncryptedBlockStorage::new(domain, 1024);

        let data = b"Block data";
        let (ciphertext, version) = block_storage.encrypt_block(data).await.unwrap();

        let decrypted = block_storage
            .decrypt_block(&ciphertext, version)
            .await
            .unwrap();
        assert_eq!(decrypted, data);
    }

    #[tokio::test]
    async fn test_encrypted_block_too_large() {
        let key_manager = KeyManager::new().unwrap();
        let km_arc = Arc::new(RwLock::new(key_manager));
        let domain = DomainStorage::new(kdf::domains::NODES, km_arc);

        let block_storage = EncryptedBlockStorage::new(domain, 100);

        let large_data = vec![0x42u8; 200]; // Larger than block size
        let result = block_storage.encrypt_block(&large_data).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_encrypted_kv_store() {
        let key_manager = KeyManager::new().unwrap();
        let km_arc = Arc::new(RwLock::new(key_manager));
        let domain = DomainStorage::new(kdf::domains::PROPERTIES, km_arc);

        let kv = EncryptedKvStore::new(domain);

        // Put values
        kv.put("key1", b"value1").await.unwrap();
        kv.put("key2", b"value2").await.unwrap();

        // Get values
        let val1 = kv.get("key1").await.unwrap().unwrap();
        let val2 = kv.get("key2").await.unwrap().unwrap();

        assert_eq!(val1, b"value1");
        assert_eq!(val2, b"value2");

        // Non-existent key
        assert!(kv.get("key3").await.unwrap().is_none());

        // List keys
        let keys = kv.keys().await;
        assert_eq!(keys.len(), 2);

        // Delete
        kv.delete("key1").await;
        assert!(kv.get("key1").await.unwrap().is_none());
        assert_eq!(kv.len().await, 1);
    }

    #[tokio::test]
    async fn test_kv_store_overwrite() {
        let key_manager = KeyManager::new().unwrap();
        let km_arc = Arc::new(RwLock::new(key_manager));
        let domain = DomainStorage::new(kdf::domains::PROPERTIES, km_arc);

        let kv = EncryptedKvStore::new(domain);

        kv.put("key", b"value1").await.unwrap();
        kv.put("key", b"value2").await.unwrap();

        let value = kv.get("key").await.unwrap().unwrap();
        assert_eq!(value, b"value2");
    }

    #[tokio::test]
    async fn test_export_master_key() {
        let key_manager = KeyManager::new().unwrap();
        let manager = EncryptedStorageManager::new(key_manager);

        let exported = manager.export_master_key().await.unwrap();
        assert_eq!(exported.len(), 32);
    }

    #[tokio::test]
    async fn test_get_versions() {
        let key_manager = KeyManager::new().unwrap();
        let manager = EncryptedStorageManager::new(key_manager);

        let versions = manager.get_versions().await;
        assert_eq!(versions, vec![1]);

        manager.rotate_key().await.unwrap();
        let versions = manager.get_versions().await;
        assert_eq!(versions, vec![1, 2]);
    }
}
