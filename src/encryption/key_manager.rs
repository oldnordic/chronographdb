// Key Management Module
//
// Handles master key generation, rotation, and versioning

use anyhow::{Context, Result};
use rand::RngCore;
use std::collections::HashMap;

/// AES-256 key size (32 bytes)
pub const KEY_SIZE: usize = 32;

/// Master key with version
#[derive(Clone, Debug)]
pub struct MasterKey {
    pub version: u32,
    pub key: Vec<u8>,
    pub created_at: std::time::SystemTime,
}

/// Key manager for master key lifecycle
pub struct KeyManager {
    keys: HashMap<u32, MasterKey>,
    current_version: u32,
}

impl KeyManager {
    /// Create new key manager with generated master key
    pub fn new() -> Result<Self> {
        let master_key = Self::generate_key()?;
        let mut keys = HashMap::new();
        keys.insert(
            1,
            MasterKey {
                version: 1,
                key: master_key,
                created_at: std::time::SystemTime::now(),
            },
        );

        Ok(Self {
            keys,
            current_version: 1,
        })
    }

    /// Create key manager with provided master key
    pub fn with_master_key(master_key: &[u8]) -> Result<Self> {
        if master_key.len() != KEY_SIZE {
            anyhow::bail!(
                "Master key must be {} bytes, got {}",
                KEY_SIZE,
                master_key.len()
            );
        }

        let mut keys = HashMap::new();
        keys.insert(
            1,
            MasterKey {
                version: 1,
                key: master_key.to_vec(),
                created_at: std::time::SystemTime::now(),
            },
        );

        Ok(Self {
            keys,
            current_version: 1,
        })
    }

    /// Generate cryptographically secure random key
    fn generate_key() -> Result<Vec<u8>> {
        let mut key = vec![0u8; KEY_SIZE];
        rand::thread_rng().fill_bytes(&mut key);
        Ok(key)
    }

    /// Get current master key
    pub fn get_current_key(&self) -> Result<&Vec<u8>> {
        let key = self
            .keys
            .get(&self.current_version)
            .ok_or_else(|| anyhow::anyhow!("Current key version not found"))?;
        Ok(&key.key)
    }

    /// Get key by version
    pub fn get_key_by_version(&self, version: u32) -> Result<&Vec<u8>> {
        let key = self
            .keys
            .get(&version)
            .ok_or_else(|| anyhow::anyhow!("Key version {} not found", version))?;
        Ok(&key.key)
    }

    /// Get current key version
    pub fn get_current_version(&self) -> u32 {
        self.current_version
    }

    /// Rotate master key
    ///
    /// Generates new key and increments version.
    /// Old keys are retained for decryption of existing data.
    pub fn rotate_key(&mut self) -> Result<u32> {
        let new_version = self.current_version + 1;
        let new_key = Self::generate_key()?;

        self.keys.insert(
            new_version,
            MasterKey {
                version: new_version,
                key: new_key,
                created_at: std::time::SystemTime::now(),
            },
        );

        self.current_version = new_version;
        Ok(new_version)
    }

    /// Get all key versions
    pub fn get_versions(&self) -> Vec<u32> {
        let mut versions: Vec<u32> = self.keys.keys().copied().collect();
        versions.sort_unstable();
        versions
    }

    /// Remove old key version (use with caution!)
    ///
    /// Only remove keys when you're certain no data encrypted with
    /// that version exists.
    pub fn remove_key_version(&mut self, version: u32) -> Result<()> {
        if version == self.current_version {
            anyhow::bail!("Cannot remove current key version");
        }

        if !self.keys.contains_key(&version) {
            anyhow::bail!("Key version {} not found", version);
        }

        self.keys.remove(&version);
        Ok(())
    }

    /// Get key metadata
    pub fn get_key_metadata(&self, version: u32) -> Result<KeyMetadata> {
        let key = self
            .keys
            .get(&version)
            .ok_or_else(|| anyhow::anyhow!("Key version {} not found", version))?;

        Ok(KeyMetadata {
            version: key.version,
            created_at: key.created_at,
            is_current: key.version == self.current_version,
        })
    }

    /// Export key for backup (dangerous!)
    pub fn export_key(&self, version: u32) -> Result<Vec<u8>> {
        let key = self.get_key_by_version(version)?;
        Ok(key.clone())
    }

    /// Import key from backup
    pub fn import_key(&mut self, version: u32, key: Vec<u8>) -> Result<()> {
        if key.len() != KEY_SIZE {
            anyhow::bail!("Key must be {} bytes", KEY_SIZE);
        }

        if self.keys.contains_key(&version) {
            anyhow::bail!("Key version {} already exists", version);
        }

        self.keys.insert(
            version,
            MasterKey {
                version,
                key,
                created_at: std::time::SystemTime::now(),
            },
        );

        Ok(())
    }
}

impl Default for KeyManager {
    fn default() -> Self {
        Self::new().expect("Failed to create key manager")
    }
}

/// Key metadata for monitoring
#[derive(Debug, Clone)]
pub struct KeyMetadata {
    pub version: u32,
    pub created_at: std::time::SystemTime,
    pub is_current: bool,
}

impl KeyMetadata {
    /// Get key age in seconds
    pub fn age_seconds(&self) -> Result<u64> {
        let duration = std::time::SystemTime::now()
            .duration_since(self.created_at)
            .context("Failed to calculate key age")?;
        Ok(duration.as_secs())
    }

    /// Check if key should be rotated (older than threshold)
    pub fn should_rotate(&self, threshold_seconds: u64) -> Result<bool> {
        Ok(self.is_current && self.age_seconds()? >= threshold_seconds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_key_manager_creation() {
        let manager = KeyManager::new().unwrap();
        assert_eq!(manager.get_current_version(), 1);
        assert_eq!(manager.get_current_key().unwrap().len(), KEY_SIZE);
    }

    #[test]
    fn test_key_manager_with_provided_key() {
        let master_key = vec![0x42u8; KEY_SIZE];
        let manager = KeyManager::with_master_key(&master_key).unwrap();
        assert_eq!(manager.get_current_key().unwrap(), &master_key);
    }

    #[test]
    fn test_key_manager_invalid_key_size() {
        let short_key = vec![0x42u8; 16];
        let result = KeyManager::with_master_key(&short_key);
        assert!(result.is_err());
    }

    #[test]
    fn test_key_rotation() {
        let mut manager = KeyManager::new().unwrap();
        let key_v1 = manager.get_current_key().unwrap().clone();

        let new_version = manager.rotate_key().unwrap();
        assert_eq!(new_version, 2);
        assert_eq!(manager.get_current_version(), 2);

        let key_v2 = manager.get_current_key().unwrap();
        assert_ne!(key_v1, *key_v2);

        // Old key still accessible
        assert_eq!(manager.get_key_by_version(1).unwrap(), &key_v1);
    }

    #[test]
    fn test_get_versions() {
        let mut manager = KeyManager::new().unwrap();
        manager.rotate_key().unwrap();
        manager.rotate_key().unwrap();

        let versions = manager.get_versions();
        assert_eq!(versions, vec![1, 2, 3]);
    }

    #[test]
    fn test_remove_key_version() {
        let mut manager = KeyManager::new().unwrap();
        manager.rotate_key().unwrap();
        manager.rotate_key().unwrap();

        // Can remove old version
        manager.remove_key_version(1).unwrap();
        assert!(manager.get_key_by_version(1).is_err());

        // Cannot remove current version
        let result = manager.remove_key_version(3);
        assert!(result.is_err());
    }

    #[test]
    fn test_key_metadata() {
        let manager = KeyManager::new().unwrap();
        let metadata = manager.get_key_metadata(1).unwrap();

        assert_eq!(metadata.version, 1);
        assert!(metadata.is_current);
        assert!(metadata.age_seconds().unwrap() < 10);
    }

    #[test]
    fn test_should_rotate() {
        let manager = KeyManager::new().unwrap();
        let metadata = manager.get_key_metadata(1).unwrap();

        // Should not rotate if threshold not reached
        assert!(!metadata.should_rotate(3600).unwrap());

        // Should rotate if threshold passed (0 seconds = immediate rotation)
        assert!(metadata.should_rotate(0).unwrap());
    }

    #[test]
    fn test_export_import_key() {
        let mut manager = KeyManager::new().unwrap();
        let exported_key = manager.export_key(1).unwrap();

        manager.rotate_key().unwrap();
        manager.remove_key_version(1).unwrap();

        // Re-import old key
        manager.import_key(1, exported_key.clone()).unwrap();
        assert_eq!(manager.get_key_by_version(1).unwrap(), &exported_key);
    }

    #[test]
    fn test_import_duplicate_version() {
        let mut manager = KeyManager::new().unwrap();
        let key = vec![0x42u8; KEY_SIZE];

        let result = manager.import_key(1, key);
        assert!(result.is_err()); // Version 1 already exists
    }
}
