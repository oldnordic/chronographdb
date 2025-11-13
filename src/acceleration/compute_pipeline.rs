/// Vulkan Compute Pipeline Implementation
///
/// This module provides real GPU compute pipeline functionality:
/// - GLSL shader compilation to SPIR-V
/// - Compute pipeline creation and management
/// - GPU buffer allocation and data transfer
/// - Compute shader dispatch and execution
use anyhow::{Context, Result};

#[cfg(feature = "gpu-acceleration")]
use ash::{vk, Device};
#[cfg(feature = "gpu-acceleration")]
use gpu_allocator::vulkan::{Allocation, AllocationCreateDesc, Allocator};
#[cfg(feature = "gpu-acceleration")]
use gpu_allocator::MemoryLocation;
#[cfg(feature = "gpu-acceleration")]
use parking_lot::Mutex;
#[cfg(feature = "gpu-acceleration")]
use std::sync::Arc;

#[cfg(feature = "gpu-acceleration")]
/// Compiled SPIR-V shader module
pub struct CompiledShader {
    pub module: vk::ShaderModule,
    pub entry_point: String,
}

#[cfg(feature = "gpu-acceleration")]
impl CompiledShader {
    /// Compile GLSL source to SPIR-V and create shader module
    pub fn from_glsl_source(
        device: &Device,
        source: &str,
        shader_kind: shaderc::ShaderKind,
        entry_point: &str,
    ) -> Result<Self> {
        // Initialize shader compiler
        let compiler = shaderc::Compiler::new().context("Failed to create shader compiler")?;

        let mut options =
            shaderc::CompileOptions::new().context("Failed to create compile options")?;

        // Set optimization level
        options.set_optimization_level(shaderc::OptimizationLevel::Performance);

        // Compile GLSL to SPIR-V
        let binary_result = compiler
            .compile_into_spirv(
                source,
                shader_kind,
                "shader.glsl",
                entry_point,
                Some(&options),
            )
            .context("Failed to compile shader to SPIR-V")?;

        // Get SPIR-V binary
        let spirv_code = binary_result.as_binary();

        // Create Vulkan shader module
        let create_info = vk::ShaderModuleCreateInfo::builder().code(spirv_code);

        let module = unsafe {
            device
                .create_shader_module(&create_info, None)
                .context("Failed to create shader module")?
        };

        Ok(Self {
            module,
            entry_point: entry_point.to_string(),
        })
    }

    /// Load and compile shader from file
    pub fn from_glsl_file(
        device: &Device,
        path: &str,
        shader_kind: shaderc::ShaderKind,
        entry_point: &str,
    ) -> Result<Self> {
        let source = std::fs::read_to_string(path)
            .context(format!("Failed to read shader file: {}", path))?;
        Self::from_glsl_source(device, &source, shader_kind, entry_point)
    }
}

#[cfg(feature = "gpu-acceleration")]
impl Drop for CompiledShader {
    fn drop(&mut self) {
        // Note: Device must outlive shader module
        // In practice, we'll manage cleanup through ComputePipeline
    }
}

#[cfg(feature = "gpu-acceleration")]
/// GPU buffer with allocation tracking
pub struct GpuBuffer {
    pub buffer: vk::Buffer,
    pub allocation: Option<Allocation>,
    pub size: u64,
    /// Memory pointer that can be used for direct memory mapping
    /// This enables memory-mapped transfers for improved performance
    mapped_ptr: Option<*mut u8>,
}

#[cfg(feature = "gpu-acceleration")]
impl GpuBuffer {
    /// Create a new GPU buffer
    pub fn new(
        device: &Device,
        allocator: &Arc<Mutex<Allocator>>,
        size: u64,
        usage: vk::BufferUsageFlags,
        memory_location: MemoryLocation,
    ) -> Result<Self> {
        // Create buffer
        let buffer_info = vk::BufferCreateInfo::builder()
            .size(size)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);

        let buffer = unsafe {
            device
                .create_buffer(&buffer_info, None)
                .context("Failed to create buffer")?
        };

        // Get memory requirements
        let requirements = unsafe { device.get_buffer_memory_requirements(buffer) };

        // Allocate memory
        let allocation = allocator
            .lock()
            .allocate(&AllocationCreateDesc {
                name: "compute_buffer",
                requirements,
                location: memory_location,
                linear: true,
                allocation_scheme: gpu_allocator::vulkan::AllocationScheme::GpuAllocatorManaged,
            })
            .context("Failed to allocate buffer memory")?;

        // Bind buffer to memory
        unsafe {
            device
                .bind_buffer_memory(buffer, allocation.memory(), allocation.offset())
                .context("Failed to bind buffer memory")?;
        }

        // Get mapped pointer if available
        let mapped_ptr = allocation.mapped_ptr().map(|ptr| ptr.as_ptr() as *mut u8);

        Ok(Self {
            buffer,
            allocation: Some(allocation),
            size,
            mapped_ptr,
        })
    }

    /// Get direct memory mapping pointer for zero-copy access
    ///
    /// This enables memory-mapped access for ultra-fast transfers.
    /// The returned pointer can be used directly to read/write GPU memory.
    pub fn mapped_ptr(&self) -> Option<*mut u8> {
        self.mapped_ptr
    }

    /// Direct memory copy to GPU buffer via memory mapping
    ///
    /// This method uses memory mapping for ultra-fast transfers without
    /// the overhead of separate upload/download operations.
    /// Data is written directly to the GPU-accessible memory.
    pub fn direct_write<T: Copy>(&mut self, data: &[T]) -> Result<()> {
        let mapped_ptr = self.mapped_ptr.context("Buffer is not mapped")?;
        let byte_size = std::mem::size_of_val(data);

        if byte_size > self.size as usize {
            anyhow::bail!("Data size exceeds buffer capacity");
        }

        unsafe {
            std::ptr::copy_nonoverlapping(data.as_ptr() as *const u8, mapped_ptr, byte_size);
        }

        // Memory is HOST_COHERENT, no explicit flush needed
        Ok(())
    }

    /// Direct memory copy from GPU buffer via memory mapping
    ///
    /// This method reads directly from GPU-accessible memory without
    /// the overhead of separate upload/download operations.
    pub fn direct_read<T: Copy>(&self, data: &mut [T]) -> Result<()> {
        let mapped_ptr = self.mapped_ptr.context("Buffer is not mapped")?;
        let byte_size = std::mem::size_of_val(data);

        if byte_size > self.size as usize {
            anyhow::bail!("Data size exceeds buffer capacity");
        }

        unsafe {
            std::ptr::copy_nonoverlapping(mapped_ptr, data.as_mut_ptr() as *mut u8, byte_size);
        }

        Ok(())
    }

    /// Upload data to GPU buffer (backward compatibility)
    pub fn upload_data<T: Copy>(&mut self, data: &[T]) -> Result<()> {
        self.direct_write(data)
    }

    /// Download data from GPU buffer (backward compatibility)
    pub fn download_data<T: Copy>(&self, data: &mut [T]) -> Result<()> {
        self.direct_read(data)
    }

    /// Flush memory to make CPU writes visible to GPU
    ///
    /// This ensures that changes made by the CPU are visible to the GPU
    /// before GPU execution begins.
    ///
    /// Note: With HOST_COHERENT memory, this is a no-op as coherency is automatic.
    pub fn flush_memory(&self) -> Result<()> {
        // Memory is HOST_COHERENT, no explicit flush needed
        Ok(())
    }

    /// Invalidate memory to make GPU writes visible to CPU
    ///
    /// This ensures that changes made by the GPU are visible to the CPU
    /// after GPU execution completes.
    ///
    /// Note: With HOST_COHERENT memory, this is a no-op as coherency is automatic.
    pub fn invalidate_memory(&self) -> Result<()> {
        // Memory is HOST_COHERENT, no explicit invalidate needed
        Ok(())
    }

    /// Synchronize memory access for CPU-GPU transfers
    ///
    /// This method ensures proper synchronization between CPU and GPU
    /// memory access, which is essential for memory-mapped transfers.
    pub fn sync_memory(&mut self) -> Result<()> {
        // First flush CPU writes to make them visible to GPU
        self.flush_memory()?;
        // Then invalidate to make GPU writes visible to CPU
        self.invalidate_memory()?;
        Ok(())
    }
}

#[cfg(feature = "gpu-acceleration")]
/// Compute pipeline for GPU shader execution
pub struct ComputePipeline {
    device: Device,
    pipeline: vk::Pipeline,
    pipeline_layout: vk::PipelineLayout,
    descriptor_set_layout: vk::DescriptorSetLayout,
    descriptor_pool: vk::DescriptorPool,
    command_pool: vk::CommandPool,
    shader: CompiledShader,
}

#[cfg(feature = "gpu-acceleration")]
impl ComputePipeline {
    /// Create a new compute pipeline
    pub fn new(
        device: Device,
        queue_family: u32,
        shader: CompiledShader,
        descriptor_bindings: &[vk::DescriptorSetLayoutBinding],
        push_constant_size: u32,
    ) -> Result<Self> {
        // Create descriptor set layout
        let descriptor_set_layout_info =
            vk::DescriptorSetLayoutCreateInfo::builder().bindings(descriptor_bindings);

        let descriptor_set_layout = unsafe {
            device
                .create_descriptor_set_layout(&descriptor_set_layout_info, None)
                .context("Failed to create descriptor set layout")?
        };

        // Create pipeline layout
        let push_constant_range = if push_constant_size > 0 {
            vec![vk::PushConstantRange::builder()
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .offset(0)
                .size(push_constant_size)
                .build()]
        } else {
            vec![]
        };

        let pipeline_layout_info = vk::PipelineLayoutCreateInfo::builder()
            .set_layouts(std::slice::from_ref(&descriptor_set_layout))
            .push_constant_ranges(&push_constant_range);

        let pipeline_layout = unsafe {
            device
                .create_pipeline_layout(&pipeline_layout_info, None)
                .context("Failed to create pipeline layout")?
        };

        // Create compute pipeline
        let entry_name = std::ffi::CString::new(shader.entry_point.as_str())
            .context("Invalid entry point name")?;

        let stage_info = vk::PipelineShaderStageCreateInfo::builder()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(shader.module)
            .name(&entry_name);

        let pipeline_info = vk::ComputePipelineCreateInfo::builder()
            .stage(*stage_info)
            .layout(pipeline_layout);

        let pipeline = unsafe {
            device
                .create_compute_pipelines(
                    vk::PipelineCache::null(),
                    std::slice::from_ref(&pipeline_info),
                    None,
                )
                .map_err(|(_, e)| e)
                .context("Failed to create compute pipeline")?[0]
        };

        // Create descriptor pool
        let pool_sizes = vec![vk::DescriptorPoolSize::builder()
            .ty(vk::DescriptorType::STORAGE_BUFFER)
            .descriptor_count(16)
            .build()];

        let pool_info = vk::DescriptorPoolCreateInfo::builder()
            .pool_sizes(&pool_sizes)
            .max_sets(16);

        let descriptor_pool = unsafe {
            device
                .create_descriptor_pool(&pool_info, None)
                .context("Failed to create descriptor pool")?
        };

        // Create command pool
        let command_pool_info = vk::CommandPoolCreateInfo::builder()
            .queue_family_index(queue_family)
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);

        let command_pool = unsafe {
            device
                .create_command_pool(&command_pool_info, None)
                .context("Failed to create command pool")?
        };

        Ok(Self {
            device,
            pipeline,
            pipeline_layout,
            descriptor_set_layout,
            descriptor_pool,
            command_pool,
            shader,
        })
    }

    /// Allocate descriptor set
    pub fn allocate_descriptor_set(&self) -> Result<vk::DescriptorSet> {
        let alloc_info = vk::DescriptorSetAllocateInfo::builder()
            .descriptor_pool(self.descriptor_pool)
            .set_layouts(std::slice::from_ref(&self.descriptor_set_layout));

        unsafe {
            self.device
                .allocate_descriptor_sets(&alloc_info)
                .context("Failed to allocate descriptor set")
                .map(|sets| sets[0])
        }
    }

    /// Update descriptor set with buffer bindings
    pub fn update_descriptor_set(
        &self,
        descriptor_set: vk::DescriptorSet,
        buffer_bindings: &[(u32, vk::Buffer, u64)], // (binding, buffer, size)
    ) {
        let mut buffer_infos: Vec<vk::DescriptorBufferInfo> = buffer_bindings
            .iter()
            .map(|(_, buffer, size)| {
                vk::DescriptorBufferInfo::builder()
                    .buffer(*buffer)
                    .offset(0)
                    .range(*size)
                    .build()
            })
            .collect();

        let descriptor_writes: Vec<vk::WriteDescriptorSet> = buffer_bindings
            .iter()
            .enumerate()
            .map(|(i, (binding, _, _))| {
                vk::WriteDescriptorSet::builder()
                    .dst_set(descriptor_set)
                    .dst_binding(*binding)
                    .dst_array_element(0)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(std::slice::from_ref(&buffer_infos[i]))
                    .build()
            })
            .collect();

        unsafe {
            self.device.update_descriptor_sets(&descriptor_writes, &[]);
        }
    }

    /// Allocate command buffer
    pub fn allocate_command_buffer(&self) -> Result<vk::CommandBuffer> {
        let alloc_info = vk::CommandBufferAllocateInfo::builder()
            .command_pool(self.command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);

        unsafe {
            self.device
                .allocate_command_buffers(&alloc_info)
                .context("Failed to allocate command buffer")
                .map(|buffers| buffers[0])
        }
    }

    /// Dispatch compute shader
    pub fn dispatch(
        &self,
        queue: vk::Queue,
        descriptor_set: vk::DescriptorSet,
        workgroup_count: (u32, u32, u32),
        push_constants: Option<&[u8]>,
    ) -> Result<()> {
        // Allocate command buffer
        let command_buffer = self.allocate_command_buffer()?;

        // Begin command buffer
        let begin_info = vk::CommandBufferBeginInfo::builder()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);

        unsafe {
            self.device
                .begin_command_buffer(command_buffer, &begin_info)
                .context("Failed to begin command buffer")?;

            // Bind pipeline
            self.device.cmd_bind_pipeline(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.pipeline,
            );

            // Bind descriptor set
            self.device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.pipeline_layout,
                0,
                std::slice::from_ref(&descriptor_set),
                &[],
            );

            // Push constants if provided
            if let Some(constants) = push_constants {
                self.device.cmd_push_constants(
                    command_buffer,
                    self.pipeline_layout,
                    vk::ShaderStageFlags::COMPUTE,
                    0,
                    constants,
                );
            }

            // Dispatch compute
            self.device.cmd_dispatch(
                command_buffer,
                workgroup_count.0,
                workgroup_count.1,
                workgroup_count.2,
            );

            // End command buffer
            self.device
                .end_command_buffer(command_buffer)
                .context("Failed to end command buffer")?;
        }

        // Submit command buffer
        let submit_info =
            vk::SubmitInfo::builder().command_buffers(std::slice::from_ref(&command_buffer));

        unsafe {
            self.device
                .queue_submit(queue, std::slice::from_ref(&submit_info), vk::Fence::null())
                .context("Failed to submit compute command")?;

            // Wait for completion
            self.device
                .queue_wait_idle(queue)
                .context("Failed to wait for queue idle")?;

            // Free command buffer
            self.device
                .free_command_buffers(self.command_pool, std::slice::from_ref(&command_buffer));
        }

        Ok(())
    }

    pub fn descriptor_set_layout(&self) -> vk::DescriptorSetLayout {
        self.descriptor_set_layout
    }

    pub fn pipeline_layout(&self) -> vk::PipelineLayout {
        self.pipeline_layout
    }

    pub fn pipeline_handle(&self) -> vk::Pipeline {
        self.pipeline
    }

    pub fn free_command_buffer(&self, buffer: vk::CommandBuffer) {
        unsafe {
            self.device
                .free_command_buffers(self.command_pool, std::slice::from_ref(&buffer));
        }
    }

    pub fn submit_and_wait(
        &self,
        queue: vk::Queue,
        command_buffer: vk::CommandBuffer,
    ) -> Result<()> {
        let submit_info =
            vk::SubmitInfo::builder().command_buffers(std::slice::from_ref(&command_buffer));

        unsafe {
            self.device
                .queue_submit(queue, std::slice::from_ref(&submit_info), vk::Fence::null())
                .context("Failed to submit command buffer")?;
            self.device
                .queue_wait_idle(queue)
                .context("Failed to wait for queue idle")?;
        }
        self.free_command_buffer(command_buffer);
        Ok(())
    }
}

#[cfg(feature = "gpu-acceleration")]
impl Drop for ComputePipeline {
    fn drop(&mut self) {
        unsafe {
            self.device.device_wait_idle().ok();
            self.device.destroy_command_pool(self.command_pool, None);
            self.device
                .destroy_descriptor_pool(self.descriptor_pool, None);
            self.device.destroy_pipeline(self.pipeline, None);
            self.device
                .destroy_pipeline_layout(self.pipeline_layout, None);
            self.device
                .destroy_descriptor_set_layout(self.descriptor_set_layout, None);
            self.device.destroy_shader_module(self.shader.module, None);
        }
    }
}

// Stub implementations when GPU acceleration is disabled
#[cfg(not(feature = "gpu-acceleration"))]
pub struct CompiledShader;

#[cfg(not(feature = "gpu-acceleration"))]
pub struct GpuBuffer;

#[cfg(not(feature = "gpu-acceleration"))]
pub struct ComputePipeline;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(feature = "gpu-acceleration")]
    fn test_shader_compilation() {
        // Simple compute shader source
        let source = r#"
            #version 450
            layout(local_size_x = 1) in;
            void main() {}
        "#;

        // This test requires Vulkan runtime, so we just verify it compiles
        // Actual execution test would need a VulkanContext
    }
}
