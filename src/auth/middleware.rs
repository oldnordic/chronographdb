// Authentication Middleware
//
// Provides middleware for validating JWT tokens and checking permissions.
// Can be used with web frameworks like Axum, Actix-web, or Rocket.
//
// This is a framework-agnostic implementation that can be adapted
// to any web framework's middleware system.

use crate::auth::{rbac::Permission, AuthManager};
use anyhow::{Context, Result};
use std::sync::Arc;

/// Authentication result from middleware
#[derive(Debug, Clone)]
pub struct AuthContext {
    /// Authenticated user ID
    pub user_id: u64,

    /// Username
    pub username: String,

    /// User roles
    pub roles: Vec<String>,

    /// User permissions
    pub permissions: Vec<Permission>,

    /// Original token (for session updates)
    pub token: String,
}

/// Authentication middleware
pub struct AuthMiddleware {
    auth_manager: Arc<AuthManager>,
}

impl AuthMiddleware {
    /// Create new authentication middleware
    pub fn new(auth_manager: Arc<AuthManager>) -> Self {
        Self { auth_manager }
    }

    /// Extract token from Authorization header
    ///
    /// Supports formats:
    /// - "Bearer <token>"
    /// - "<token>"
    pub fn extract_token_from_header(auth_header: &str) -> Result<String> {
        if auth_header.starts_with("Bearer ") {
            Ok(auth_header["Bearer ".len()..].to_string())
        } else {
            Ok(auth_header.to_string())
        }
    }

    /// Validate request and return auth context
    ///
    /// This is the main middleware function that should be called
    /// for each authenticated request.
    ///
    /// # Example
    /// ```
    /// async fn handler(auth_header: Option<String>) -> Result<Response> {
    ///     let middleware = AuthMiddleware::new(auth_manager);
    ///     let auth_ctx = middleware.authenticate(&auth_header.unwrap_or_default()).await?;
    ///     // Use auth_ctx.user_id, auth_ctx.permissions, etc.
    ///     Ok(Response::ok())
    /// }
    /// ```
    pub async fn authenticate(&self, auth_header: &str) -> Result<AuthContext> {
        // Extract token
        let token = Self::extract_token_from_header(auth_header)
            .context("Failed to extract token from header")?;

        // Validate token
        let user_id = self
            .auth_manager
            .validate_token(&token)
            .await
            .context("Token validation failed")?;

        // Get user info
        let user = self
            .auth_manager
            .get_user(user_id)
            .await
            .context("User not found")?;

        // Get roles and permissions
        let roles = self
            .auth_manager
            .get_user_roles(user_id)
            .await
            .context("Failed to get user roles")?;

        let permissions = self
            .auth_manager
            .get_user_permissions(user_id)
            .await
            .context("Failed to get user permissions")?;

        Ok(AuthContext {
            user_id,
            username: user.username,
            roles,
            permissions,
            token,
        })
    }

    /// Authenticate and check permission
    ///
    /// Convenience method that both authenticates and checks permission.
    ///
    /// # Example
    /// ```
    /// let auth_ctx = middleware.authenticate_with_permission(
    ///     &auth_header,
    ///     "nodes",
    ///     "create"
    /// ).await?;
    /// ```
    pub async fn authenticate_with_permission(
        &self,
        auth_header: &str,
        resource: &str,
        action: &str,
    ) -> Result<AuthContext> {
        let auth_ctx = self.authenticate(auth_header).await?;

        if !self
            .auth_manager
            .check_permission(auth_ctx.user_id, resource, action)
            .await?
        {
            anyhow::bail!(
                "User {} does not have permission {}:{}",
                auth_ctx.username,
                resource,
                action
            );
        }

        Ok(auth_ctx)
    }

    /// Authenticate and check role
    ///
    /// Convenience method that checks if user has a specific role.
    ///
    /// # Example
    /// ```
    /// let auth_ctx = middleware.authenticate_with_role(&auth_header, "admin").await?;
    /// ```
    pub async fn authenticate_with_role(
        &self,
        auth_header: &str,
        required_role: &str,
    ) -> Result<AuthContext> {
        let auth_ctx = self.authenticate(auth_header).await?;

        if !auth_ctx.roles.contains(&required_role.to_string()) {
            anyhow::bail!(
                "User {} does not have role '{}'",
                auth_ctx.username,
                required_role
            );
        }

        Ok(auth_ctx)
    }

    /// Authenticate and check any of multiple roles
    ///
    /// Returns success if user has ANY of the specified roles.
    ///
    /// # Example
    /// ```
    /// let auth_ctx = middleware.authenticate_with_any_role(
    ///     &auth_header,
    ///     &["admin", "editor"]
    /// ).await?;
    /// ```
    pub async fn authenticate_with_any_role(
        &self,
        auth_header: &str,
        required_roles: &[&str],
    ) -> Result<AuthContext> {
        let auth_ctx = self.authenticate(auth_header).await?;

        let has_any_role = required_roles
            .iter()
            .any(|role| auth_ctx.roles.contains(&role.to_string()));

        if !has_any_role {
            anyhow::bail!(
                "User {} does not have any of roles: {:?}",
                auth_ctx.username,
                required_roles
            );
        }

        Ok(auth_ctx)
    }

    /// Authenticate and check all of multiple roles
    ///
    /// Returns success only if user has ALL specified roles.
    ///
    /// # Example
    /// ```
    /// let auth_ctx = middleware.authenticate_with_all_roles(
    ///     &auth_header,
    ///     &["admin", "superuser"]
    /// ).await?;
    /// ```
    pub async fn authenticate_with_all_roles(
        &self,
        auth_header: &str,
        required_roles: &[&str],
    ) -> Result<AuthContext> {
        let auth_ctx = self.authenticate(auth_header).await?;

        let has_all_roles = required_roles
            .iter()
            .all(|role| auth_ctx.roles.contains(&role.to_string()));

        if !has_all_roles {
            anyhow::bail!(
                "User {} does not have all of roles: {:?}",
                auth_ctx.username,
                required_roles
            );
        }

        Ok(auth_ctx)
    }

    /// Optional authentication (returns None if no token provided)
    ///
    /// Useful for endpoints that can work both authenticated and unauthenticated.
    ///
    /// # Example
    /// ```
    /// let auth_ctx = middleware.optional_authenticate(&auth_header).await?;
    /// if let Some(ctx) = auth_ctx {
    ///     // Authenticated request
    /// } else {
    ///     // Anonymous request
    /// }
    /// ```
    pub async fn optional_authenticate(&self, auth_header: &str) -> Result<Option<AuthContext>> {
        if auth_header.is_empty() {
            return Ok(None);
        }

        match self.authenticate(auth_header).await {
            Ok(ctx) => Ok(Some(ctx)),
            Err(_) => Ok(None), // Invalid token treated as anonymous
        }
    }
}

/// Helper function to check if auth context has permission
impl AuthContext {
    /// Check if user has specific permission
    pub fn has_permission(&self, resource: &str, action: &str) -> bool {
        let required_perm = Permission::new(resource, action);
        self.permissions.iter().any(|p| p.matches(&required_perm))
    }

    /// Check if user has role
    pub fn has_role(&self, role: &str) -> bool {
        self.roles.contains(&role.to_string())
    }

    /// Check if user has any of the specified roles
    pub fn has_any_role(&self, roles: &[&str]) -> bool {
        roles.iter().any(|r| self.has_role(r))
    }

    /// Check if user has all of the specified roles
    pub fn has_all_roles(&self, roles: &[&str]) -> bool {
        roles.iter().all(|r| self.has_role(r))
    }

    /// Check if user is admin
    pub fn is_admin(&self) -> bool {
        self.has_role("admin")
    }
}

/// Rate limiting for authentication attempts
///
/// Prevents brute-force attacks by limiting authentication attempts.
/// Stores attempts in memory; for production, use Redis.
pub struct RateLimiter {
    attempts: Arc<tokio::sync::RwLock<std::collections::HashMap<String, Vec<u64>>>>,
    max_attempts: usize,
    window_seconds: u64,
}

impl RateLimiter {
    /// Create new rate limiter
    ///
    /// # Arguments
    /// * `max_attempts` - Maximum attempts within window
    /// * `window_seconds` - Time window in seconds
    ///
    /// # Example
    /// ```
    /// let limiter = RateLimiter::new(5, 300); // 5 attempts per 5 minutes
    /// ```
    pub fn new(max_attempts: usize, window_seconds: u64) -> Self {
        Self {
            attempts: Arc::new(tokio::sync::RwLock::new(std::collections::HashMap::new())),
            max_attempts,
            window_seconds,
        }
    }

    /// Check if identifier is rate limited
    ///
    /// Returns true if rate limit is exceeded.
    ///
    /// # Arguments
    /// * `identifier` - Unique identifier (e.g., IP address, username)
    pub async fn is_limited(&self, identifier: &str) -> bool {
        let mut attempts = self.attempts.write().await;

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();

        // Get or create attempt list
        let attempt_list = attempts
            .entry(identifier.to_string())
            .or_insert_with(Vec::new);

        // Remove old attempts outside window
        attempt_list.retain(|&timestamp| now - timestamp < self.window_seconds);

        // Check if limit exceeded
        attempt_list.len() >= self.max_attempts
    }

    /// Record authentication attempt
    ///
    /// # Arguments
    /// * `identifier` - Unique identifier (e.g., IP address, username)
    pub async fn record_attempt(&self, identifier: &str) {
        let mut attempts = self.attempts.write().await;

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();

        let attempt_list = attempts
            .entry(identifier.to_string())
            .or_insert_with(Vec::new);
        attempt_list.push(now);
    }

    /// Clear attempts for identifier (e.g., after successful login)
    pub async fn clear_attempts(&self, identifier: &str) {
        let mut attempts = self.attempts.write().await;
        attempts.remove(identifier);
    }

    /// Get remaining attempts before rate limit
    pub async fn remaining_attempts(&self, identifier: &str) -> usize {
        let attempts = self.attempts.read().await;

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();

        if let Some(attempt_list) = attempts.get(identifier) {
            let recent_attempts = attempt_list
                .iter()
                .filter(|&&timestamp| now - timestamp < self.window_seconds)
                .count();

            self.max_attempts.saturating_sub(recent_attempts)
        } else {
            self.max_attempts
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::AuthManager;

    #[tokio::test]
    async fn test_extract_token_from_header() {
        // Bearer format
        let token = AuthMiddleware::extract_token_from_header("Bearer abc123").unwrap();
        assert_eq!(token, "abc123");

        // Plain format
        let token = AuthMiddleware::extract_token_from_header("xyz789").unwrap();
        assert_eq!(token, "xyz789");
    }

    #[tokio::test]
    async fn test_middleware_authenticate() {
        let auth_manager =
            Arc::new(AuthManager::new("test-secret-key-at-least-32-chars-long!").unwrap());
        auth_manager.rbac_engine.init_default_roles().await.unwrap();

        // Register and authenticate user
        auth_manager
            .register_user("alice", "Password123!", "alice@example.com")
            .await
            .unwrap();

        let token = auth_manager
            .authenticate("alice", "Password123!")
            .await
            .unwrap();

        // Test middleware
        let middleware = AuthMiddleware::new(auth_manager.clone());
        let auth_header = format!("Bearer {}", token);

        let auth_ctx = middleware.authenticate(&auth_header).await.unwrap();

        assert_eq!(auth_ctx.username, "alice");
        assert!(auth_ctx.roles.contains(&"user".to_string()));
    }

    #[tokio::test]
    async fn test_middleware_with_permission() {
        let auth_manager =
            Arc::new(AuthManager::new("test-secret-key-at-least-32-chars-long!").unwrap());
        auth_manager.rbac_engine.init_default_roles().await.unwrap();

        let user = auth_manager
            .register_user("alice", "Password123!", "alice@example.com")
            .await
            .unwrap();

        auth_manager.assign_role(user.id, "admin").await.unwrap();

        let token = auth_manager
            .authenticate("alice", "Password123!")
            .await
            .unwrap();

        let middleware = AuthMiddleware::new(auth_manager.clone());
        let auth_header = format!("Bearer {}", token);

        // Admin should have permission
        let result = middleware
            .authenticate_with_permission(&auth_header, "users", "delete")
            .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_middleware_with_role() {
        let auth_manager =
            Arc::new(AuthManager::new("test-secret-key-at-least-32-chars-long!").unwrap());
        auth_manager.rbac_engine.init_default_roles().await.unwrap();

        let user = auth_manager
            .register_user("alice", "Password123!", "alice@example.com")
            .await
            .unwrap();

        auth_manager.assign_role(user.id, "editor").await.unwrap();

        let token = auth_manager
            .authenticate("alice", "Password123!")
            .await
            .unwrap();

        let middleware = AuthMiddleware::new(auth_manager.clone());
        let auth_header = format!("Bearer {}", token);

        // Should have editor role
        let result = middleware
            .authenticate_with_role(&auth_header, "editor")
            .await;

        assert!(result.is_ok());

        // Should not have admin role
        let result = middleware
            .authenticate_with_role(&auth_header, "admin")
            .await;

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_auth_context_helpers() {
        let auth_manager =
            Arc::new(AuthManager::new("test-secret-key-at-least-32-chars-long!").unwrap());
        auth_manager.rbac_engine.init_default_roles().await.unwrap();

        let user = auth_manager
            .register_user("alice", "Password123!", "alice@example.com")
            .await
            .unwrap();

        auth_manager.assign_role(user.id, "admin").await.unwrap();

        let token = auth_manager
            .authenticate("alice", "Password123!")
            .await
            .unwrap();

        let middleware = AuthMiddleware::new(auth_manager.clone());
        let auth_header = format!("Bearer {}", token);

        let auth_ctx = middleware.authenticate(&auth_header).await.unwrap();

        assert!(auth_ctx.is_admin());
        assert!(auth_ctx.has_role("admin"));
        assert!(auth_ctx.has_any_role(&["admin", "editor"]));
        assert!(auth_ctx.has_permission("users", "delete"));
    }

    #[tokio::test]
    async fn test_optional_authenticate() {
        let auth_manager =
            Arc::new(AuthManager::new("test-secret-key-at-least-32-chars-long!").unwrap());
        auth_manager.rbac_engine.init_default_roles().await.unwrap();
        let middleware = AuthMiddleware::new(auth_manager.clone());

        // Empty header should return None
        let result = middleware.optional_authenticate("").await.unwrap();
        assert!(result.is_none());

        // Invalid token should return None
        let result = middleware
            .optional_authenticate("invalid_token")
            .await
            .unwrap();
        assert!(result.is_none());
    }

    #[tokio::test]
    async fn test_rate_limiter() {
        let limiter = RateLimiter::new(3, 10); // 3 attempts per 10 seconds

        // First 3 attempts should succeed
        assert!(!limiter.is_limited("user1").await);
        limiter.record_attempt("user1").await;

        assert!(!limiter.is_limited("user1").await);
        limiter.record_attempt("user1").await;

        assert!(!limiter.is_limited("user1").await);
        limiter.record_attempt("user1").await;

        // 4th attempt should be limited
        assert!(limiter.is_limited("user1").await);

        // Different user should not be limited
        assert!(!limiter.is_limited("user2").await);
    }

    #[tokio::test]
    async fn test_rate_limiter_cleanup() {
        let limiter = RateLimiter::new(2, 1); // 2 attempts per 1 second

        limiter.record_attempt("user1").await;
        limiter.record_attempt("user1").await;

        // Should be limited
        assert!(limiter.is_limited("user1").await);

        // Wait for window to expire
        tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;

        // Should not be limited anymore
        assert!(!limiter.is_limited("user1").await);
    }

    #[tokio::test]
    async fn test_rate_limiter_clear() {
        let limiter = RateLimiter::new(2, 60);

        limiter.record_attempt("user1").await;
        limiter.record_attempt("user1").await;

        assert!(limiter.is_limited("user1").await);

        // Clear attempts
        limiter.clear_attempts("user1").await;

        // Should not be limited anymore
        assert!(!limiter.is_limited("user1").await);
    }

    #[tokio::test]
    async fn test_rate_limiter_remaining() {
        let limiter = RateLimiter::new(5, 60); // 5 attempts per minute

        assert_eq!(limiter.remaining_attempts("user1").await, 5);

        limiter.record_attempt("user1").await;
        assert_eq!(limiter.remaining_attempts("user1").await, 4);

        limiter.record_attempt("user1").await;
        assert_eq!(limiter.remaining_attempts("user1").await, 3);
    }
}
