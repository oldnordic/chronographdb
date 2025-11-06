// User Management
//
// Provides user storage, creation, and retrieval.
// In production, this should be backed by a persistent database.
// For now, uses in-memory storage with eventual disk persistence.

use anyhow::{Result, Context};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// User entity
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    /// Unique user ID
    pub id: u64,

    /// Username (unique)
    pub username: String,

    /// Email address
    pub email: String,

    /// Argon2 password hash
    #[serde(skip_serializing)]
    pub password_hash: String,

    /// User status
    pub status: UserStatus,

    /// Account creation timestamp (Unix epoch seconds)
    pub created_at: u64,

    /// Last login timestamp (Unix epoch seconds)
    pub last_login_at: Option<u64>,

    /// Metadata (custom key-value pairs)
    pub metadata: HashMap<String, String>,
}

/// User account status
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UserStatus {
    /// Account is active and can authenticate
    Active,

    /// Account is suspended (cannot authenticate)
    Suspended,

    /// Account is pending email verification
    PendingVerification,

    /// Account has been deleted (soft delete)
    Deleted,
}

impl User {
    /// Create new user (used internally by UserStore)
    fn new(
        id: u64,
        username: impl Into<String>,
        email: impl Into<String>,
        password_hash: impl Into<String>,
    ) -> Self {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();

        Self {
            id,
            username: username.into(),
            email: email.into(),
            password_hash: password_hash.into(),
            status: UserStatus::Active,
            created_at: now,
            last_login_at: None,
            metadata: HashMap::new(),
        }
    }

    /// Check if user can authenticate
    pub fn can_authenticate(&self) -> bool {
        matches!(self.status, UserStatus::Active)
    }

    /// Update last login timestamp
    pub fn update_last_login(&mut self) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();

        self.last_login_at = Some(now);
    }

    /// Set user status
    pub fn set_status(&mut self, status: UserStatus) {
        self.status = status;
    }

    /// Add metadata
    pub fn add_metadata(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.metadata.insert(key.into(), value.into());
    }

    /// Get metadata
    pub fn get_metadata(&self, key: &str) -> Option<&String> {
        self.metadata.get(key)
    }
}

/// User storage (in-memory for now, should be persistent in production)
pub struct UserStore {
    users: HashMap<u64, User>,
    username_index: HashMap<String, u64>,
    email_index: HashMap<String, u64>,
    next_id: AtomicU64,
}

impl UserStore {
    /// Create new user store
    pub fn new() -> Self {
        Self {
            users: HashMap::new(),
            username_index: HashMap::new(),
            email_index: HashMap::new(),
            next_id: AtomicU64::new(1),
        }
    }

    /// Create new user
    ///
    /// # Errors
    /// Returns error if username or email already exists
    pub fn create_user(
        &mut self,
        username: &str,
        password_hash: &str,
        email: &str,
    ) -> Result<User> {
        // Validate username
        self.validate_username(username)?;

        // Validate email
        self.validate_email(email)?;

        // Check uniqueness
        if self.username_index.contains_key(username) {
            anyhow::bail!("Username '{}' already exists", username);
        }

        if self.email_index.contains_key(email) {
            anyhow::bail!("Email '{}' already registered", email);
        }

        // Generate ID
        let user_id = self.next_id.fetch_add(1, Ordering::SeqCst);

        // Create user
        let user = User::new(user_id, username, email, password_hash);

        // Store user
        self.users.insert(user_id, user.clone());
        self.username_index
            .insert(username.to_string(), user_id);
        self.email_index.insert(email.to_string(), user_id);

        Ok(user)
    }

    /// Get user by ID
    pub fn get_user_by_id(&self, user_id: u64) -> Result<User> {
        self.users
            .get(&user_id)
            .cloned()
            .context(format!("User with ID {} not found", user_id))
    }

    /// Get user by username
    pub fn get_user_by_username(&self, username: &str) -> Result<User> {
        let user_id = self
            .username_index
            .get(username)
            .context(format!("User '{}' not found", username))?;

        self.get_user_by_id(*user_id)
    }

    /// Get user by email
    pub fn get_user_by_email(&self, email: &str) -> Result<User> {
        let user_id = self
            .email_index
            .get(email)
            .context(format!("User with email '{}' not found", email))?;

        self.get_user_by_id(*user_id)
    }

    /// Update user
    pub fn update_user(&mut self, user: User) -> Result<()> {
        if !self.users.contains_key(&user.id) {
            anyhow::bail!("User with ID {} not found", user.id);
        }

        self.users.insert(user.id, user);
        Ok(())
    }

    /// Update user status
    pub fn update_user_status(&mut self, user_id: u64, status: UserStatus) -> Result<()> {
        let user = self
            .users
            .get_mut(&user_id)
            .context(format!("User with ID {} not found", user_id))?;

        user.set_status(status);
        Ok(())
    }

    /// Delete user (soft delete)
    pub fn delete_user(&mut self, user_id: u64) -> Result<()> {
        self.update_user_status(user_id, UserStatus::Deleted)
    }

    /// Update last login
    pub fn update_last_login(&mut self, user_id: u64) -> Result<()> {
        let user = self
            .users
            .get_mut(&user_id)
            .context(format!("User with ID {} not found", user_id))?;

        user.update_last_login();
        Ok(())
    }

    /// List all users (excluding deleted)
    pub fn list_users(&self) -> Vec<User> {
        self.users
            .values()
            .filter(|u| u.status != UserStatus::Deleted)
            .cloned()
            .collect()
    }

    /// List all users with specific status
    pub fn list_users_by_status(&self, status: UserStatus) -> Vec<User> {
        self.users
            .values()
            .filter(|u| u.status == status)
            .cloned()
            .collect()
    }

    /// Get user count
    pub fn count(&self) -> usize {
        self.users
            .values()
            .filter(|u| u.status != UserStatus::Deleted)
            .count()
    }

    /// Check if username exists
    pub fn username_exists(&self, username: &str) -> bool {
        self.username_index.contains_key(username)
    }

    /// Check if email exists
    pub fn email_exists(&self, email: &str) -> bool {
        self.email_index.contains_key(email)
    }

    /// Validate username format
    fn validate_username(&self, username: &str) -> Result<()> {
        if username.is_empty() {
            anyhow::bail!("Username cannot be empty");
        }

        if username.len() < 3 {
            anyhow::bail!("Username must be at least 3 characters long");
        }

        if username.len() > 32 {
            anyhow::bail!("Username must not exceed 32 characters");
        }

        // Only alphanumeric, underscore, and hyphen allowed
        if !username
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
        {
            anyhow::bail!("Username can only contain letters, numbers, underscore, and hyphen");
        }

        // Must start with letter or number
        if !username
            .chars()
            .next()
            .map(|c| c.is_alphanumeric())
            .unwrap_or(false)
        {
            anyhow::bail!("Username must start with a letter or number");
        }

        Ok(())
    }

    /// Validate email format (basic validation)
    fn validate_email(&self, email: &str) -> Result<()> {
        if email.is_empty() {
            anyhow::bail!("Email cannot be empty");
        }

        if !email.contains('@') {
            anyhow::bail!("Invalid email format");
        }

        let parts: Vec<&str> = email.split('@').collect();
        if parts.len() != 2 {
            anyhow::bail!("Invalid email format");
        }

        if parts[0].is_empty() || parts[1].is_empty() {
            anyhow::bail!("Invalid email format");
        }

        if !parts[1].contains('.') {
            anyhow::bail!("Invalid email domain");
        }

        Ok(())
    }
}

impl Default for UserStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_user() {
        let mut store = UserStore::new();

        let user = store
            .create_user("alice", "hash123", "alice@example.com")
            .unwrap();

        assert_eq!(user.username, "alice");
        assert_eq!(user.email, "alice@example.com");
        assert_eq!(user.password_hash, "hash123");
        assert_eq!(user.status, UserStatus::Active);
        assert!(user.can_authenticate());
    }

    #[test]
    fn test_duplicate_username() {
        let mut store = UserStore::new();

        store
            .create_user("alice", "hash1", "alice1@example.com")
            .unwrap();

        let result = store.create_user("alice", "hash2", "alice2@example.com");
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("already exists"));
    }

    #[test]
    fn test_duplicate_email() {
        let mut store = UserStore::new();

        store
            .create_user("alice", "hash1", "alice@example.com")
            .unwrap();

        let result = store.create_user("bob", "hash2", "alice@example.com");
        assert!(result.is_err());
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("already registered"));
    }

    #[test]
    fn test_get_user_by_username() {
        let mut store = UserStore::new();

        store
            .create_user("alice", "hash123", "alice@example.com")
            .unwrap();

        let user = store.get_user_by_username("alice").unwrap();
        assert_eq!(user.username, "alice");
    }

    #[test]
    fn test_get_user_by_email() {
        let mut store = UserStore::new();

        store
            .create_user("alice", "hash123", "alice@example.com")
            .unwrap();

        let user = store.get_user_by_email("alice@example.com").unwrap();
        assert_eq!(user.email, "alice@example.com");
    }

    #[test]
    fn test_update_user_status() {
        let mut store = UserStore::new();

        let user = store
            .create_user("alice", "hash123", "alice@example.com")
            .unwrap();

        store
            .update_user_status(user.id, UserStatus::Suspended)
            .unwrap();

        let updated_user = store.get_user_by_id(user.id).unwrap();
        assert_eq!(updated_user.status, UserStatus::Suspended);
        assert!(!updated_user.can_authenticate());
    }

    #[test]
    fn test_delete_user() {
        let mut store = UserStore::new();

        let user = store
            .create_user("alice", "hash123", "alice@example.com")
            .unwrap();

        store.delete_user(user.id).unwrap();

        let deleted_user = store.get_user_by_id(user.id).unwrap();
        assert_eq!(deleted_user.status, UserStatus::Deleted);

        // Deleted users shouldn't appear in list
        let users = store.list_users();
        assert_eq!(users.len(), 0);
    }

    #[test]
    fn test_list_users() {
        let mut store = UserStore::new();

        store
            .create_user("alice", "hash1", "alice@example.com")
            .unwrap();
        store
            .create_user("bob", "hash2", "bob@example.com")
            .unwrap();

        let users = store.list_users();
        assert_eq!(users.len(), 2);
    }

    #[test]
    fn test_list_users_by_status() {
        let mut store = UserStore::new();

        let user1 = store
            .create_user("alice", "hash1", "alice@example.com")
            .unwrap();
        store
            .create_user("bob", "hash2", "bob@example.com")
            .unwrap();

        store
            .update_user_status(user1.id, UserStatus::Suspended)
            .unwrap();

        let active_users = store.list_users_by_status(UserStatus::Active);
        let suspended_users = store.list_users_by_status(UserStatus::Suspended);

        assert_eq!(active_users.len(), 1);
        assert_eq!(suspended_users.len(), 1);
        assert_eq!(active_users[0].username, "bob");
        assert_eq!(suspended_users[0].username, "alice");
    }

    #[test]
    fn test_update_last_login() {
        let mut store = UserStore::new();

        let user = store
            .create_user("alice", "hash123", "alice@example.com")
            .unwrap();

        assert!(user.last_login_at.is_none());

        store.update_last_login(user.id).unwrap();

        let updated_user = store.get_user_by_id(user.id).unwrap();
        assert!(updated_user.last_login_at.is_some());
    }

    #[test]
    fn test_user_metadata() {
        let mut user = User::new(1, "alice", "alice@example.com", "hash123");

        user.add_metadata("role", "admin");
        user.add_metadata("department", "engineering");

        assert_eq!(user.get_metadata("role"), Some(&"admin".to_string()));
        assert_eq!(
            user.get_metadata("department"),
            Some(&"engineering".to_string())
        );
        assert_eq!(user.get_metadata("nonexistent"), None);
    }

    #[test]
    fn test_username_validation() {
        let store = UserStore::new();

        // Valid usernames
        assert!(store.validate_username("alice").is_ok());
        assert!(store.validate_username("user_123").is_ok());
        assert!(store.validate_username("test-user").is_ok());

        // Invalid usernames
        assert!(store.validate_username("").is_err()); // Empty
        assert!(store.validate_username("ab").is_err()); // Too short
        assert!(store.validate_username("a".repeat(33).as_str()).is_err()); // Too long
        assert!(store.validate_username("user@name").is_err()); // Invalid char
        assert!(store.validate_username("_username").is_err()); // Starts with underscore
    }

    #[test]
    fn test_email_validation() {
        let store = UserStore::new();

        // Valid emails
        assert!(store.validate_email("user@example.com").is_ok());
        assert!(store.validate_email("test.user@domain.co.uk").is_ok());

        // Invalid emails
        assert!(store.validate_email("").is_err()); // Empty
        assert!(store.validate_email("notanemail").is_err()); // No @
        assert!(store.validate_email("@example.com").is_err()); // Missing local
        assert!(store.validate_email("user@").is_err()); // Missing domain
        assert!(store.validate_email("user@domain").is_err()); // No TLD
    }

    #[test]
    fn test_count() {
        let mut store = UserStore::new();

        assert_eq!(store.count(), 0);

        store
            .create_user("alice", "hash1", "alice@example.com")
            .unwrap();
        assert_eq!(store.count(), 1);

        let user2 = store
            .create_user("bob", "hash2", "bob@example.com")
            .unwrap();
        assert_eq!(store.count(), 2);

        store.delete_user(user2.id).unwrap();
        assert_eq!(store.count(), 1); // Deleted users don't count
    }

    #[test]
    fn test_username_exists() {
        let mut store = UserStore::new();

        assert!(!store.username_exists("alice"));

        store
            .create_user("alice", "hash123", "alice@example.com")
            .unwrap();

        assert!(store.username_exists("alice"));
        assert!(!store.username_exists("bob"));
    }

    #[test]
    fn test_email_exists() {
        let mut store = UserStore::new();

        assert!(!store.email_exists("alice@example.com"));

        store
            .create_user("alice", "hash123", "alice@example.com")
            .unwrap();

        assert!(store.email_exists("alice@example.com"));
        assert!(!store.email_exists("bob@example.com"));
    }
}
