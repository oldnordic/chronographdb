// AES-256-GCM Cipher Module
//
// Provides authenticated encryption using AES-256-GCM (Galois/Counter Mode)
// with 256-bit keys and 96-bit (12-byte) nonces.

use aes_gcm::{
    aead::{Aead, KeyInit, OsRng},
    Aes256Gcm, Nonce,
};
use anyhow::{Context, Result};
use rand::RngCore;

/// Nonce size for AES-GCM (96 bits / 12 bytes)
pub const NONCE_SIZE: usize = 12;

/// Tag size for AES-GCM authentication (128 bits / 16 bytes)
pub const TAG_SIZE: usize = 16;

/// AES-256-GCM cipher for authenticated encryption
pub struct AesGcmCipher {
    cipher: Aes256Gcm,
}

impl AesGcmCipher {
    /// Create new cipher with provided key
    ///
    /// # Arguments
    /// * `key` - 32-byte AES-256 key
    pub fn new(key: Vec<u8>) -> Result<Self> {
        if key.len() != 32 {
            anyhow::bail!("AES-256 key must be 32 bytes, got {}", key.len());
        }

        let cipher = Aes256Gcm::new_from_slice(&key)
            .map_err(|e| anyhow::anyhow!("Failed to initialize AES-GCM cipher: {e}"))?;

        Ok(Self { cipher })
    }

    /// Encrypt plaintext with authenticated encryption
    ///
    /// Returns ciphertext with prepended nonce: [nonce (12 bytes) | ciphertext | tag (16 bytes)]
    ///
    /// # Security
    /// - Nonces are randomly generated using cryptographically secure RNG
    /// - Each encryption uses a unique nonce (never reuse nonces with same key!)
    /// - GCM provides both confidentiality and authenticity
    pub fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>> {
        // Generate random nonce
        let nonce_bytes = Self::generate_nonce()?;
        let nonce = &nonce_bytes.into();

        // Encrypt with AEAD
        let ciphertext = self
            .cipher
            .encrypt(nonce, plaintext)
            .map_err(|e| anyhow::anyhow!("Encryption failed: {e}"))?;

        // Prepend nonce to ciphertext
        let mut result = Vec::with_capacity(NONCE_SIZE + ciphertext.len());
        result.extend_from_slice(&nonce_bytes);
        result.extend_from_slice(&ciphertext);

        Ok(result)
    }

    /// Decrypt ciphertext with authenticated decryption
    ///
    /// # Arguments
    /// * `ciphertext` - Data encrypted with encrypt() (includes prepended nonce)
    ///
    /// # Security
    /// - Verifies authentication tag before decryption
    /// - Returns error if data has been tampered with
    pub fn decrypt(&self, ciphertext: &[u8]) -> Result<Vec<u8>> {
        if ciphertext.len() < NONCE_SIZE + TAG_SIZE {
            anyhow::bail!(
                "Ciphertext too short: {} bytes (minimum {} bytes)",
                ciphertext.len(),
                NONCE_SIZE + TAG_SIZE
            );
        }

        // Extract nonce and actual ciphertext
        let (nonce_bytes, encrypted_data) = ciphertext.split_at(NONCE_SIZE);
        let nonce = nonce_bytes.try_into()
            .map_err(|_| anyhow::anyhow!("Invalid nonce size"))?;

        // Decrypt and verify authentication tag
        let plaintext = self
            .cipher
            .decrypt(nonce, encrypted_data)
            .map_err(|e| anyhow::anyhow!("Decryption failed (authentication error): {e}"))?;

        Ok(plaintext)
    }

    /// Encrypt with Additional Authenticated Data (AAD)
    ///
    /// AAD is authenticated but not encrypted. Useful for metadata that must be
    /// integrity-protected but not confidential.
    ///
    /// # Arguments
    /// * `plaintext` - Data to encrypt
    /// * `aad` - Additional authenticated data (not encrypted, but verified)
    pub fn encrypt_with_aad(&self, plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
        let nonce_bytes = Self::generate_nonce()?;
        let nonce = &nonce_bytes.into();

        // Encrypt with AAD
        let ciphertext = self
            .cipher
            .encrypt(
                nonce,
                aes_gcm::aead::Payload {
                    msg: plaintext,
                    aad,
                },
            )
            .map_err(|e| anyhow::anyhow!("Encryption with AAD failed: {e}"))?;

        // Prepend nonce
        let mut result = Vec::with_capacity(NONCE_SIZE + ciphertext.len());
        result.extend_from_slice(&nonce_bytes);
        result.extend_from_slice(&ciphertext);

        Ok(result)
    }

    /// Decrypt with Additional Authenticated Data (AAD)
    ///
    /// # Arguments
    /// * `ciphertext` - Data encrypted with encrypt_with_aad() (includes nonce)
    /// * `aad` - Additional authenticated data (must match encryption AAD)
    pub fn decrypt_with_aad(&self, ciphertext: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
        if ciphertext.len() < NONCE_SIZE + TAG_SIZE {
            anyhow::bail!(
                "Ciphertext too short: {} bytes (minimum {} bytes)",
                ciphertext.len(),
                NONCE_SIZE + TAG_SIZE
            );
        }

        let (nonce_bytes, encrypted_data) = ciphertext.split_at(NONCE_SIZE);
        let nonce = nonce_bytes.try_into()
            .map_err(|_| anyhow::anyhow!("Invalid nonce size"))?;

        // Decrypt and verify AAD
        let plaintext = self
            .cipher
            .decrypt(
                nonce,
                aes_gcm::aead::Payload {
                    msg: encrypted_data,
                    aad,
                },
            )
            .map_err(|e| {
                anyhow::anyhow!("Decryption with AAD failed (authentication error): {e}")
            })?;

        Ok(plaintext)
    }

    /// Generate cryptographically secure random nonce
    fn generate_nonce() -> Result<[u8; NONCE_SIZE]> {
        let mut nonce = [0u8; NONCE_SIZE];
        rand::thread_rng().fill_bytes(&mut nonce);
        Ok(nonce)
    }

    /// Get overhead size (nonce + tag)
    pub const fn overhead_size() -> usize {
        NONCE_SIZE + TAG_SIZE
    }
}

/// Encrypt data with one-time key (generates key, encrypts, and returns both)
///
/// Useful for testing or scenarios where you need a fresh key per operation.
pub fn encrypt_with_new_key(plaintext: &[u8]) -> Result<(Vec<u8>, Vec<u8>)> {
    // Generate random key
    let mut key = vec![0u8; 32];
    rand::thread_rng().fill_bytes(&mut key);

    let cipher = AesGcmCipher::new(key.clone())?;
    let ciphertext = cipher.encrypt(plaintext)?;

    Ok((ciphertext, key))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn generate_test_key() -> Vec<u8> {
        vec![0x42u8; 32] // Fixed key for deterministic tests
    }

    #[test]
    fn test_cipher_creation() {
        let key = generate_test_key();
        let cipher = AesGcmCipher::new(key).unwrap();
        assert_eq!(AesGcmCipher::overhead_size(), 28); // 12 + 16
    }

    #[test]
    fn test_cipher_invalid_key_size() {
        let short_key = vec![0x42u8; 16];
        let result = AesGcmCipher::new(short_key);
        assert!(result.is_err());
    }

    #[test]
    fn test_encrypt_decrypt_roundtrip() {
        let key = generate_test_key();
        let cipher = AesGcmCipher::new(key).unwrap();

        let plaintext = b"Hello, World! This is a test message.";
        let ciphertext = cipher.encrypt(plaintext).unwrap();

        // Ciphertext should be different from plaintext
        assert_ne!(&ciphertext[NONCE_SIZE..], plaintext);

        // Ciphertext should have nonce prepended
        assert_eq!(ciphertext.len(), NONCE_SIZE + plaintext.len() + TAG_SIZE);

        let decrypted = cipher.decrypt(&ciphertext).unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn test_encrypt_produces_different_ciphertext() {
        let key = generate_test_key();
        let cipher = AesGcmCipher::new(key).unwrap();

        let plaintext = b"Same message";
        let ciphertext1 = cipher.encrypt(plaintext).unwrap();
        let ciphertext2 = cipher.encrypt(plaintext).unwrap();

        // Different nonces should produce different ciphertexts
        assert_ne!(ciphertext1, ciphertext2);

        // Both should decrypt to same plaintext
        assert_eq!(cipher.decrypt(&ciphertext1).unwrap(), plaintext);
        assert_eq!(cipher.decrypt(&ciphertext2).unwrap(), plaintext);
    }

    #[test]
    fn test_decrypt_tampered_ciphertext_fails() {
        let key = generate_test_key();
        let cipher = AesGcmCipher::new(key).unwrap();

        let plaintext = b"Secret message";
        let mut ciphertext = cipher.encrypt(plaintext).unwrap();

        // Tamper with ciphertext (flip a bit in the encrypted data)
        let tamper_idx = NONCE_SIZE + 5;
        ciphertext[tamper_idx] ^= 0x01;

        // Decryption should fail due to authentication error
        let result = cipher.decrypt(&ciphertext);
        assert!(result.is_err());
    }

    #[test]
    fn test_decrypt_short_ciphertext_fails() {
        let key = generate_test_key();
        let cipher = AesGcmCipher::new(key).unwrap();

        let short_ciphertext = vec![0u8; 10]; // Too short
        let result = cipher.decrypt(&short_ciphertext);
        assert!(result.is_err());
    }

    #[test]
    fn test_encrypt_decrypt_with_aad() {
        let key = generate_test_key();
        let cipher = AesGcmCipher::new(key).unwrap();

        let plaintext = b"Confidential data";
        let aad = b"Public metadata: version=1, timestamp=12345";

        let ciphertext = cipher.encrypt_with_aad(plaintext, aad).unwrap();
        let decrypted = cipher.decrypt_with_aad(&ciphertext, aad).unwrap();

        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn test_decrypt_with_wrong_aad_fails() {
        let key = generate_test_key();
        let cipher = AesGcmCipher::new(key).unwrap();

        let plaintext = b"Secret";
        let aad = b"correct AAD";
        let wrong_aad = b"wrong AAD";

        let ciphertext = cipher.encrypt_with_aad(plaintext, aad).unwrap();

        // Decryption with wrong AAD should fail
        let result = cipher.decrypt_with_aad(&ciphertext, wrong_aad);
        assert!(result.is_err());

        // Decryption with correct AAD should succeed
        let decrypted = cipher.decrypt_with_aad(&ciphertext, aad).unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn test_encrypt_with_new_key() {
        let plaintext = b"Test message";
        let (ciphertext, key) = encrypt_with_new_key(plaintext).unwrap();

        assert_eq!(key.len(), 32);
        assert!(ciphertext.len() > plaintext.len());

        let cipher = AesGcmCipher::new(key).unwrap();
        let decrypted = cipher.decrypt(&ciphertext).unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn test_encrypt_empty_data() {
        let key = generate_test_key();
        let cipher = AesGcmCipher::new(key).unwrap();

        let plaintext = b"";
        let ciphertext = cipher.encrypt(plaintext).unwrap();

        // Even empty data should have nonce + tag
        assert_eq!(ciphertext.len(), NONCE_SIZE + TAG_SIZE);

        let decrypted = cipher.decrypt(&ciphertext).unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn test_encrypt_large_data() {
        let key = generate_test_key();
        let cipher = AesGcmCipher::new(key).unwrap();

        let plaintext = vec![0x55u8; 1_000_000]; // 1MB
        let ciphertext = cipher.encrypt(&plaintext).unwrap();

        assert_eq!(ciphertext.len(), NONCE_SIZE + plaintext.len() + TAG_SIZE);

        let decrypted = cipher.decrypt(&ciphertext).unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn test_nonce_generation_uniqueness() {
        let nonce1 = AesGcmCipher::generate_nonce().unwrap();
        let nonce2 = AesGcmCipher::generate_nonce().unwrap();

        // Nonces should be different (extremely high probability)
        assert_ne!(nonce1, nonce2);
    }
}
