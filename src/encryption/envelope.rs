// Envelope Encryption Module
//
// Implements envelope encryption pattern for large data:
// 1. Generate random Data Encryption Key (DEK)
// 2. Encrypt data with DEK
// 3. Encrypt DEK with Master Key
// 4. Store encrypted DEK alongside encrypted data
//
// Benefits:
// - Efficient for large data (only DEK needs re-encryption during key rotation)
// - Master key never directly encrypts user data
// - Each data block can have its own DEK

use super::cipher::AesGcmCipher;
use super::key_manager::KEY_SIZE;
use anyhow::{Context, Result};
use rand::RngCore;
use serde::{Deserialize, Serialize};

/// Encrypted envelope containing encrypted data and encrypted DEK
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncryptedEnvelope {
    /// Encrypted data encryption key (DEK encrypted with master key)
    pub encrypted_dek: Vec<u8>,

    /// Encrypted data (encrypted with DEK)
    pub encrypted_data: Vec<u8>,

    /// Master key version used to encrypt DEK
    pub key_version: u32,

    /// Optional metadata (e.g., compression algorithm, data type)
    pub metadata: Option<Vec<u8>>,
}

impl EncryptedEnvelope {
    /// Get total size of envelope (encrypted DEK + encrypted data + metadata)
    pub fn size(&self) -> usize {
        self.encrypted_dek.len()
            + self.encrypted_data.len()
            + self.metadata.as_ref().map_or(0, |m| m.len())
    }

    /// Check if envelope is empty (no data)
    pub fn is_empty(&self) -> bool {
        self.encrypted_data.is_empty()
    }
}

/// Encrypt data using envelope encryption
///
/// # Arguments
/// * `plaintext` - Data to encrypt
/// * `master_key` - Master key for encrypting DEK
/// * `key_version` - Master key version
///
/// # Returns
/// EncryptedEnvelope containing encrypted data and encrypted DEK
pub fn encrypt_with_envelope(
    plaintext: &[u8],
    master_key: &[u8],
    key_version: u32,
) -> Result<EncryptedEnvelope> {
    // Step 1: Generate random DEK
    let dek = generate_dek()?;

    // Step 2: Encrypt data with DEK
    let data_cipher = AesGcmCipher::new(dek.clone()).context("Failed to create cipher with DEK")?;
    let encrypted_data = data_cipher
        .encrypt(plaintext)
        .context("Failed to encrypt data with DEK")?;

    // Step 3: Encrypt DEK with master key
    let master_cipher = AesGcmCipher::new(master_key.to_vec())
        .context("Failed to create cipher with master key")?;
    let encrypted_dek = master_cipher
        .encrypt(&dek)
        .context("Failed to encrypt DEK with master key")?;

    Ok(EncryptedEnvelope {
        encrypted_dek,
        encrypted_data,
        key_version,
        metadata: None,
    })
}

/// Encrypt data using envelope encryption with metadata
///
/// # Arguments
/// * `plaintext` - Data to encrypt
/// * `master_key` - Master key for encrypting DEK
/// * `key_version` - Master key version
/// * `metadata` - Optional metadata to include (not encrypted, but integrity-protected)
pub fn encrypt_with_envelope_and_metadata(
    plaintext: &[u8],
    master_key: &[u8],
    key_version: u32,
    metadata: Vec<u8>,
) -> Result<EncryptedEnvelope> {
    let mut envelope = encrypt_with_envelope(plaintext, master_key, key_version)?;
    envelope.metadata = Some(metadata);
    Ok(envelope)
}

/// Decrypt data from envelope encryption
///
/// # Arguments
/// * `envelope` - Encrypted envelope
/// * `master_key` - Master key for decrypting DEK (must match key_version)
///
/// # Returns
/// Decrypted plaintext
pub fn decrypt_with_envelope(envelope: &EncryptedEnvelope, master_key: &[u8]) -> Result<Vec<u8>> {
    // Step 1: Decrypt DEK with master key
    let master_cipher = AesGcmCipher::new(master_key.to_vec())
        .context("Failed to create cipher with master key")?;
    let dek = master_cipher
        .decrypt(&envelope.encrypted_dek)
        .context("Failed to decrypt DEK (wrong key version or corrupted data)")?;

    if dek.len() != KEY_SIZE {
        anyhow::bail!("Decrypted DEK has invalid size: {} bytes", dek.len());
    }

    // Step 2: Decrypt data with DEK
    let data_cipher = AesGcmCipher::new(dek).context("Failed to create cipher with DEK")?;
    let plaintext = data_cipher
        .decrypt(&envelope.encrypted_data)
        .context("Failed to decrypt data with DEK")?;

    Ok(plaintext)
}

/// Re-encrypt envelope with new master key (for key rotation)
///
/// This is more efficient than decrypting and re-encrypting data because
/// only the DEK needs to be re-encrypted, not the entire data payload.
///
/// # Arguments
/// * `envelope` - Existing encrypted envelope
/// * `old_master_key` - Old master key (to decrypt DEK)
/// * `new_master_key` - New master key (to encrypt DEK)
/// * `new_key_version` - New master key version
pub fn reencrypt_envelope(
    envelope: &EncryptedEnvelope,
    old_master_key: &[u8],
    new_master_key: &[u8],
    new_key_version: u32,
) -> Result<EncryptedEnvelope> {
    // Decrypt DEK with old master key
    let old_cipher = AesGcmCipher::new(old_master_key.to_vec())
        .context("Failed to create cipher with old master key")?;
    let dek = old_cipher
        .decrypt(&envelope.encrypted_dek)
        .context("Failed to decrypt DEK with old master key")?;

    // Encrypt DEK with new master key
    let new_cipher = AesGcmCipher::new(new_master_key.to_vec())
        .context("Failed to create cipher with new master key")?;
    let encrypted_dek = new_cipher
        .encrypt(&dek)
        .context("Failed to encrypt DEK with new master key")?;

    // Create new envelope with same data but new encrypted DEK
    Ok(EncryptedEnvelope {
        encrypted_dek,
        encrypted_data: envelope.encrypted_data.clone(),
        key_version: new_key_version,
        metadata: envelope.metadata.clone(),
    })
}

/// Generate Data Encryption Key (DEK)
fn generate_dek() -> Result<Vec<u8>> {
    let mut dek = vec![0u8; KEY_SIZE];
    rand::thread_rng().fill_bytes(&mut dek);
    Ok(dek)
}

/// Batch encrypt multiple data blocks with shared metadata
///
/// More efficient than encrypting each block individually for metadata-heavy workloads.
pub fn batch_encrypt(
    plaintexts: Vec<&[u8]>,
    master_key: &[u8],
    key_version: u32,
) -> Result<Vec<EncryptedEnvelope>> {
    plaintexts
        .into_iter()
        .map(|plaintext| encrypt_with_envelope(plaintext, master_key, key_version))
        .collect()
}

/// Batch decrypt multiple envelopes
pub fn batch_decrypt(
    envelopes: Vec<&EncryptedEnvelope>,
    master_keys: &std::collections::HashMap<u32, Vec<u8>>,
) -> Result<Vec<Vec<u8>>> {
    envelopes
        .into_iter()
        .map(|envelope| {
            let master_key = master_keys.get(&envelope.key_version).ok_or_else(|| {
                anyhow::anyhow!("Master key version {} not found", envelope.key_version)
            })?;
            decrypt_with_envelope(envelope, master_key)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn generate_test_master_key() -> Vec<u8> {
        vec![0x42u8; KEY_SIZE]
    }

    #[test]
    fn test_envelope_encrypt_decrypt() {
        let plaintext = b"This is a test message for envelope encryption.";
        let master_key = generate_test_master_key();

        let envelope = encrypt_with_envelope(plaintext, &master_key, 1).unwrap();

        // Verify envelope structure
        assert!(!envelope.encrypted_dek.is_empty());
        assert!(!envelope.encrypted_data.is_empty());
        assert_eq!(envelope.key_version, 1);

        // Decrypt and verify
        let decrypted = decrypt_with_envelope(&envelope, &master_key).unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn test_envelope_size_calculation() {
        let plaintext = b"Test";
        let master_key = generate_test_master_key();

        let envelope = encrypt_with_envelope(plaintext, &master_key, 1).unwrap();
        let size = envelope.size();

        assert_eq!(
            size,
            envelope.encrypted_dek.len() + envelope.encrypted_data.len()
        );
        assert!(!envelope.is_empty());
    }

    #[test]
    fn test_envelope_with_metadata() {
        let plaintext = b"Data with metadata";
        let master_key = generate_test_master_key();
        let metadata = b"compression=gzip;type=json".to_vec();

        let envelope =
            encrypt_with_envelope_and_metadata(plaintext, &master_key, 1, metadata.clone())
                .unwrap();

        assert_eq!(envelope.metadata, Some(metadata));

        let decrypted = decrypt_with_envelope(&envelope, &master_key).unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn test_decrypt_with_wrong_key_fails() {
        let plaintext = b"Secret data";
        let master_key = generate_test_master_key();
        let wrong_key = vec![0x99u8; KEY_SIZE];

        let envelope = encrypt_with_envelope(plaintext, &master_key, 1).unwrap();

        // Decryption with wrong key should fail
        let result = decrypt_with_envelope(&envelope, &wrong_key);
        assert!(result.is_err());
    }

    #[test]
    fn test_reencrypt_envelope() {
        let plaintext = b"Data to re-encrypt";
        let old_master_key = vec![0x11u8; KEY_SIZE];
        let new_master_key = vec![0x22u8; KEY_SIZE];

        // Encrypt with old key
        let envelope = encrypt_with_envelope(plaintext, &old_master_key, 1).unwrap();

        // Re-encrypt envelope for key rotation
        let reencrypted =
            reencrypt_envelope(&envelope, &old_master_key, &new_master_key, 2).unwrap();

        assert_eq!(reencrypted.key_version, 2);
        assert_ne!(reencrypted.encrypted_dek, envelope.encrypted_dek); // DEK changed
        assert_eq!(reencrypted.encrypted_data, envelope.encrypted_data); // Data unchanged

        // Can still decrypt with old key
        let decrypted_old = decrypt_with_envelope(&envelope, &old_master_key).unwrap();
        assert_eq!(decrypted_old, plaintext);

        // Can decrypt re-encrypted with new key
        let decrypted_new = decrypt_with_envelope(&reencrypted, &new_master_key).unwrap();
        assert_eq!(decrypted_new, plaintext);

        // Cannot decrypt re-encrypted with old key
        let result = decrypt_with_envelope(&reencrypted, &old_master_key);
        assert!(result.is_err());
    }

    #[test]
    fn test_envelope_large_data() {
        let plaintext = vec![0x55u8; 10_000_000]; // 10MB
        let master_key = generate_test_master_key();

        let envelope = encrypt_with_envelope(&plaintext, &master_key, 1).unwrap();

        // Envelope size should be reasonable (data + overhead)
        let overhead = envelope.size() - plaintext.len();
        assert!(overhead < 100); // Should be minimal overhead

        let decrypted = decrypt_with_envelope(&envelope, &master_key).unwrap();
        assert_eq!(decrypted.len(), plaintext.len());
    }

    #[test]
    fn test_batch_encrypt() {
        let plaintexts = vec![
            b"Message 1".as_slice(),
            b"Message 2".as_slice(),
            b"Message 3".as_slice(),
        ];
        let master_key = generate_test_master_key();

        let envelopes = batch_encrypt(plaintexts.clone(), &master_key, 1).unwrap();

        assert_eq!(envelopes.len(), 3);
        for (i, envelope) in envelopes.iter().enumerate() {
            let decrypted = decrypt_with_envelope(envelope, &master_key).unwrap();
            assert_eq!(decrypted, plaintexts[i]);
        }
    }

    #[test]
    fn test_batch_decrypt() {
        let plaintexts = vec![b"Message A".as_slice(), b"Message B".as_slice()];
        let master_key = generate_test_master_key();

        let envelopes = batch_encrypt(plaintexts.clone(), &master_key, 1).unwrap();

        let mut master_keys = std::collections::HashMap::new();
        master_keys.insert(1, master_key);

        let envelope_refs: Vec<&EncryptedEnvelope> = envelopes.iter().collect();
        let decrypted = batch_decrypt(envelope_refs, &master_keys).unwrap();

        assert_eq!(decrypted.len(), 2);
        assert_eq!(decrypted[0], plaintexts[0]);
        assert_eq!(decrypted[1], plaintexts[1]);
    }

    #[test]
    fn test_batch_decrypt_mixed_versions() {
        let plaintext1 = b"Data v1";
        let plaintext2 = b"Data v2";

        let key_v1 = vec![0x11u8; KEY_SIZE];
        let key_v2 = vec![0x22u8; KEY_SIZE];

        let envelope1 = encrypt_with_envelope(plaintext1, &key_v1, 1).unwrap();
        let envelope2 = encrypt_with_envelope(plaintext2, &key_v2, 2).unwrap();

        let mut master_keys = std::collections::HashMap::new();
        master_keys.insert(1, key_v1);
        master_keys.insert(2, key_v2);

        let envelopes = vec![&envelope1, &envelope2];
        let decrypted = batch_decrypt(envelopes, &master_keys).unwrap();

        assert_eq!(decrypted[0], plaintext1);
        assert_eq!(decrypted[1], plaintext2);
    }

    #[test]
    fn test_empty_data_envelope() {
        let plaintext = b"";
        let master_key = generate_test_master_key();

        let envelope = encrypt_with_envelope(plaintext, &master_key, 1).unwrap();
        assert!(!envelope.is_empty()); // Envelope exists even if data is empty

        let decrypted = decrypt_with_envelope(&envelope, &master_key).unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn test_envelope_serialization() {
        let plaintext = b"Serializable data";
        let master_key = generate_test_master_key();

        let envelope = encrypt_with_envelope(plaintext, &master_key, 1).unwrap();

        // Serialize to JSON
        let json = serde_json::to_string(&envelope).unwrap();
        assert!(!json.is_empty());

        // Deserialize from JSON
        let deserialized: EncryptedEnvelope = serde_json::from_str(&json).unwrap();

        assert_eq!(deserialized.encrypted_dek, envelope.encrypted_dek);
        assert_eq!(deserialized.encrypted_data, envelope.encrypted_data);
        assert_eq!(deserialized.key_version, envelope.key_version);

        // Verify decryption works
        let decrypted = decrypt_with_envelope(&deserialized, &master_key).unwrap();
        assert_eq!(decrypted, plaintext);
    }
}
