// JWT Token Service
//
// Provides JWT token generation, validation, and refresh capabilities.
// Uses HS256 (HMAC-SHA256) for token signing.
//
// Token structure:
// - Header: Algorithm (HS256) and type (JWT)
// - Payload: User ID, username, issued at, expires at
// - Signature: HMAC-SHA256 signature

use anyhow::{Context, Result};
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// JWT Claims structure
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Claims {
    /// User ID
    pub user_id: u64,

    /// Username
    pub username: String,

    /// Issued at timestamp (seconds since UNIX epoch)
    pub iat: u64,

    /// Expiration timestamp (seconds since UNIX epoch)
    pub exp: u64,

    /// JWT ID (unique identifier for this token)
    pub jti: String,
}

/// JWT Service for token operations
pub struct JwtService {
    encoding_key: EncodingKey,
    decoding_key: DecodingKey,
    validation: Validation,
    token_lifetime_seconds: u64,
}

impl JwtService {
    /// Create new JWT service with secret key
    ///
    /// # Arguments
    /// * `secret` - Secret key for signing tokens (minimum 32 characters recommended)
    ///
    /// # Example
    /// ```
    /// let jwt_service = JwtService::new("my-secret-key-at-least-32-chars")?;
    /// ```
    pub fn new(secret: &str) -> Result<Self> {
        if secret.len() < 32 {
            anyhow::bail!("JWT secret must be at least 32 characters long for security");
        }

        let mut validation = Validation::new(Algorithm::HS256);
        validation.leeway = 60; // 60 seconds leeway for clock skew

        Ok(Self {
            encoding_key: EncodingKey::from_secret(secret.as_bytes()),
            decoding_key: DecodingKey::from_secret(secret.as_bytes()),
            validation,
            token_lifetime_seconds: 3600, // 1 hour default
        })
    }

    /// Set token lifetime in seconds
    ///
    /// # Example
    /// ```
    /// jwt_service.with_lifetime(7200); // 2 hours
    /// ```
    pub fn with_lifetime(mut self, seconds: u64) -> Self {
        self.token_lifetime_seconds = seconds;
        self
    }

    /// Generate JWT token for user
    ///
    /// # Arguments
    /// * `user_id` - User ID to embed in token
    /// * `username` - Username to embed in token
    ///
    /// # Example
    /// ```
    /// let token = jwt_service.generate_token(123, "alice")?;
    /// ```
    pub fn generate_token(&self, user_id: u64, username: &str) -> Result<String> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .context("System time before UNIX epoch")?
            .as_secs();

        let claims = Claims {
            user_id,
            username: username.to_string(),
            iat: now,
            exp: now + self.token_lifetime_seconds,
            jti: uuid::Uuid::new_v4().to_string(),
        };

        encode(&Header::default(), &claims, &self.encoding_key)
            .context("Failed to encode JWT token")
    }

    /// Validate JWT token and return claims
    ///
    /// # Arguments
    /// * `token` - JWT token string to validate
    ///
    /// # Returns
    /// Claims if token is valid
    ///
    /// # Errors
    /// Returns error if:
    /// - Token format is invalid
    /// - Signature verification fails
    /// - Token is expired
    /// - Token is used before issue time
    ///
    /// # Example
    /// ```
    /// let claims = jwt_service.validate_token(&token)?;
    /// println!("User ID: {}", claims.user_id);
    /// ```
    pub fn validate_token(&self, token: &str) -> Result<Claims> {
        let token_data = decode::<Claims>(token, &self.decoding_key, &self.validation)
            .context("Token validation failed")?;

        Ok(token_data.claims)
    }

    /// Check if token is expired (without full validation)
    ///
    /// # Arguments
    /// * `token` - JWT token string
    ///
    /// # Example
    /// ```
    /// if jwt_service.is_token_expired(&token)? {
    ///     println!("Token expired, please refresh");
    /// }
    /// ```
    pub fn is_token_expired(&self, token: &str) -> Result<bool> {
        let claims = self.validate_token(token)?;

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .context("System time before UNIX epoch")?
            .as_secs();

        Ok(claims.exp < now)
    }

    /// Get remaining lifetime of token in seconds
    ///
    /// # Arguments
    /// * `token` - JWT token string
    ///
    /// # Returns
    /// Number of seconds until expiration (0 if expired)
    ///
    /// # Example
    /// ```
    /// let remaining = jwt_service.get_token_lifetime(&token)?;
    /// println!("Token expires in {} seconds", remaining);
    /// ```
    pub fn get_token_lifetime(&self, token: &str) -> Result<u64> {
        let claims = self.validate_token(token)?;

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .context("System time before UNIX epoch")?
            .as_secs();

        Ok(claims.exp.saturating_sub(now))
    }

    /// Extract user ID from token without full validation
    ///
    /// SECURITY WARNING: This does NOT validate the signature.
    /// Use only for non-security-critical operations like logging.
    ///
    /// # Arguments
    /// * `token` - JWT token string
    ///
    /// # Example
    /// ```
    /// let user_id = jwt_service.extract_user_id_unsafe(&token)?;
    /// log::debug!("Request from user {}", user_id);
    /// ```
    pub fn extract_user_id_unsafe(&self, token: &str) -> Result<u64> {
        // Decode without validation (unsafe!)
        let mut validation = Validation::new(Algorithm::HS256);
        validation.insecure_disable_signature_validation();
        validation.validate_exp = false;

        let token_data = decode::<Claims>(token, &self.decoding_key, &validation)
            .context("Failed to decode token")?;

        Ok(token_data.claims.user_id)
    }
}

/// Create a token blacklist for revoked tokens
///
/// Stores revoked token JTIs in memory. For production use,
/// this should be backed by Redis or similar persistent store.
#[derive(Debug)]
struct RevokedTokenInfo {
    /// When the token expires (from original JWT)
    expiry_time: u64,
    /// When the token was added to the blacklist (for cleanup purposes)
    blacklisted_at: u64,
}

pub struct TokenBlacklist {
    // Store tokens with their original expiry time and when they were blacklisted
    revoked_tokens:
        std::sync::Arc<tokio::sync::RwLock<std::collections::HashMap<String, RevokedTokenInfo>>>,
}

impl TokenBlacklist {
    pub fn new() -> Self {
        Self {
            revoked_tokens: std::sync::Arc::new(tokio::sync::RwLock::new(
                std::collections::HashMap::new(),
            )),
        }
    }

    /// Revoke a token by its JTI
    pub async fn revoke_token(&self, jti: &str) -> Result<()> {
        // In a real implementation, we'd have access to the full token information
        // For this implementation, we'll use a placeholder for expiry time and track when it was blacklisted
        // The original expiry time should come from the token, but for this implementation we use u64::MAX
        let current_time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();

        let token_info = RevokedTokenInfo {
            expiry_time: u64::MAX, // Placeholder - would come from actual token expiry
            blacklisted_at: current_time,
        };

        let mut blacklist = self.revoked_tokens.write().await;
        blacklist.insert(jti.to_string(), token_info);
        Ok(())
    }

    /// Check if token is revoked
    pub async fn is_revoked(&self, jti: &str) -> Result<bool> {
        let blacklist = self.revoked_tokens.read().await;
        // Check if token exists and hasn't expired yet (hasn't passed its original expiry timestamp)
        match blacklist.get(jti) {
            Some(token_info) => {
                let current_time = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_secs();

                // Token is revoked if it's in the blacklist and hasn't expired yet
                // (based on its original expiry time from the JWT)
                Ok(current_time <= token_info.expiry_time)
            }
            None => Ok(false), // Token is not in the blacklist
        }
    }

    /// Clear expired tokens from blacklist
    ///
    /// Should be called periodically to prevent memory growth.
    /// Tokens older than max_age_seconds are removed.
    pub async fn cleanup_expired(&self, max_age_seconds: u64) -> Result<()> {
        let current_time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();

        let mut blacklist = self.revoked_tokens.write().await;

        // For this implementation, we'll remove tokens that were blacklisted more than max_age_seconds ago
        // (This is different from the original JWT expiration, but serves the same purpose of cleanup)
        blacklist.retain(|_, token_info| {
            // Keep tokens that were blacklisted less than max_age_seconds ago
            current_time - token_info.blacklisted_at < max_age_seconds
        });

        Ok(())
    }
}

impl Default for TokenBlacklist {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_and_validate_token() {
        let jwt_service = JwtService::new("test-secret-key-at-least-32-chars!").unwrap();

        let token = jwt_service.generate_token(123, "alice").unwrap();
        assert!(!token.is_empty());

        let claims = jwt_service.validate_token(&token).unwrap();
        assert_eq!(claims.user_id, 123);
        assert_eq!(claims.username, "alice");
    }

    #[test]
    fn test_token_expiration() {
        let jwt_service = JwtService::new("test-secret-key-at-least-32-chars!")
            .unwrap()
            .with_lifetime(1); // 1 second lifetime

        let token = jwt_service.generate_token(123, "alice").unwrap();

        // Should be valid immediately
        assert!(!jwt_service.is_token_expired(&token).unwrap());

        // Wait for expiration
        std::thread::sleep(std::time::Duration::from_secs(2));

        // Should be expired now
        assert!(jwt_service.is_token_expired(&token).unwrap());
    }

    #[test]
    fn test_invalid_token() {
        let jwt_service = JwtService::new("test-secret-key-at-least-32-chars!").unwrap();

        // Invalid token format
        let result = jwt_service.validate_token("invalid.token.format");
        assert!(result.is_err());

        // Tampered token (wrong signature)
        let token = jwt_service.generate_token(123, "alice").unwrap();
        let tampered = format!("{}x", token);
        let result = jwt_service.validate_token(&tampered);
        assert!(result.is_err());
    }

    #[test]
    fn test_different_secrets_fail_validation() {
        let jwt_service1 = JwtService::new("test-secret-key-at-least-32-chars!").unwrap();
        let jwt_service2 = JwtService::new("different-secret-at-least-32-chars!").unwrap();

        let token = jwt_service1.generate_token(123, "alice").unwrap();

        // Should fail validation with different secret
        let result = jwt_service2.validate_token(&token);
        assert!(result.is_err());
    }

    #[test]
    fn test_get_token_lifetime() {
        let jwt_service = JwtService::new("test-secret-key-at-least-32-chars!")
            .unwrap()
            .with_lifetime(3600); // 1 hour

        let token = jwt_service.generate_token(123, "alice").unwrap();
        let lifetime = jwt_service.get_token_lifetime(&token).unwrap();

        // Should be close to 3600 seconds (allowing for execution time)
        assert!(lifetime >= 3590 && lifetime <= 3600);
    }

    #[test]
    fn test_extract_user_id_unsafe() {
        let jwt_service = JwtService::new("test-secret-key-at-least-32-chars!").unwrap();

        let token = jwt_service.generate_token(456, "bob").unwrap();
        let user_id = jwt_service.extract_user_id_unsafe(&token).unwrap();

        assert_eq!(user_id, 456);
    }

    #[test]
    fn test_weak_secret_rejected() {
        // Secret too short
        let result = JwtService::new("short");
        assert!(result.is_err());

        // Secret exactly 32 chars should work
        let result = JwtService::new("12345678901234567890123456789012");
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_token_blacklist() {
        let jwt_service = JwtService::new("test-secret-key-at-least-32-chars!").unwrap();
        let blacklist = TokenBlacklist::new();

        let token = jwt_service.generate_token(123, "alice").unwrap();
        let claims = jwt_service.validate_token(&token).unwrap();

        // Token not revoked initially
        assert!(!blacklist.is_revoked(&claims.jti).await.unwrap());

        // Revoke token
        blacklist.revoke_token(&claims.jti).await.unwrap();

        // Token should be revoked now
        assert!(blacklist.is_revoked(&claims.jti).await.unwrap());
    }

    #[test]
    fn test_unique_jti() {
        let jwt_service = JwtService::new("test-secret-key-at-least-32-chars!").unwrap();

        let token1 = jwt_service.generate_token(123, "alice").unwrap();
        let token2 = jwt_service.generate_token(123, "alice").unwrap();

        let claims1 = jwt_service.validate_token(&token1).unwrap();
        let claims2 = jwt_service.validate_token(&token2).unwrap();

        // JTIs should be unique even for same user
        assert_ne!(claims1.jti, claims2.jti);
    }

    #[test]
    fn test_custom_lifetime() {
        let jwt_service = JwtService::new("test-secret-key-at-least-32-chars!")
            .unwrap()
            .with_lifetime(7200); // 2 hours

        let token = jwt_service.generate_token(123, "alice").unwrap();
        let claims = jwt_service.validate_token(&token).unwrap();

        let expected_exp = claims.iat + 7200;
        assert_eq!(claims.exp, expected_exp);
    }
}
