// Authentication and Authorization Module
//
// Provides comprehensive authentication and RBAC (Role-Based Access Control) system
// with JWT tokens, Argon2 password hashing, and async tokio support.
//
// Architecture:
// - password.rs: Argon2 password hashing with secure defaults
// - jwt.rs: JWT token generation, validation, refresh
// - rbac.rs: Role-Based Access Control with permissions
// - user.rs: User management and storage
// - middleware.rs: Authentication middleware for request validation
// - session.rs: Session management with expiration

pub mod password;
pub mod jwt;
pub mod rbac;
pub mod user;
pub mod middleware;
pub mod session;

use anyhow::{Result, Context};
use std::sync::Arc;
use tokio::sync::RwLock;

/// Authentication Manager - Main entry point for auth operations
pub struct AuthManager {
    user_store: Arc<RwLock<user::UserStore>>,
    jwt_service: Arc<jwt::JwtService>,
    rbac_engine: Arc<rbac::RbacEngine>,
    session_manager: Arc<RwLock<session::SessionManager>>,
}

impl AuthManager {
    /// Create new authentication manager
    pub fn new(jwt_secret: &str) -> Result<Self> {
        Ok(Self {
            user_store: Arc::new(RwLock::new(user::UserStore::new())),
            jwt_service: Arc::new(jwt::JwtService::new(jwt_secret)?),
            rbac_engine: Arc::new(rbac::RbacEngine::new()),
            session_manager: Arc::new(RwLock::new(session::SessionManager::new())),
        })
    }

    /// Register new user with password
    pub async fn register_user(
        &self,
        username: &str,
        password: &str,
        email: &str,
    ) -> Result<user::User> {
        // Hash password using Argon2
        let password_hash = password::hash_password(password)
            .await
            .context("Failed to hash password")?;

        // Create user
        let mut store = self.user_store.write().await;
        let user = store.create_user(username, &password_hash, email)?;
        drop(store); // Release write lock before async call

        // Assign default role
        self.rbac_engine.assign_role_to_user_async(user.id, "user").await?;

        Ok(user)
    }

    /// Authenticate user and return JWT token
    pub async fn authenticate(
        &self,
        username: &str,
        password: &str,
    ) -> Result<String> {
        // Get user
        let store = self.user_store.read().await;
        let user = store.get_user_by_username(username)
            .context("User not found")?;

        // Verify password
        let valid = password::verify_password(password, &user.password_hash)
            .await
            .context("Failed to verify password")?;

        if !valid {
            anyhow::bail!("Invalid password");
        }

        // Generate JWT token
        let token = self.jwt_service.generate_token(user.id, username)?;

        // Create session
        let mut session_mgr = self.session_manager.write().await;
        session_mgr.create_session(user.id, &token)?;

        Ok(token)
    }

    /// Validate JWT token and return user ID
    pub async fn validate_token(&self, token: &str) -> Result<u64> {
        // Validate JWT
        let claims = self.jwt_service.validate_token(token)?;

        // Check session is still active
        let session_mgr = self.session_manager.read().await;
        if !session_mgr.is_session_active(claims.user_id, token)? {
            anyhow::bail!("Session expired or invalid");
        }

        Ok(claims.user_id)
    }

    /// Check if user has permission for resource/action (async version)
    pub async fn check_permission(
        &self,
        user_id: u64,
        resource: &str,
        action: &str,
    ) -> Result<bool> {
        self.rbac_engine.check_permission_async(user_id, resource, action).await
    }

    /// Assign role to user (async version)
    pub async fn assign_role(&self, user_id: u64, role: &str) -> Result<()> {
        self.rbac_engine.assign_role_to_user_async(user_id, role).await
    }

    /// Revoke user session (logout)
    pub async fn logout(&self, user_id: u64, token: &str) -> Result<()> {
        let mut session_mgr = self.session_manager.write().await;
        session_mgr.revoke_session(user_id, token)
    }

    /// Refresh JWT token (extend session)
    pub async fn refresh_token(&self, old_token: &str) -> Result<String> {
        // Validate old token
        let claims = self.jwt_service.validate_token(old_token)?;

        // Generate new token
        let store = self.user_store.read().await;
        let user = store.get_user_by_id(claims.user_id)?;
        let new_token = self.jwt_service.generate_token(user.id, &user.username)?;

        // Update session
        let mut session_mgr = self.session_manager.write().await;
        session_mgr.refresh_session(claims.user_id, old_token, &new_token)?;

        Ok(new_token)
    }

    /// Get user by ID
    pub async fn get_user(&self, user_id: u64) -> Result<user::User> {
        let store = self.user_store.read().await;
        store.get_user_by_id(user_id)
    }

    /// Get all roles for user (async version)
    pub async fn get_user_roles(&self, user_id: u64) -> Result<Vec<String>> {
        self.rbac_engine.get_user_roles_async(user_id).await
    }

    /// Get all permissions for user (via roles) (async version)
    pub async fn get_user_permissions(&self, user_id: u64) -> Result<Vec<rbac::Permission>> {
        self.rbac_engine.get_user_permissions_async(user_id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_register_and_authenticate() {
        let auth = AuthManager::new("test-secret-key-min-32-chars-long!").unwrap();
        auth.rbac_engine.init_default_roles().await.unwrap();

        // Register user
        let user = auth
            .register_user("testuser", "password123", "test@example.com")
            .await
            .unwrap();

        assert_eq!(user.username, "testuser");
        assert_eq!(user.email, "test@example.com");

        // Authenticate
        let token = auth
            .authenticate("testuser", "password123")
            .await
            .unwrap();

        assert!(!token.is_empty());

        // Validate token
        let user_id = auth.validate_token(&token).await.unwrap();
        assert_eq!(user_id, user.id);
    }

    #[tokio::test]
    async fn test_invalid_password() {
        let auth = AuthManager::new("test-secret-key-min-32-chars-long!").unwrap();
        auth.rbac_engine.init_default_roles().await.unwrap();

        auth.register_user("testuser", "password123", "test@example.com")
            .await
            .unwrap();

        // Wrong password
        let result = auth.authenticate("testuser", "wrongpassword").await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_rbac_permissions() {
        let auth = AuthManager::new("test-secret-key-min-32-chars-long!").unwrap();
        auth.rbac_engine.init_default_roles().await.unwrap();

        let user = auth
            .register_user("testuser", "password123", "test@example.com")
            .await
            .unwrap();

        // Assign admin role
        auth.assign_role(user.id, "admin").await.unwrap();

        // Check permissions
        let has_perm = auth
            .check_permission(user.id, "users", "create")
            .await
            .unwrap();

        assert!(has_perm);
    }

    #[tokio::test]
    async fn test_logout() {
        let auth = AuthManager::new("test-secret-key-min-32-chars-long!").unwrap();
        auth.rbac_engine.init_default_roles().await.unwrap();

        let user = auth
            .register_user("testuser", "password123", "test@example.com")
            .await
            .unwrap();

        let token = auth
            .authenticate("testuser", "password123")
            .await
            .unwrap();

        // Logout
        auth.logout(user.id, &token).await.unwrap();

        // Token should be invalid after logout
        let result = auth.validate_token(&token).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_token_refresh() {
        let auth = AuthManager::new("test-secret-key-min-32-chars-long!").unwrap();
        auth.rbac_engine.init_default_roles().await.unwrap();

        auth.register_user("testuser", "password123", "test@example.com")
            .await
            .unwrap();

        let old_token = auth
            .authenticate("testuser", "password123")
            .await
            .unwrap();

        // Refresh token
        let new_token = auth.refresh_token(&old_token).await.unwrap();

        assert_ne!(old_token, new_token);
        assert!(auth.validate_token(&new_token).await.is_ok());
    }
}
