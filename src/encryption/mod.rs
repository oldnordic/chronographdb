// Data Encryption at Rest Module
//
// Provides AES-256-GCM encryption for data at rest with:
// - Master key management with key rotation
// - Envelope encryption (master key encrypts data encryption keys)
// - HKDF key derivation for domain separation
// - Nonce generation and management
// - Key versioning and backward compatibility
// - Integration with external KMS (future)
//
// Architecture:
// - key_manager.rs: Master key management and rotation
// - cipher.rs: AES-256-GCM encryption/decryption
// - envelope.rs: Envelope encryption for large data
// - kdf.rs: HKDF key derivation
// - storage.rs: Encrypted storage operations

pub mod cipher;
pub mod envelope;
pub mod kdf;
pub mod key_manager;
pub mod storage;

use anyhow::{Context, Result};
use std::sync::Arc;
use tokio::sync::RwLock;

/// Encryption manager - Main entry point for encryption operations
pub struct EncryptionManager {
    key_manager: Arc<RwLock<key_manager::KeyManager>>,
    cipher: Arc<cipher::AesGcmCipher>,
}

impl EncryptionManager {
    /// Create new encryption manager with generated master key
    pub fn new() -> Result<Self> {
        let key_manager = key_manager::KeyManager::new()?;
        let master_key = key_manager.get_current_key()?;
        let cipher = cipher::AesGcmCipher::new(master_key.clone())?;

        Ok(Self {
            key_manager: Arc::new(RwLock::new(key_manager)),
            cipher: Arc::new(cipher),
        })
    }

    /// Create encryption manager with provided master key
    pub fn with_master_key(master_key: &[u8]) -> Result<Self> {
        let key_manager = key_manager::KeyManager::with_master_key(master_key)?;
        let cipher = cipher::AesGcmCipher::new(master_key.to_vec())?;

        Ok(Self {
            key_manager: Arc::new(RwLock::new(key_manager)),
            cipher: Arc::new(cipher),
        })
    }

    /// Encrypt data with current key
    ///
    /// Returns (ciphertext, key_version) tuple
    pub async fn encrypt(&self, plaintext: &[u8]) -> Result<(Vec<u8>, u32)> {
        let (key, key_version) = {
            let key_mgr = self.key_manager.read().await;
            let key = key_mgr.get_current_key()?.clone();
            let key_version = key_mgr.get_current_version();
            (key, key_version)
        };

        // Create cipher with current key (supports key rotation)
        let cipher = cipher::AesGcmCipher::new(key)?;
        let ciphertext = cipher
            .encrypt(plaintext)
            .context("Failed to encrypt data")?;

        Ok((ciphertext, key_version))
    }

    /// Decrypt data with specified key version
    pub async fn decrypt(&self, ciphertext: &[u8], key_version: u32) -> Result<Vec<u8>> {
        let key = {
            let key_mgr = self.key_manager.read().await;
            key_mgr
                .get_key_by_version(key_version)
                .context(format!("Key version {} not found", key_version))?
                .clone()
        };

        // Create cipher with versioned key
        let cipher = cipher::AesGcmCipher::new(key)?;
        cipher.decrypt(ciphertext).context("Failed to decrypt data")
    }

    /// Rotate master key
    ///
    /// Generates new master key and updates key version.
    /// Old keys are kept for decrypting existing data.
    pub async fn rotate_key(&self) -> Result<u32> {
        let mut key_mgr = self.key_manager.write().await;
        let new_version = key_mgr.rotate_key()?;

        // Update cipher with new key
        let new_key = key_mgr.get_current_key()?;
        drop(key_mgr);

        // Note: In production, this would update the cipher reference
        // For now, we return the new version for re-encryption
        Ok(new_version)
    }

    /// Re-encrypt data with current key (for key rotation)
    pub async fn reencrypt(
        &self,
        old_ciphertext: &[u8],
        old_version: u32,
    ) -> Result<(Vec<u8>, u32)> {
        // Decrypt with old key
        let plaintext = self.decrypt(old_ciphertext, old_version).await?;

        // Encrypt with current key
        self.encrypt(&plaintext).await
    }

    /// Get current key version
    pub async fn get_current_version(&self) -> u32 {
        let key_mgr = self.key_manager.read().await;
        key_mgr.get_current_version()
    }

    /// Export master key (for backup/storage)
    ///
    /// WARNING: Handle with extreme care. Store securely.
    pub async fn export_master_key(&self) -> Result<Vec<u8>> {
        let key_mgr = self.key_manager.read().await;
        Ok(key_mgr.get_current_key()?.clone())
    }

    /// Encrypt data with envelope encryption (for large data)
    ///
    /// Uses a data encryption key (DEK) encrypted by the master key
    pub async fn encrypt_large(&self, plaintext: &[u8]) -> Result<envelope::EncryptedEnvelope> {
        let (master_key, key_version) = {
            let key_mgr = self.key_manager.read().await;
            let master_key = key_mgr.get_current_key()?.clone();
            let key_version = key_mgr.get_current_version();
            (master_key, key_version)
        };

        envelope::encrypt_with_envelope(plaintext, &master_key, key_version)
            .context("Failed to encrypt with envelope")
    }

    /// Decrypt data encrypted with envelope encryption
    pub async fn decrypt_large(&self, envelope: &envelope::EncryptedEnvelope) -> Result<Vec<u8>> {
        let master_key = {
            let key_mgr = self.key_manager.read().await;
            key_mgr
                .get_key_by_version(envelope.key_version)
                .context(format!("Key version {} not found", envelope.key_version))?
                .clone()
        };

        envelope::decrypt_with_envelope(envelope, &master_key).context("Failed to decrypt envelope")
    }
}

impl Default for EncryptionManager {
    fn default() -> Self {
        Self::new().expect("Failed to create encryption manager")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_encryption_manager_creation() {
        let manager = EncryptionManager::new().unwrap();
        assert_eq!(manager.get_current_version().await, 1);
    }

    #[tokio::test]
    async fn test_encrypt_decrypt() {
        let manager = EncryptionManager::new().unwrap();
        let plaintext = b"Hello, World!";

        let (ciphertext, version) = manager.encrypt(plaintext).await.unwrap();
        assert_ne!(ciphertext, plaintext);
        assert_eq!(version, 1);

        let decrypted = manager.decrypt(&ciphertext, version).await.unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[tokio::test]
    async fn test_key_rotation() {
        let manager = EncryptionManager::new().unwrap();
        let plaintext = b"Secret data";

        // Encrypt with version 1
        let (ciphertext_v1, version_v1) = manager.encrypt(plaintext).await.unwrap();
        assert_eq!(version_v1, 1);

        // Rotate key
        let new_version = manager.rotate_key().await.unwrap();
        assert_eq!(new_version, 2);

        // Can still decrypt old data
        let decrypted_v1 = manager.decrypt(&ciphertext_v1, version_v1).await.unwrap();
        assert_eq!(decrypted_v1, plaintext);

        // New encryptions use new key
        let (ciphertext_v2, version_v2) = manager.encrypt(plaintext).await.unwrap();
        assert_eq!(version_v2, 2);
        assert_ne!(ciphertext_v1, ciphertext_v2);
    }

    #[tokio::test]
    async fn test_reencryption() {
        let manager = EncryptionManager::new().unwrap();
        let plaintext = b"Data to reencrypt";

        let (old_ciphertext, old_version) = manager.encrypt(plaintext).await.unwrap();
        manager.rotate_key().await.unwrap();

        let (new_ciphertext, new_version) = manager
            .reencrypt(&old_ciphertext, old_version)
            .await
            .unwrap();
        assert_eq!(new_version, 2);
        assert_ne!(old_ciphertext, new_ciphertext);

        let decrypted = manager.decrypt(&new_ciphertext, new_version).await.unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[tokio::test]
    async fn test_envelope_encryption() {
        let manager = EncryptionManager::new().unwrap();
        let large_plaintext = vec![0u8; 1_000_000]; // 1MB

        let envelope = manager.encrypt_large(&large_plaintext).await.unwrap();
        assert_eq!(envelope.key_version, 1);

        let decrypted = manager.decrypt_large(&envelope).await.unwrap();
        assert_eq!(decrypted.len(), large_plaintext.len());
    }
}
