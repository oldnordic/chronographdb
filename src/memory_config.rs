//! Memory Configuration Module
//!
//! Calculates appropriate memory allocation sizes based on detected system resources.

use anyhow::Result;
use std::env;

use crate::system_resources::{SystemClass, SystemResources};

#[derive(Debug, Clone)]
pub struct MemoryConfig {
    /// Size for node storage allocation (in units)
    pub node_size: u64,
    /// Size for edge storage allocation (in units)
    pub edge_size: u64,
    /// Size for octree allocation (in units)
    pub octree_size: u64,
    /// Size for WAL (Write-Ahead Log) allocation (in units)
    pub wal_size: u64,
    /// Maximum memory footprint allowed (in bytes)
    pub max_memory_footprint: u64,
    /// System class that determined these settings
    pub system_class: SystemClass,
}

impl MemoryConfig {
    /// Create memory configuration appropriate for the detected system resources
    pub fn for_system(resources: &SystemResources) -> Self {
        // Start with defaults based on system class
        let (min_size, max_size) = resources.system_class().allocation_range();

        // Calculate base allocation based on system class
        let base_allocation = (min_size + max_size) / 2;

        // Check for environment variable overrides
        let node_size = Self::get_env_override("GEODB_NODE_SIZE", base_allocation);
        let edge_size = Self::get_env_override("GEODB_EDGE_SIZE", base_allocation);
        let octree_size = Self::get_env_override("GEODB_OCTREE_SIZE", base_allocation);
        let wal_size = Self::get_env_override("GEODB_WAL_SIZE", base_allocation);

        // Calculate maximum memory footprint based on system class and total RAM
        let ram_percentage = resources.system_class().ram_percentage();
        let max_memory_bytes = (resources.total_ram as f64 * ram_percentage) as u64;

        // Apply upper bound of 8GB per component as specified in requirements
        let max_per_component = 8 * 1024 * 1024 * 1024; // 8GB in bytes

        // Ensure all allocations respect the maximum per-component limit
        MemoryConfig {
            node_size: node_size.min(max_per_component),
            edge_size: edge_size.min(max_per_component),
            octree_size: octree_size.min(max_per_component),
            wal_size: wal_size.min(max_per_component),
            max_memory_footprint: max_memory_bytes,
            system_class: resources.system_class(),
        }
    }

    /// Get environment variable override with fallback to default
    fn get_env_override(name: &str, default: u64) -> u64 {
        env::var(name)
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(default)
    }

    /// Create memory configuration based on a memory footprint profile
    pub fn with_profile(profile: MemoryProfile) -> Result<Self> {
        let resources = SystemResources::detect()?;
        let mut config = Self::for_system(&resources);

        // Adjust configuration based on profile
        match profile {
            MemoryProfile::Low => {
                config.node_size = config.node_size.min(512);
                config.edge_size = config.edge_size.min(512);
                config.octree_size = config.octree_size.min(512);
                config.wal_size = config.wal_size.min(512);
            }
            MemoryProfile::Medium => {
                // Keep as calculated from system resources
            }
            MemoryProfile::High => {
                // Ensure we're using at least medium values
                config.node_size = config.node_size.max(4096);
                config.edge_size = config.edge_size.max(4096);
                config.octree_size = config.octree_size.max(4096);
                config.wal_size = config.wal_size.max(4096);
            }
            MemoryProfile::Max => {
                // Use the upper bound for each component
                config.node_size = 16384.min(config.node_size);
                config.edge_size = 16384.min(config.edge_size);
                config.octree_size = 16384.min(config.octree_size);
                config.wal_size = 16384.min(config.wal_size);
            }
        }

        Ok(config)
    }
}

#[derive(Debug, Clone)]
pub enum MemoryProfile {
    /// Low memory footprint (suitable for embedded systems or memory-constrained environments)
    Low,
    /// Medium memory footprint (balanced for most systems)
    Medium,
    /// High memory footprint (performance-oriented on systems with abundant resources)
    High,
    /// Maximum memory footprint (aggressive use of available resources)
    Max,
}

impl MemoryProfile {
    /// Create a profile from an environment variable
    pub fn from_env() -> Option<Self> {
        match env::var("GEODB_MEMORY_FOOTPRINT")
            .ok()?
            .to_lowercase()
            .as_str()
        {
            "low" => Some(MemoryProfile::Low),
            "medium" => Some(MemoryProfile::Medium),
            "high" => Some(MemoryProfile::High),
            "max" => Some(MemoryProfile::Max),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_memory_config_for_system() -> Result<()> {
        let resources = SystemResources::detect()?;
        let config = MemoryConfig::for_system(&resources);

        tracing::debug!("System class: {:?}", resources.system_class());
        tracing::debug!("Memory config: {:#?}", config);

        assert!(config.node_size > 0);
        assert!(config.edge_size > 0);
        assert!(config.octree_size > 0);
        assert!(config.wal_size > 0);

        Ok(())
    }

    #[test]
    fn test_memory_config_with_profile() -> Result<()> {
        // Test with low profile
        let low_config = MemoryConfig::with_profile(MemoryProfile::Low)?;
        println!("Low profile config: {:#?}", low_config);

        // Test with high profile
        let high_config = MemoryConfig::with_profile(MemoryProfile::High)?;
        println!("High profile config: {:#?}", high_config);

        Ok(())
    }
}
