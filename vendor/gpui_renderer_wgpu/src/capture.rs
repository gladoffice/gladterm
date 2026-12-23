//! Added by GladTerm. Copy the next frame of a window into memory. Nothing
//! runs or allocates until somebody asks for a picture.
use anyhow::{Context as _, Result};
use gpui::{DevicePixels, Size};
use std::{cell::RefCell, sync::Arc, time::Duration};

type Done = Box<dyn FnOnce(Result<CapturedFrame>)>;

thread_local! {
    static NEXT: RefCell<Option<Done>> = const { RefCell::new(None) };
}

/// Hand over a copy of the next frame that this thread draws. Call it from a
/// next-frame callback that also makes its window dirty. GPUI draws that window
/// right after its callbacks. `done` is dropped if nothing could be drawn.
pub fn capture_next_frame(done: impl FnOnce(Result<CapturedFrame>) + 'static) {
    NEXT.set(Some(Box::new(done)));
}

pub(crate) fn take() -> Option<Done> {
    NEXT.take()
}

/// A window that cannot draw must not leave its request to the next window.
pub fn discard_capture() {
    drop(NEXT.take());
}

/// A frame on its way from the GPU.
pub struct CapturedFrame {
    device: Arc<wgpu::Device>,
    buffer: wgpu::Buffer,
    submission: wgpu::SubmissionIndex,
    width: u32,
    height: u32,
    stride: u32,
    bgra: bool,
}

impl CapturedFrame {
    pub(crate) fn target(
        device: &wgpu::Device,
        size: Size<DevicePixels>,
        format: wgpu::TextureFormat,
    ) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("capture_target"),
            size: wgpu::Extent3d {
                width: size.width.0 as u32,
                height: size.height.0 as u32,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }

    pub(crate) fn copy(
        device: &Arc<wgpu::Device>,
        queue: &wgpu::Queue,
        texture: &wgpu::Texture,
    ) -> Result<Self> {
        let bgra = match texture.format() {
            wgpu::TextureFormat::Bgra8Unorm => true,
            wgpu::TextureFormat::Rgba8Unorm => false,
            format => anyhow::bail!("Cannot copy a window in the format {format:?}."),
        };
        let (width, height) = (texture.width(), texture.height());
        let stride = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("capture_buffer"),
            size: u64::from(stride) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("capture_encoder"),
        });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: Some(height),
                },
            },
            texture.size(),
        );
        let submission = queue
            .submit(std::iter::once(encoder.finish()))
            .context("The GPU did not accept the copy.")?;
        Ok(Self {
            device: device.clone(),
            buffer,
            submission,
            width,
            height,
            stride,
            bgra,
        })
    }

    /// Wait for the GPU. Call it off the UI thread. Returns the width, the
    /// height and three bytes per pixel: red, green and blue.
    pub fn read(self) -> Result<(u32, u32, Vec<u8>)> {
        let limit = Duration::from_secs(10);
        let (sender, receiver) = std::sync::mpsc::channel();
        let slice = self.buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(self.submission),
                timeout: Some(limit),
            })
            .context("The GPU did not finish the picture.")?;
        receiver
            .recv_timeout(limit)
            .context("The GPU did not finish the picture.")?
            .context("Cannot read the picture from the GPU.")?;
        let data = slice.get_mapped_range()?;
        let mut pixels = Vec::with_capacity(self.width as usize * self.height as usize * 3);
        for row in data.chunks_exact(self.stride as usize) {
            for pixel in row[..self.width as usize * 4].chunks_exact(4) {
                let [a, g, b] = [pixel[0], pixel[1], pixel[2]];
                pixels.extend(if self.bgra { [b, g, a] } else { [a, g, b] });
            }
        }
        Ok((self.width, self.height, pixels))
    }
}
