// Role-Based Access Control (RBAC) Engine
//
// Implements a flexible RBAC system with:
// - Roles: Named collections of permissions
// - Permissions: Resource-action pairs (e.g., "users:create")
// - User-Role assignments: Multiple roles per user
// - Role inheritance: Roles can inherit from other roles
//
// Permission Format: "resource:action"
// Examples: "users:create", "nodes:read", "edges:delete", "*:*" (admin)

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Permission represents an allowed action on a resource
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Permission {
    /// Resource name (e.g., "users", "nodes", "edges")
    pub resource: String,

    /// Action name (e.g., "create", "read", "update", "delete")
    pub action: String,
}

impl Permission {
    pub fn new(resource: impl Into<String>, action: impl Into<String>) -> Self {
        Self {
            resource: resource.into(),
            action: action.into(),
        }
    }

    /// Parse permission from string format "resource:action"
    pub fn parse_permission(perm: &str) -> Result<Self> {
        let parts: Vec<&str> = perm.split(':').collect();
        if parts.len() != 2 {
            anyhow::bail!("Invalid permission format. Expected 'resource:action', got '{perm}'");
        }

        Ok(Self {
            resource: parts[0].to_string(),
            action: parts[1].to_string(),
        })
    }

    /// Check if this permission matches another (supports wildcards)
    pub fn matches(&self, other: &Permission) -> bool {
        let resource_match = self.resource == "*" || self.resource == other.resource;
        let action_match = self.action == "*" || self.action == other.action;
        resource_match && action_match
    }
}

impl std::fmt::Display for Permission {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.resource, self.action)
    }
}

/// Role represents a named collection of permissions
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Role {
    /// Role name (e.g., "admin", "user", "guest")
    pub name: String,

    /// Description of the role
    pub description: String,

    /// Permissions granted by this role
    pub permissions: HashSet<Permission>,

    /// Roles this role inherits from
    pub inherits_from: Vec<String>,
}

impl Role {
    pub fn new(name: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            permissions: HashSet::new(),
            inherits_from: Vec::new(),
        }
    }

    /// Add permission to role
    pub fn add_permission(&mut self, permission: Permission) {
        self.permissions.insert(permission);
    }

    /// Add permission from string format
    pub fn add_permission_str(&mut self, perm: &str) -> Result<()> {
        let permission = Permission::parse_permission(perm)?;
        self.add_permission(permission);
        Ok(())
    }

    /// Add role inheritance
    pub fn add_inheritance(&mut self, role_name: impl Into<String>) {
        self.inherits_from.push(role_name.into());
    }
}

/// RBAC Engine for managing roles, permissions, and user assignments
#[derive(Clone)]
pub struct RbacEngine {
    roles: Arc<tokio::sync::RwLock<HashMap<String, Role>>>,
    user_roles: Arc<tokio::sync::RwLock<HashMap<u64, HashSet<String>>>>,
}

impl RbacEngine {
    /// Create new RBAC engine with default roles
    pub fn new() -> Self {
        Self {
            roles: Arc::new(tokio::sync::RwLock::new(HashMap::new())),
            user_roles: Arc::new(tokio::sync::RwLock::new(HashMap::new())),
        }
    }

    /// Initialize default roles (must be called explicitly in async context)
    pub async fn init_default_roles(&self) -> Result<()> {
        self.create_default_roles().await
    }

    /// Create default system roles
    async fn create_default_roles(&self) -> Result<()> {
        // Admin role - full access
        let mut admin = Role::new("admin", "Administrator with full system access");
        admin.add_permission_str("*:*")?; // Wildcard permission
        self.create_role(admin).await?;

        // User role - basic access
        let mut user = Role::new("user", "Standard user with read access");
        user.add_permission_str("nodes:read")?;
        user.add_permission_str("edges:read")?;
        user.add_permission_str("query:execute")?;
        self.create_role(user).await?;

        // Editor role - read and write access
        let mut editor = Role::new("editor", "Editor with read/write access");
        editor.add_permission_str("nodes:read")?;
        editor.add_permission_str("nodes:create")?;
        editor.add_permission_str("nodes:update")?;
        editor.add_permission_str("edges:read")?;
        editor.add_permission_str("edges:create")?;
        editor.add_permission_str("edges:update")?;
        editor.add_permission_str("query:execute")?;
        self.create_role(editor).await?;

        // Guest role - very limited access
        let mut guest = Role::new("guest", "Guest user with minimal access");
        guest.add_permission_str("nodes:read")?;
        guest.add_permission_str("query:execute")?;
        self.create_role(guest).await?;

        Ok(())
    }

    /// Create a new role
    pub async fn create_role(&self, role: Role) -> Result<()> {
        let mut roles = self.roles.write().await;

        if roles.contains_key(&role.name) {
            anyhow::bail!("Role '{}' already exists", role.name);
        }

        roles.insert(role.name.clone(), role);
        Ok(())
    }

    /// Get role by name
    pub async fn get_role(&self, name: &str) -> Result<Role> {
        let roles = self.roles.read().await;
        roles
            .get(name)
            .cloned()
            .context(format!("Role '{name}' not found"))
    }

    /// Delete role
    pub async fn delete_role(&self, name: &str) -> Result<()> {
        let mut roles = self.roles.write().await;

        if !roles.contains_key(name) {
            anyhow::bail!("Role '{name}' does not exist");
        }

        // Don't allow deleting default roles
        if ["admin", "user", "editor", "guest"].contains(&name) {
            anyhow::bail!("Cannot delete default system role '{name}'");
        }

        roles.remove(name);
        Ok(())
    }

    /// List all roles
    pub async fn list_roles(&self) -> Result<Vec<Role>> {
        let roles = self.roles.read().await;
        Ok(roles.values().cloned().collect())
    }

    /// Assign role to user (async version)
    pub async fn assign_role_to_user_async(&self, user_id: u64, role_name: &str) -> Result<()> {
        let roles = self.roles.read().await;
        if !roles.contains_key(role_name) {
            anyhow::bail!("Role '{role_name}' does not exist");
        }

        let mut user_roles = self.user_roles.write().await;
        user_roles
            .entry(user_id)
            .or_insert_with(HashSet::new)
            .insert(role_name.to_string());

        Ok(())
    }

    /// Assign role to user (sync version that works outside async context)
    pub fn assign_role_to_user(&self, user_id: u64, role_name: &str) -> Result<()> {
        // Try to use current runtime if available, otherwise create one
        match tokio::runtime::Handle::try_current() {
            Ok(_) => {
                // Already in async context - this shouldn't be called
                anyhow::bail!("Use assign_role_to_user_async in async context")
            }
            Err(_) => {
                // No runtime, create one
                let rt = tokio::runtime::Runtime::new()?;
                rt.block_on(self.assign_role_to_user_async(user_id, role_name))
            }
        }
    }

    /// Remove role from user
    pub async fn remove_role_from_user(&self, user_id: u64, role_name: &str) -> Result<()> {
        let mut user_roles = self.user_roles.write().await;

        if let Some(roles) = user_roles.get_mut(&user_id) {
            roles.remove(role_name);
        }

        Ok(())
    }

    /// Get all roles assigned to user (async version)
    pub async fn get_user_roles_async(&self, user_id: u64) -> Result<Vec<String>> {
        let user_roles = self.user_roles.read().await;
        Ok(user_roles
            .get(&user_id)
            .map(|roles| roles.iter().cloned().collect())
            .unwrap_or_default())
    }

    /// Get all roles assigned to user (sync version)
    pub fn get_user_roles(&self, user_id: u64) -> Result<Vec<String>> {
        match tokio::runtime::Handle::try_current() {
            Ok(_) => anyhow::bail!("Use get_user_roles_async in async context"),
            Err(_) => {
                let rt = tokio::runtime::Runtime::new()?;
                rt.block_on(self.get_user_roles_async(user_id))
            }
        }
    }

    /// Get all permissions for user (including inherited) - async version
    pub async fn get_user_permissions_async(&self, user_id: u64) -> Result<Vec<Permission>> {
        let user_role_names = {
            let user_roles = self.user_roles.read().await;
            user_roles.get(&user_id).cloned().unwrap_or_default()
        };

        let roles_lock = self.roles.read().await;
        let mut all_permissions = HashSet::new();

        // Helper function to recursively collect permissions from a role and its ancestors
        fn collect_permissions_recursive(
            role_name: &str,
            roles_lock: &HashMap<String, Role>,
            all_permissions: &mut HashSet<Permission>,
            visited: &mut HashSet<String>,
        ) {
            if visited.contains(role_name) {
                // Avoid circular inheritance loops
                return;
            }

            if let Some(role) = roles_lock.get(role_name) {
                visited.insert(role_name.to_string());

                // Add direct permissions from this role
                all_permissions.extend(role.permissions.clone());

                // Recursively collect permissions from inherited roles
                for inherited_role_name in &role.inherits_from {
                    collect_permissions_recursive(
                        inherited_role_name,
                        roles_lock,
                        all_permissions,
                        visited,
                    );
                }
            }
        }

        // Iterate through all roles assigned to user
        for role_name in &user_role_names {
            let mut visited = HashSet::new(); // Track visited roles for this user's inheritance
            collect_permissions_recursive(
                role_name,
                &roles_lock,
                &mut all_permissions,
                &mut visited,
            );
        }

        Ok(all_permissions.into_iter().collect())
    }

    /// Get all permissions for user (sync version)
    pub fn get_user_permissions(&self, user_id: u64) -> Result<Vec<Permission>> {
        match tokio::runtime::Handle::try_current() {
            Ok(_) => anyhow::bail!("Use get_user_permissions_async in async context"),
            Err(_) => {
                let rt = tokio::runtime::Runtime::new()?;
                rt.block_on(self.get_user_permissions_async(user_id))
            }
        }
    }

    /// Check if user has specific permission (async version)
    pub async fn check_permission_async(
        &self,
        user_id: u64,
        resource: &str,
        action: &str,
    ) -> Result<bool> {
        let required_permission = Permission::new(resource, action);
        let user_permissions = self.get_user_permissions_async(user_id).await?;

        // Check if any user permission matches the required permission
        Ok(user_permissions
            .iter()
            .any(|perm| perm.matches(&required_permission)))
    }

    /// Check if user has specific permission (sync version)
    pub fn check_permission(&self, user_id: u64, resource: &str, action: &str) -> Result<bool> {
        match tokio::runtime::Handle::try_current() {
            Ok(_) => anyhow::bail!("Use check_permission_async in async context"),
            Err(_) => {
                let rt = tokio::runtime::Runtime::new()?;
                rt.block_on(self.check_permission_async(user_id, resource, action))
            }
        }
    }

    /// Bulk check permissions (returns true if user has ALL permissions)
    pub fn check_all_permissions(
        &self,
        user_id: u64,
        permissions: &[(String, String)],
    ) -> Result<bool> {
        for (resource, action) in permissions {
            if !self.check_permission(user_id, resource, action)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Bulk check permissions (returns true if user has ANY permission)
    pub fn check_any_permission(
        &self,
        user_id: u64,
        permissions: &[(String, String)],
    ) -> Result<bool> {
        for (resource, action) in permissions {
            if self.check_permission(user_id, resource, action)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

impl Default for RbacEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_permission_parsing() {
        let perm = Permission::parse_permission("users:create").unwrap();
        assert_eq!(perm.resource, "users");
        assert_eq!(perm.action, "create");
        assert_eq!(perm.to_string(), "users:create");

        // Invalid format
        assert!(Permission::parse_permission("invalid").is_err());
        assert!(Permission::parse_permission("too:many:parts").is_err());
    }

    #[test]
    fn test_permission_matching() {
        let perm1 = Permission::new("users", "create");
        let perm2 = Permission::new("users", "create");
        let perm3 = Permission::new("users", "read");

        assert!(perm1.matches(&perm2));
        assert!(!perm1.matches(&perm3));

        // Wildcard matching
        let wildcard_resource = Permission::new("*", "create");
        let wildcard_action = Permission::new("users", "*");
        let wildcard_all = Permission::new("*", "*");

        assert!(wildcard_resource.matches(&perm1));
        assert!(wildcard_action.matches(&perm1));
        assert!(wildcard_all.matches(&perm1));
    }

    #[tokio::test]
    async fn test_create_and_get_role() {
        let engine = RbacEngine::new();
        engine.init_default_roles().await.unwrap();

        let mut role = Role::new("moderator", "Content moderator");
        role.add_permission_str("content:delete").unwrap();

        engine.create_role(role.clone()).await.unwrap();

        let retrieved = engine.get_role("moderator").await.unwrap();
        assert_eq!(retrieved.name, "moderator");
        assert!(retrieved
            .permissions
            .contains(&Permission::parse_permission("content:delete").unwrap()));
    }

    #[tokio::test]
    async fn test_default_roles() {
        let engine = RbacEngine::new();
        engine.init_default_roles().await.unwrap();

        // Check admin role exists
        let admin = engine.get_role("admin").await.unwrap();
        assert!(admin.permissions.contains(&Permission::new("*", "*")));

        // Check user role exists
        let user = engine.get_role("user").await.unwrap();
        assert!(user
            .permissions
            .contains(&Permission::parse_permission("nodes:read").unwrap()));
    }

    #[tokio::test]
    async fn test_assign_role_to_user() {
        let engine = RbacEngine::new();
        engine.init_default_roles().await.unwrap();

        engine.assign_role_to_user_async(1, "admin").await.unwrap();
        engine.assign_role_to_user_async(1, "user").await.unwrap();

        let roles = engine.get_user_roles_async(1).await.unwrap();
        assert!(roles.contains(&"admin".to_string()));
        assert!(roles.contains(&"user".to_string()));
    }

    #[tokio::test]
    async fn test_check_permission() {
        let engine = RbacEngine::new();
        engine.init_default_roles().await.unwrap();

        // Assign admin role
        engine.assign_role_to_user_async(1, "admin").await.unwrap();

        // Admin should have all permissions
        assert!(engine
            .check_permission_async(1, "users", "create")
            .await
            .unwrap());
        assert!(engine
            .check_permission_async(1, "anything", "anything")
            .await
            .unwrap());

        // Assign user role to different user
        engine.assign_role_to_user_async(2, "user").await.unwrap();

        // User should have read permissions
        assert!(engine
            .check_permission_async(2, "nodes", "read")
            .await
            .unwrap());
        assert!(engine
            .check_permission_async(2, "edges", "read")
            .await
            .unwrap());

        // User should NOT have write permissions
        assert!(!engine
            .check_permission_async(2, "nodes", "create")
            .await
            .unwrap());
        assert!(!engine
            .check_permission_async(2, "edges", "delete")
            .await
            .unwrap());
    }

    #[tokio::test]
    async fn test_get_user_permissions() {
        let engine = RbacEngine::new();
        engine.init_default_roles().await.unwrap();

        engine.assign_role_to_user_async(1, "editor").await.unwrap();

        let permissions = engine.get_user_permissions_async(1).await.unwrap();

        // Editor should have these permissions
        assert!(permissions.contains(&Permission::parse_permission("nodes:read").unwrap()));
        assert!(permissions.contains(&Permission::parse_permission("nodes:create").unwrap()));
        assert!(permissions.contains(&Permission::parse_permission("edges:read").unwrap()));
    }

    #[tokio::test]
    async fn test_remove_role_from_user() {
        let engine = RbacEngine::new();
        engine.init_default_roles().await.unwrap();

        engine.assign_role_to_user_async(1, "admin").await.unwrap();
        assert!(engine
            .check_permission_async(1, "users", "delete")
            .await
            .unwrap());

        engine.remove_role_from_user(1, "admin").await.unwrap();
        assert!(!engine
            .check_permission_async(1, "users", "delete")
            .await
            .unwrap());
    }

    #[tokio::test]
    async fn test_bulk_permission_checks() {
        let engine = RbacEngine::new();
        engine.init_default_roles().await.unwrap();

        engine.assign_role_to_user_async(1, "editor").await.unwrap();

        // Check multiple permissions
        let permissions_to_check = vec![
            ("nodes", "read"),
            ("nodes", "create"),
            ("edges", "read"),
            ("edges", "update"),
        ];

        for (resource, action) in permissions_to_check {
            let has_perm = engine
                .check_permission_async(1, resource, action)
                .await
                .unwrap();
            // Editor has read/create/update permissions for nodes and edges
            assert!(
                has_perm,
                "Editor should have {} permission on {}",
                action, resource
            );
        }

        // Check permissions editor should NOT have
        assert!(!engine
            .check_permission_async(1, "users", "create")
            .await
            .unwrap());
        assert!(!engine
            .check_permission_async(1, "system", "admin")
            .await
            .unwrap());
    }

    #[tokio::test]
    async fn test_cannot_delete_default_roles() {
        let engine = RbacEngine::new();
        engine.init_default_roles().await.unwrap();

        let result = engine.delete_role("admin").await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_role_inheritance() {
        let engine = RbacEngine::new();
        engine.init_default_roles().await.unwrap();

        // Create base role
        let mut base_role = Role::new("base", "Base role with read access");
        base_role.add_permission_str("nodes:read").unwrap();
        engine.create_role(base_role).await.unwrap();

        // Create derived role that inherits from base
        let mut derived_role = Role::new("derived", "Derived role with write access");
        derived_role.add_permission_str("nodes:write").unwrap();
        derived_role.add_inheritance("base");
        engine.create_role(derived_role).await.unwrap();

        // For now, this test documents the expected behavior
    }

    #[tokio::test]
    async fn test_concurrent_permission_checks() {
        let engine = RbacEngine::new();
        engine.init_default_roles().await.unwrap();
        engine.assign_role_to_user_async(1, "admin").await.unwrap();

        // Spawn multiple concurrent permission checks
        let handles: Vec<_> = (0..100)
            .map(|_| {
                let engine = engine.clone();
                tokio::spawn(async move {
                    engine
                        .check_permission_async(1, "users", "create")
                        .await
                        .unwrap()
                })
            })
            .collect();

        // All checks should succeed
        for handle in handles {
            assert!(handle.await.unwrap());
        }
    }
}
