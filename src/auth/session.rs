// Session Management
//
// Manages user sessions with token tracking, expiration, and revocation.
// Sessions are stored in-memory; for production, use Redis or similar.

use anyhow::{Result, Context};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

/// User session
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    /// User ID
    pub user_id: u64,

    /// JWT token
    pub token: String,

    /// Session created timestamp (Unix epoch seconds)
    pub created_at: u64,

    /// Last activity timestamp (Unix epoch seconds)
    pub last_activity_at: u64,

    /// Session expiration timestamp (Unix epoch seconds)
    pub expires_at: u64,

    /// Client IP address (if available)
    pub client_ip: Option<String>,

    /// User agent (if available)
    pub user_agent: Option<String>,

    /// Session metadata
    pub metadata: HashMap<String, String>,
}

impl Session {
    /// Create new session
    pub fn new(user_id: u64, token: String, ttl_seconds: u64) -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();

        Self {
            user_id,
            token,
            created_at: now,
            last_activity_at: now,
            expires_at: now + ttl_seconds,
            client_ip: None,
            user_agent: None,
            metadata: HashMap::new(),
        }
    }

    /// Check if session is expired
    pub fn is_expired(&self) -> bool {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();

        now > self.expires_at
    }

    /// Update last activity timestamp
    pub fn update_activity(&mut self) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();

        self.last_activity_at = now;
    }

    /// Extend session expiration
    pub fn extend(&mut self, additional_seconds: u64) {
        self.expires_at += additional_seconds;
    }

    /// Get remaining lifetime in seconds
    pub fn remaining_lifetime(&self) -> u64 {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();

        self.expires_at.saturating_sub(now)
    }
}

/// Session manager
pub struct SessionManager {
    sessions: HashMap<u64, Vec<Session>>, // user_id -> sessions
    token_index: HashMap<String, u64>,    // token -> user_id
    default_ttl: u64,                      // Default session TTL in seconds
    max_sessions_per_user: usize,
}

impl SessionManager {
    /// Create new session manager
    pub fn new() -> Self {
        Self {
            sessions: HashMap::new(),
            token_index: HashMap::new(),
            default_ttl: 3600,      // 1 hour default
            max_sessions_per_user: 5, // Max 5 concurrent sessions per user
        }
    }

    /// Set default session TTL
    pub fn with_default_ttl(mut self, seconds: u64) -> Self {
        self.default_ttl = seconds;
        self
    }

    /// Set max sessions per user
    pub fn with_max_sessions_per_user(mut self, max: usize) -> Self {
        self.max_sessions_per_user = max;
        self
    }

    /// Create new session
    pub fn create_session(&mut self, user_id: u64, token: &str) -> Result<Session> {
        let session = Session::new(user_id, token.to_string(), self.default_ttl);

        // Get or create user sessions
        let user_sessions = self.sessions.entry(user_id).or_insert_with(Vec::new);

        // Enforce max sessions per user (remove oldest)
        if user_sessions.len() >= self.max_sessions_per_user {
            if let Some(oldest) = user_sessions.first() {
                self.token_index.remove(&oldest.token);
            }
            user_sessions.remove(0);
        }

        // Add session
        user_sessions.push(session.clone());
        self.token_index.insert(token.to_string(), user_id);

        Ok(session)
    }

    /// Get session by token
    pub fn get_session(&self, token: &str) -> Result<Session> {
        let user_id = self
            .token_index
            .get(token)
            .context("Session not found")?;

        let user_sessions = self
            .sessions
            .get(user_id)
            .context("User sessions not found")?;

        user_sessions
            .iter()
            .find(|s| s.token == token)
            .cloned()
            .context("Session not found")
    }

    /// Check if session is active (exists and not expired)
    pub fn is_session_active(&self, user_id: u64, token: &str) -> Result<bool> {
        match self.get_session(token) {
            Ok(session) => Ok(session.user_id == user_id && !session.is_expired()),
            Err(_) => Ok(false),
        }
    }

    /// Update session activity
    pub fn update_session_activity(&mut self, token: &str) -> Result<()> {
        let user_id = self
            .token_index
            .get(token)
            .context("Session not found")?;

        let user_sessions = self
            .sessions
            .get_mut(user_id)
            .context("User sessions not found")?;

        if let Some(session) = user_sessions.iter_mut().find(|s| s.token == token) {
            session.update_activity();
        }

        Ok(())
    }

    /// Revoke session (logout)
    pub fn revoke_session(&mut self, user_id: u64, token: &str) -> Result<()> {
        if let Some(user_sessions) = self.sessions.get_mut(&user_id) {
            user_sessions.retain(|s| s.token != token);
            self.token_index.remove(token);
        }

        Ok(())
    }

    /// Revoke all sessions for user
    pub fn revoke_all_user_sessions(&mut self, user_id: u64) -> Result<()> {
        if let Some(user_sessions) = self.sessions.remove(&user_id) {
            for session in user_sessions {
                self.token_index.remove(&session.token);
            }
        }

        Ok(())
    }

    /// Refresh session (replace old token with new token)
    pub fn refresh_session(&mut self, user_id: u64, old_token: &str, new_token: &str) -> Result<()> {
        // Get old session
        let old_session = self.get_session(old_token)?;

        if old_session.user_id != user_id {
            anyhow::bail!("Session user ID mismatch");
        }

        // Create new session with same expiration extension
        let remaining = old_session.remaining_lifetime();
        let mut new_session = Session::new(user_id, new_token.to_string(), remaining);
        new_session.client_ip = old_session.client_ip;
        new_session.user_agent = old_session.user_agent;
        new_session.metadata = old_session.metadata;

        // Remove old session
        self.revoke_session(user_id, old_token)?;

        // Add new session
        let user_sessions = self.sessions.entry(user_id).or_insert_with(Vec::new);
        user_sessions.push(new_session);
        self.token_index.insert(new_token.to_string(), user_id);

        Ok(())
    }

    /// Get all sessions for user
    pub fn get_user_sessions(&self, user_id: u64) -> Vec<Session> {
        self.sessions
            .get(&user_id)
            .cloned()
            .unwrap_or_default()
    }

    /// Get active sessions count for user
    pub fn get_active_session_count(&self, user_id: u64) -> usize {
        self.get_user_sessions(user_id)
            .iter()
            .filter(|s| !s.is_expired())
            .count()
    }

    /// Cleanup expired sessions
    ///
    /// Should be called periodically to prevent memory growth.
    /// Returns number of sessions cleaned up.
    pub fn cleanup_expired(&mut self) -> usize {
        let mut cleaned_count = 0;

        // Collect expired tokens
        let expired_tokens: Vec<String> = self
            .sessions
            .values()
            .flatten()
            .filter(|s| s.is_expired())
            .map(|s| s.token.clone())
            .collect();

        // Remove expired sessions
        for token in expired_tokens {
            if let Some(user_id) = self.token_index.remove(&token) {
                if let Some(user_sessions) = self.sessions.get_mut(&user_id) {
                    user_sessions.retain(|s| s.token != token);
                    cleaned_count += 1;

                    // Remove empty user entries
                    if user_sessions.is_empty() {
                        self.sessions.remove(&user_id);
                    }
                }
            }
        }

        cleaned_count
    }

    /// Get total session count
    pub fn total_session_count(&self) -> usize {
        self.sessions.values().map(|v| v.len()).sum()
    }

    /// Get active session count (across all users)
    pub fn total_active_session_count(&self) -> usize {
        self.sessions
            .values()
            .flatten()
            .filter(|s| !s.is_expired())
            .count()
    }
}

impl Default for SessionManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_session() {
        let mut manager = SessionManager::new();

        let session = manager.create_session(1, "token123").unwrap();

        assert_eq!(session.user_id, 1);
        assert_eq!(session.token, "token123");
        assert!(!session.is_expired());
    }

    #[test]
    fn test_get_session() {
        let mut manager = SessionManager::new();

        manager.create_session(1, "token123").unwrap();

        let session = manager.get_session("token123").unwrap();
        assert_eq!(session.user_id, 1);
    }

    #[test]
    fn test_session_expiration() {
        let mut manager = SessionManager::new().with_default_ttl(1); // 1 second TTL

        manager.create_session(1, "token123").unwrap();

        // Should be active immediately
        assert!(manager.is_session_active(1, "token123").unwrap());

        // Wait for expiration
        std::thread::sleep(std::time::Duration::from_secs(2));

        // Should be expired now
        assert!(!manager.is_session_active(1, "token123").unwrap());
    }

    #[test]
    fn test_revoke_session() {
        let mut manager = SessionManager::new();

        manager.create_session(1, "token123").unwrap();
        assert!(manager.is_session_active(1, "token123").unwrap());

        manager.revoke_session(1, "token123").unwrap();
        assert!(!manager.is_session_active(1, "token123").unwrap());
    }

    #[test]
    fn test_multiple_sessions_per_user() {
        let mut manager = SessionManager::new();

        manager.create_session(1, "token1").unwrap();
        manager.create_session(1, "token2").unwrap();
        manager.create_session(1, "token3").unwrap();

        let sessions = manager.get_user_sessions(1);
        assert_eq!(sessions.len(), 3);
    }

    #[test]
    fn test_max_sessions_per_user() {
        let mut manager = SessionManager::new().with_max_sessions_per_user(2);

        manager.create_session(1, "token1").unwrap();
        manager.create_session(1, "token2").unwrap();
        manager.create_session(1, "token3").unwrap(); // Should remove token1

        let sessions = manager.get_user_sessions(1);
        assert_eq!(sessions.len(), 2);

        // token1 should be removed
        assert!(manager.get_session("token1").is_err());
        // token2 and token3 should exist
        assert!(manager.get_session("token2").is_ok());
        assert!(manager.get_session("token3").is_ok());
    }

    #[test]
    fn test_revoke_all_user_sessions() {
        let mut manager = SessionManager::new();

        manager.create_session(1, "token1").unwrap();
        manager.create_session(1, "token2").unwrap();
        manager.create_session(2, "token3").unwrap();

        manager.revoke_all_user_sessions(1).unwrap();

        // User 1 sessions should be gone
        assert!(manager.get_session("token1").is_err());
        assert!(manager.get_session("token2").is_err());

        // User 2 session should still exist
        assert!(manager.get_session("token3").is_ok());
    }

    #[test]
    fn test_refresh_session() {
        let mut manager = SessionManager::new();

        manager.create_session(1, "old_token").unwrap();

        manager
            .refresh_session(1, "old_token", "new_token")
            .unwrap();

        // Old token should be invalid
        assert!(manager.get_session("old_token").is_err());

        // New token should be valid
        assert!(manager.get_session("new_token").is_ok());
    }

    #[test]
    fn test_update_session_activity() {
        let mut manager = SessionManager::new();

        manager.create_session(1, "token123").unwrap();

        let session_before = manager.get_session("token123").unwrap();
        let activity_before = session_before.last_activity_at;

        // Sleep for 1 second to ensure timestamp changes (system time resolution)
        std::thread::sleep(std::time::Duration::from_secs(1));

        manager.update_session_activity("token123").unwrap();

        let session_after = manager.get_session("token123").unwrap();
        let activity_after = session_after.last_activity_at;

        assert!(activity_after > activity_before);
    }

    #[test]
    fn test_cleanup_expired() {
        let mut manager = SessionManager::new().with_default_ttl(1); // 1 second TTL

        manager.create_session(1, "token1").unwrap();
        manager.create_session(2, "token2").unwrap();

        assert_eq!(manager.total_session_count(), 2);

        // Wait for expiration
        std::thread::sleep(std::time::Duration::from_secs(2));

        let cleaned = manager.cleanup_expired();

        assert_eq!(cleaned, 2);
        assert_eq!(manager.total_session_count(), 0);
    }

    #[test]
    fn test_session_counts() {
        let mut manager = SessionManager::new();

        manager.create_session(1, "token1").unwrap();
        manager.create_session(1, "token2").unwrap();
        manager.create_session(2, "token3").unwrap();

        assert_eq!(manager.total_session_count(), 3);
        assert_eq!(manager.get_active_session_count(1), 2);
        assert_eq!(manager.get_active_session_count(2), 1);
        assert_eq!(manager.total_active_session_count(), 3);
    }

    #[test]
    fn test_session_remaining_lifetime() {
        let mut manager = SessionManager::new().with_default_ttl(3600);

        let session = manager.create_session(1, "token123").unwrap();

        let remaining = session.remaining_lifetime();

        // Should be close to 3600 seconds (allowing for execution time)
        assert!(remaining >= 3590 && remaining <= 3600);
    }

    #[test]
    fn test_session_metadata() {
        let mut session = Session::new(1, "token123".to_string(), 3600);

        session.client_ip = Some("192.168.1.1".to_string());
        session.user_agent = Some("Mozilla/5.0".to_string());
        session
            .metadata
            .insert("device".to_string(), "mobile".to_string());

        assert_eq!(session.client_ip, Some("192.168.1.1".to_string()));
        assert_eq!(session.user_agent, Some("Mozilla/5.0".to_string()));
        assert_eq!(
            session.metadata.get("device"),
            Some(&"mobile".to_string())
        );
    }

    #[test]
    fn test_extend_session() {
        let mut session = Session::new(1, "token123".to_string(), 3600);

        let original_expiry = session.expires_at;

        session.extend(1800); // Add 30 minutes

        assert_eq!(session.expires_at, original_expiry + 1800);
    }
}
