use anyhow::{Context, Result};
#[cfg(feature = "gpu-acceleration")]
use ash::vk::{PhysicalDevice, Queue};
/// Real Vulkan implementation using ash
///
/// This module contains actual Vulkan initialization and compute pipeline code.
/// Requires the "gpu-acceleration" feature to be enabled.

#[cfg(feature = "gpu-acceleration")]
use ash::{vk, Device, Entry, Instance};
#[cfg(feature = "gpu-acceleration")]
use gpu_allocator::vulkan::{Allocator, AllocatorCreateDesc};
#[cfg(feature = "gpu-acceleration")]
use gpu_allocator::MemoryLocation;
use std::ffi::CStr;
use std::sync::Arc;

#[cfg(feature = "gpu-acceleration")]
pub struct VulkanContext {
    pub entry: Entry,
    pub instance: Instance,
    pub physical_device: PhysicalDevice,
    pub device: Device,
    pub compute_queue: Queue,
    pub compute_queue_family: u32,
    pub allocator: Option<Arc<parking_lot::Mutex<Allocator>>>,
}

#[cfg(feature = "gpu-acceleration")]
impl VulkanContext {
    /// Create a new Vulkan context for compute operations
    pub fn new() -> Result<Self> {
        // Load Vulkan library
        let entry = unsafe { Entry::load() }
            .context("Failed to load Vulkan library. Is Vulkan SDK installed?")?;

        // Create Vulkan instance
        let instance = Self::create_instance(&entry)?;

        // Select physical device (GPU)
        let (physical_device, compute_queue_family) = Self::select_physical_device(&instance)?;

        // Create logical device
        let (device, compute_queue) =
            Self::create_device(&instance, physical_device, compute_queue_family)?;

        // Create memory allocator
        let allocator = Self::create_allocator(&instance, physical_device, &device)?;

        Ok(Self {
            entry,
            instance,
            physical_device,
            device,
            compute_queue,
            compute_queue_family,
            allocator: Some(Arc::new(parking_lot::Mutex::new(allocator))),
        })
    }

    fn create_instance(entry: &Entry) -> Result<Instance> {
        let app_name = std::ffi::CString::new("GeoGraphDB").unwrap();
        let engine_name = std::ffi::CString::new("GeoGraphDB Engine").unwrap();

        let app_info = vk::ApplicationInfo::builder()
            .application_name(&app_name)
            .application_version(vk::make_api_version(0, 0, 1, 0))
            .engine_name(&engine_name)
            .engine_version(vk::make_api_version(0, 0, 1, 0))
            .api_version(vk::API_VERSION_1_2);

        // Determine if we should use validation layers
        // Enable validation in debug builds and if the environment variable is set
        let validation_requested =
            cfg!(debug_assertions) || std::env::var("GEODB_VULKAN_VALIDATION").is_ok();

        if validation_requested {
            // Check if validation layers are available
            let available_layers = unsafe {
                entry
                    .enumerate_instance_layer_properties()
                    .context("Failed to enumerate instance layers")?
            };

            let validation_layer_name =
                std::ffi::CString::new("VK_LAYER_KHRONOS_validation").unwrap();
            let mut found_validation = false;

            for layer in &available_layers {
                let layer_name = unsafe { CStr::from_ptr(layer.layer_name.as_ptr()) };
                if layer_name == validation_layer_name.as_c_str() {
                    found_validation = true;
                    break;
                }
            }

            if found_validation {
                println!("Vulkan validation layers enabled");

                // Enable validation layer and extensions
                let validation_layer_name =
                    std::ffi::CString::new("VK_LAYER_KHRONOS_validation").unwrap();
                let layers_ptr = [validation_layer_name.as_ptr()];

                // Enable validation-specific extensions
                let debug_utils_ext = std::ffi::CString::new("VK_EXT_debug_utils").unwrap();
                let extensions = [debug_utils_ext.as_ptr()];

                let create_info = vk::InstanceCreateInfo::builder()
                    .application_info(&app_info)
                    .enabled_layer_names(&layers_ptr)
                    .enabled_extension_names(&extensions);

                unsafe {
                    entry
                        .create_instance(&create_info, None)
                        .context("Failed to create Vulkan instance with validation layers")
                }
            } else {
                println!("Vulkan validation layers not found, skipping");

                let create_info = vk::InstanceCreateInfo::builder().application_info(&app_info);

                unsafe {
                    entry
                        .create_instance(&create_info, None)
                        .context("Failed to create Vulkan instance")
                }
            }
        } else {
            // Validation not requested, create instance without validation layers
            let create_info = vk::InstanceCreateInfo::builder().application_info(&app_info);

            unsafe {
                entry
                    .create_instance(&create_info, None)
                    .context("Failed to create Vulkan instance")
            }
        }
    }

    fn select_physical_device(instance: &Instance) -> Result<(PhysicalDevice, u32)> {
        let physical_devices = unsafe {
            instance
                .enumerate_physical_devices()
                .context("Failed to enumerate physical devices")?
        };

        if physical_devices.is_empty() {
            anyhow::bail!("No Vulkan-capable GPU found");
        }

        // Find a device with compute queue support
        for &device in &physical_devices {
            let queue_families =
                unsafe { instance.get_physical_device_queue_family_properties(device) };

            for (index, family) in queue_families.iter().enumerate() {
                if family.queue_flags.contains(vk::QueueFlags::COMPUTE) {
                    // Found a compute-capable device
                    let props = unsafe { instance.get_physical_device_properties(device) };

                    let device_name = unsafe { CStr::from_ptr(props.device_name.as_ptr()) };

                    println!("Selected GPU: {:?}", device_name);
                    println!("Vendor ID: 0x{:04X}", props.vendor_id);

                    return Ok((device, index as u32));
                }
            }
        }

        anyhow::bail!("No compute-capable queue family found")
    }

    fn create_device(
        instance: &Instance,
        physical_device: PhysicalDevice,
        queue_family: u32,
    ) -> Result<(Device, Queue)> {
        let queue_priorities = [1.0];

        let queue_create_info = vk::DeviceQueueCreateInfo::builder()
            .queue_family_index(queue_family)
            .queue_priorities(&queue_priorities);

        let device_create_info = vk::DeviceCreateInfo::builder()
            .queue_create_infos(std::slice::from_ref(&queue_create_info));

        let device = unsafe {
            instance
                .create_device(physical_device, &device_create_info, None)
                .context("Failed to create logical device")?
        };

        let compute_queue = unsafe { device.get_device_queue(queue_family, 0) };

        Ok((device, compute_queue))
    }

    fn create_allocator(
        instance: &Instance,
        physical_device: PhysicalDevice,
        device: &Device,
    ) -> Result<Allocator> {
        let allocator = Allocator::new(&AllocatorCreateDesc {
            instance: instance.clone(),
            device: device.clone(),
            physical_device,
            debug_settings: Default::default(),
            buffer_device_address: false,
            allocation_sizes: Default::default(),
        })
        .context("Failed to create GPU memory allocator")?;

        Ok(allocator)
    }

    /// Get vendor ID (0x1002 for AMD, 0x10DE for NVIDIA, 0x8086 for Intel)
    pub fn get_vendor_id(&self) -> u32 {
        let props = unsafe {
            self.instance
                .get_physical_device_properties(self.physical_device)
        };
        props.vendor_id
    }

    /// Check if device is AMD
    pub fn is_amd(&self) -> bool {
        self.get_vendor_id() == 0x1002
    }

    /// Check if device is NVIDIA
    pub fn is_nvidia(&self) -> bool {
        self.get_vendor_id() == 0x10DE
    }

    /// Get device name as UTF-8 string
    pub fn device_name(&self) -> String {
        let props = unsafe {
            self.instance
                .get_physical_device_properties(self.physical_device)
        };
        let raw = unsafe { CStr::from_ptr(props.device_name.as_ptr()) };
        raw.to_string_lossy().into_owned()
    }
}

#[cfg(feature = "gpu-acceleration")]
impl Drop for VulkanContext {
    fn drop(&mut self) {
        unsafe {
            // Cleanup in reverse order of creation
            self.device.device_wait_idle().ok();
            self.allocator = None; // Drop allocator first
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

// Stub implementation when GPU acceleration is disabled
#[cfg(not(feature = "gpu-acceleration"))]
pub struct VulkanContext;

#[cfg(not(feature = "gpu-acceleration"))]
impl VulkanContext {
    pub fn new() -> Result<Self> {
        anyhow::bail!(
            "GPU acceleration feature not enabled. Compile with --features gpu-acceleration"
        )
    }

    pub fn is_amd(&self) -> bool {
        false
    }

    pub fn is_nvidia(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(feature = "gpu-acceleration")]
    fn test_vulkan_context_creation() {
        // This will fail without Vulkan installed, but shouldn't crash
        match VulkanContext::new() {
            Ok(ctx) => {
                println!("Vulkan initialized successfully");
                println!("AMD GPU: {}", ctx.is_amd());
                println!("NVIDIA GPU: {}", ctx.is_nvidia());
            }
            Err(e) => {
                println!("Vulkan not available: {}", e);
                // Not a test failure - GPU may not be available
            }
        }
    }

    #[test]
    #[cfg(not(feature = "gpu-acceleration"))]
    fn test_vulkan_feature_disabled() {
        let result = VulkanContext::new();
        assert!(result.is_err());
    }
}
