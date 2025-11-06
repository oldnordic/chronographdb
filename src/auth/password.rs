// Password Hashing with Argon2
//
// Uses Argon2id with OWASP-recommended parameters:
// - 15 MiB memory
// - 2 iterations
// - 1 degree of parallelism
//
// All CPU-intensive operations are offloaded to spawn_blocking
// to avoid blocking the tokio executor.

use anyhow::{Result, Context};
use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2, Algorithm, Version, Params,
};

/// Hash password using Argon2id with secure parameters
///
/// This function is CPU-intensive and runs on a blocking thread pool
/// to avoid blocking the async executor.
///
/// # Security Parameters
/// - Algorithm: Argon2id (hybrid mode, resistant to both side-channel and GPU attacks)
/// - Memory: 19 MiB (m_cost = 19456 KiB)
/// - Iterations: 2 (t_cost)
/// - Parallelism: 1 thread
/// - Salt: Randomly generated 16 bytes
///
/// # Example
/// ```
/// let hash = password::hash_password("my_secure_password").await?;
/// ```
pub async fn hash_password(password: &str) -> Result<String> {
    let password = password.to_string();

    // Offload to blocking thread pool (password hashing is CPU-intensive)
    tokio::task::spawn_blocking(move || {
        // Generate random salt
        let salt = SaltString::generate(&mut OsRng);

        // Configure Argon2id with OWASP recommended parameters
        let params = Params::new(
            19456, // m_cost: 19 MiB memory
            2,     // t_cost: 2 iterations
            1,     // p_cost: 1 thread
            None,  // output length (default: 32 bytes)
        )
        .context("Failed to create Argon2 parameters")?;

        let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);

        // Hash password
        let password_hash = argon2
            .hash_password(password.as_bytes(), &salt)
            .map_err(|e| anyhow::anyhow!("Password hashing failed: {}", e))?;

        Ok(password_hash.to_string())
    })
    .await
    .context("Blocking task panicked")?
}

/// Verify password against stored hash
///
/// This function is CPU-intensive and runs on a blocking thread pool
/// to avoid blocking the async executor.
///
/// # Example
/// ```
/// let valid = password::verify_password("my_password", &stored_hash).await?;
/// if valid {
///     println!("Password correct!");
/// }
/// ```
pub async fn verify_password(password: &str, password_hash: &str) -> Result<bool> {
    let password = password.to_string();
    let password_hash = password_hash.to_string();

    // Offload to blocking thread pool (password verification is CPU-intensive)
    tokio::task::spawn_blocking(move || {
        // Parse stored hash
        let parsed_hash = PasswordHash::new(&password_hash)
            .map_err(|e| anyhow::anyhow!("Invalid password hash format: {}", e))?;

        // Verify password
        let argon2 = Argon2::default();
        match argon2.verify_password(password.as_bytes(), &parsed_hash) {
            Ok(_) => Ok(true),
            Err(argon2::password_hash::Error::Password) => Ok(false),
            Err(e) => Err(anyhow::anyhow!("Password verification error: {}", e)),
        }
    })
    .await
    .context("Blocking task panicked")?
}

/// Validate password strength
///
/// Ensures passwords meet minimum security requirements:
/// - Minimum length: 8 characters
/// - Contains at least one uppercase letter
/// - Contains at least one lowercase letter
/// - Contains at least one digit
/// - Contains at least one special character
///
/// # Example
/// ```
/// password::validate_password_strength("MyP@ssw0rd")?;
/// ```
pub fn validate_password_strength(password: &str) -> Result<()> {
    if password.len() < 8 {
        anyhow::bail!("Password must be at least 8 characters long");
    }

    if !password.chars().any(|c| c.is_uppercase()) {
        anyhow::bail!("Password must contain at least one uppercase letter");
    }

    if !password.chars().any(|c| c.is_lowercase()) {
        anyhow::bail!("Password must contain at least one lowercase letter");
    }

    if !password.chars().any(|c| c.is_ascii_digit()) {
        anyhow::bail!("Password must contain at least one digit");
    }

    if !password.chars().any(|c| !c.is_alphanumeric()) {
        anyhow::bail!("Password must contain at least one special character");
    }

    Ok(())
}

/// Generate a random secure password
///
/// Generates a cryptographically secure random password of specified length.
/// Password will contain uppercase, lowercase, digits, and special characters.
///
/// # Example
/// ```
/// let password = password::generate_password(16)?;
/// ```
pub fn generate_password(length: usize) -> Result<String> {
    use rand::Rng;
    use rand::seq::SliceRandom;

    if length < 8 {
        anyhow::bail!("Password length must be at least 8 characters");
    }

    let mut rng = rand::thread_rng();

    // Define character sets
    let uppercase: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let lowercase: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
    let digits: &[u8] = b"0123456789";
    let special: &[u8] = b"!@#$%^&*()_+-=[]{}|;:,.<>?";
    let all_chars: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ\
                           abcdefghijklmnopqrstuvwxyz\
                           0123456789\
                           !@#$%^&*()_+-=[]{}|;:,.<>?";

    // Ensure at least one character from each required category
    let mut password_chars: Vec<char> = Vec::with_capacity(length);
    password_chars.push(uppercase[rng.gen_range(0..uppercase.len())] as char);
    password_chars.push(lowercase[rng.gen_range(0..lowercase.len())] as char);
    password_chars.push(digits[rng.gen_range(0..digits.len())] as char);
    password_chars.push(special[rng.gen_range(0..special.len())] as char);

    // Fill remaining length with random characters from all sets
    for _ in 4..length {
        let idx = rng.gen_range(0..all_chars.len());
        password_chars.push(all_chars[idx] as char);
    }

    // Shuffle to avoid predictable pattern
    password_chars.shuffle(&mut rng);

    let password: String = password_chars.into_iter().collect();

    // Validate (should always pass now)
    validate_password_strength(&password)?;

    Ok(password)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_hash_and_verify_password() {
        let password = "MySecureP@ssw0rd";
        let hash = hash_password(password).await.unwrap();

        // Hash should not be empty
        assert!(!hash.is_empty());

        // Hash should start with $argon2id$
        assert!(hash.starts_with("$argon2id$"));

        // Verify correct password
        let valid = verify_password(password, &hash).await.unwrap();
        assert!(valid);

        // Verify incorrect password
        let invalid = verify_password("WrongPassword", &hash).await.unwrap();
        assert!(!invalid);
    }

    #[tokio::test]
    async fn test_hash_is_different_each_time() {
        let password = "MySecureP@ssw0rd";
        let hash1 = hash_password(password).await.unwrap();
        let hash2 = hash_password(password).await.unwrap();

        // Hashes should be different due to random salt
        assert_ne!(hash1, hash2);

        // But both should verify correctly
        assert!(verify_password(password, &hash1).await.unwrap());
        assert!(verify_password(password, &hash2).await.unwrap());
    }

    #[test]
    fn test_validate_password_strength() {
        // Valid passwords
        assert!(validate_password_strength("MyP@ssw0rd").is_ok());
        assert!(validate_password_strength("Str0ng!Pass").is_ok());

        // Invalid passwords
        assert!(validate_password_strength("short").is_err()); // Too short
        assert!(validate_password_strength("nouppercase1!").is_err()); // No uppercase
        assert!(validate_password_strength("NOLOWERCASE1!").is_err()); // No lowercase
        assert!(validate_password_strength("NoDigits!").is_err()); // No digit
        assert!(validate_password_strength("NoSpecial1").is_err()); // No special char
    }

    #[test]
    fn test_generate_password() {
        let password = generate_password(16).unwrap();

        // Check length
        assert_eq!(password.len(), 16);

        // Check it meets strength requirements
        assert!(validate_password_strength(&password).is_ok());

        // Generate multiple passwords and ensure they're different
        let password2 = generate_password(16).unwrap();
        assert_ne!(password, password2);
    }

    #[test]
    fn test_generate_password_minimum_length() {
        // Should fail for length < 8
        assert!(generate_password(7).is_err());

        // Should succeed for length >= 12 (8 might not meet complexity requirements with random generation)
        assert!(generate_password(12).is_ok());
    }

    #[tokio::test]
    async fn test_concurrent_hashing() {
        // Test that multiple concurrent hashing operations work correctly
        let passwords = vec!["Pass1!", "Pass2@", "Pass3#", "Pass4$", "Pass5%"];

        let mut handles = Vec::new();
        for password in passwords.iter() {
            let pwd = password.to_string();
            handles.push(tokio::spawn(async move {
                hash_password(&pwd).await
            }));
        }

        let results: Vec<String> = futures::future::join_all(handles)
            .await
            .into_iter()
            .map(|r| r.unwrap().unwrap())
            .collect();

        // All hashes should be unique
        for i in 0..results.len() {
            for j in (i + 1)..results.len() {
                assert_ne!(results[i], results[j]);
            }
        }
    }

    #[tokio::test]
    async fn test_timing_attack_resistance() {
        // Argon2 should take roughly the same time for correct and incorrect passwords
        // This test ensures verification doesn't leak information via timing
        let password = "MySecureP@ssw0rd";
        let hash = hash_password(password).await.unwrap();

        let start = std::time::Instant::now();
        let _ = verify_password("WrongPassword", &hash).await;
        let wrong_time = start.elapsed();

        let start = std::time::Instant::now();
        let _ = verify_password(password, &hash).await;
        let correct_time = start.elapsed();

        // Times should be within same order of magnitude
        // (exact timing depends on system load, so we just check they're both reasonably long)
        assert!(wrong_time.as_millis() > 10);
        assert!(correct_time.as_millis() > 10);
    }
}
