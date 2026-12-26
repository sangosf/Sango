//! Vulkan images shared with a console's OpenGL display renderer
//! ([`sango_match::DisplayShare`]): made here, on the window's own
//! device, with memory OpenGL can import, so a frame goes from the
//! renderer to the window without a trip through the CPU.
//!
//! Only on the Vulkan backend (the window's usual one on Windows); on any
//! other, [`SharedImages::new`] gives `None` and frames come as before.

use std::sync::Arc;

use ash::vk;
use sango_match::DisplayShare;

/// The images, as `wgpu` textures, and the share the console draws into.
pub struct SharedImages {
    pub share: Arc<DisplayShare>,
    pub textures: Vec<wgpu::Texture>,
    pub views: Vec<wgpu::TextureView>,
}

impl std::fmt::Debug for SharedImages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.share.fmt(f)
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn CloseHandle(handle: isize) -> i32;
}

/// An open handle to an image's memory, closed on drop. It keeps the
/// memory itself alive too, after the image is gone.
struct Handle(isize);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// One image: what OpenGL needs to import it, and the `wgpu` texture.
struct Made {
    handle: Handle,
    mem_size: u64,
    texture: wgpu::Texture,
}

impl SharedImages {
    /// [`DisplayShare::IMAGES`] images of `width` x `height` in `format`
    /// (`Rgba8Unorm` or `Rgba8UnormSrgb`), or `None` when the device isn't
    /// Vulkan or can't export them.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, width: u32, height: u32, format: wgpu::TextureFormat) -> Option<Self> {
        let srgb = match format {
            wgpu::TextureFormat::Rgba8Unorm => false,
            wgpu::TextureFormat::Rgba8UnormSrgb => true,
            _ => return None,
        };
        let mut made = Vec::new();
        for _ in 0..DisplayShare::IMAGES {
            match unsafe { make_image(device, width, height, format) } {
                Some(m) => made.push(m),
                None => {
                    if !made.is_empty() {
                        log::warn!("display share: an image could not be made; frames are copied as before");
                    }
                    return None;
                }
            }
        }
        // Each image used once now, while nothing draws into it yet: its
        // first use moves it out of the undefined layout, which may drop
        // what is in it. After this the window only ever samples them.
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("display share touch"),
            size: 256,
            usage: wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("display share touch") });
        for m in &made {
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: &m.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: None, rows_per_image: None },
                },
                wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            );
        }
        queue.submit([encoder.finish()]);

        let mem_size = made[0].mem_size;
        let (handles, textures): (Vec<Handle>, Vec<wgpu::Texture>) = made.into_iter().map(|m| (m.handle, m.texture)).unzip();
        // The handles go with the share, which the console holds as well,
        // not with the textures, which are the window's alone.
        let share = Arc::new(DisplayShare::new(
            handles.iter().map(|h| h.0 as u64).collect(),
            mem_size,
            width,
            height,
            srgb,
            Box::new(handles),
        ));
        let views = textures.iter().map(|t| t.create_view(&wgpu::TextureViewDescriptor::default())).collect();
        Some(Self { share, textures, views })
    }
}

unsafe fn make_image(device: &wgpu::Device, width: u32, height: u32, format: wgpu::TextureFormat) -> Option<Made> {
    let hal = unsafe { device.as_hal::<wgpu::hal::api::Vulkan>() }?;
    let raw = hal.raw_device().clone();
    let instance = hal.shared_instance().raw_instance().clone();
    let physical = hal.raw_physical_device();
    let vk_format = if format == wgpu::TextureFormat::Rgba8UnormSrgb {
        vk::Format::R8G8B8A8_SRGB
    } else {
        vk::Format::R8G8B8A8_UNORM
    };

    let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(vk::ExternalMemoryHandleTypeFlags::OPAQUE_WIN32);
    let info = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(vk_format)
        .extent(vk::Extent3D { width, height, depth: 1 })
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(
            vk::ImageUsageFlags::SAMPLED
                | vk::ImageUsageFlags::TRANSFER_SRC
                | vk::ImageUsageFlags::TRANSFER_DST
                | vk::ImageUsageFlags::COLOR_ATTACHMENT,
        )
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .push_next(&mut external);
    let image = unsafe { raw.create_image(&info, None) }.ok()?;
    let req = unsafe { raw.get_image_memory_requirements(image) };
    let props = unsafe { instance.get_physical_device_memory_properties(physical) };
    let Some(type_index) = (0..props.memory_type_count).find(|&i| {
        req.memory_type_bits & (1 << i) != 0
            && props.memory_types[i as usize].property_flags.contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
    }) else {
        unsafe { raw.destroy_image(image, None) };
        return None;
    };
    let mut export = vk::ExportMemoryAllocateInfo::default().handle_types(vk::ExternalMemoryHandleTypeFlags::OPAQUE_WIN32);
    let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
    let alloc = vk::MemoryAllocateInfo::default()
        .allocation_size(req.size)
        .memory_type_index(type_index)
        .push_next(&mut export)
        .push_next(&mut dedicated);
    let memory = match unsafe { raw.allocate_memory(&alloc, None) } {
        Ok(m) => m,
        Err(_) => {
            unsafe { raw.destroy_image(image, None) };
            return None;
        }
    };
    let cleanup = |raw: &ash::Device| unsafe {
        raw.destroy_image(image, None);
        raw.free_memory(memory, None);
    };
    if unsafe { raw.bind_image_memory(image, memory, 0) }.is_err() {
        cleanup(&raw);
        return None;
    }
    let win32 = ash::khr::external_memory_win32::Device::new(&instance, &raw);
    let handle = match unsafe {
        win32.get_memory_win32_handle(
            &vk::MemoryGetWin32HandleInfoKHR::default()
                .memory(memory)
                .handle_type(vk::ExternalMemoryHandleTypeFlags::OPAQUE_WIN32),
        )
    } {
        Ok(h) if h != 0 => Handle(h),
        _ => {
            cleanup(&raw);
            return None;
        }
    };

    let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
    let drop_raw = raw.clone();
    let hal_texture = unsafe {
        hal.texture_from_raw(
            image,
            &wgpu::hal::TextureDescriptor {
                label: Some("display share"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUses::RESOURCE | wgpu::TextureUses::COPY_SRC,
                memory_flags: wgpu::hal::MemoryFlags::empty(),
                view_formats: Vec::new(),
            },
            Some(Box::new(move || unsafe {
                drop_raw.destroy_image(image, None);
                drop_raw.free_memory(memory, None);
            })),
        )
    };
    drop(hal);
    let texture = unsafe {
        device.create_texture_from_hal::<wgpu::hal::api::Vulkan>(
            hal_texture,
            &wgpu::TextureDescriptor {
                label: Some("display share"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            },
        )
    };
    Some(Made { handle, mem_size: req.size, texture })
}
