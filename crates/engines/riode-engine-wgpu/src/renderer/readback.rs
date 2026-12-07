// Single responsibility: Offscreen readback staging and synchronous texture map.

use super::imports::*;

struct UnmapOnDrop<'a>(&'a wgpu::Buffer);

impl Drop for UnmapOnDrop<'_> {
    fn drop(&mut self) {
        self.0.unmap();
    }
}

pub struct ReadbackBuffer {
    cached: Option<(u32, u32, wgpu::Buffer)>,
    /// The display encoding of the persistent target: an 8-bit resolve, because the target
    /// itself is [`crate::formats::INTERMEDIATE`] and a copy cannot change format.
    resolve: Option<Resolve>,
    /// GPU byte booking for the staging buffer and the resolve target.
    _gpu: Option<GpuAllocation>,
}

/// The 8-bit, display-encoded image the readback copies from.
struct Resolve {
    width: u32,
    height: u32,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
}

/// The readback hands out what a display would show, not the linear intermediate.
const DISPLAY: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

impl ReadbackBuffer {
    /// GPU bytes held by the readback staging buffer.
    #[must_use]
    pub fn gpu_memory_report(&self) -> GpuMemoryReport {
        match &self._gpu {
            Some(gpu) => GpuMemoryReport {
                allocated_bytes: gpu.bytes(),
                buffer_objects: 1,
                ..GpuMemoryReport::default()
            },
            None => GpuMemoryReport::default(),
        }
    }
}

impl ReadbackBuffer {
    pub fn new() -> Self {
        Self {
            cached: None,
            resolve: None,
            _gpu: None,
        }
    }

    pub fn readback_rgba8(&mut self, gpu: &WgpuContext) -> Result<Vec<u8>, BackendError> {
        let (w, h) = (gpu.config.width.max(1), gpu.config.height.max(1));
        let pitch = ((w * 4).div_ceil(256) * 256) as usize;
        self.ensure_resolve(gpu, w, h);
        self.ensure_staging(gpu, w, h, (pitch * h as usize) as u64);
        let resolve = self.resolve.as_ref().expect("resolve target");
        let buf = &self.cached.as_ref().expect("staging buffer").2;

        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("riode-wgpu-readback"),
            });
        resolve_into(&mut encoder, resolve);
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &resolve.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(counts::fitted(pitch)),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        gpu.queue.submit(Some(encoder.finish()));

        let slice = buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            drop(tx.send(r));
        });
        gpu.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .map_err(|e| BackendError::raster(format!("device poll failed: {e:?}")))?;
        rx.recv()
            .map_err(|_| BackendError::raster("readback map channel closed"))?
            .map_err(|e| BackendError::raster(format!("readback map failed: {e:?}")))?;

        let _unmap = UnmapOnDrop(buf);
        let out = {
            let mapped = slice
                .get_mapped_range()
                .map_err(|e| BackendError::raster(format!("readback map failed: {e:?}")))?;
            let mut tight = vec![0u8; (w * h * 4) as usize];
            for y in 0..h as usize {
                tight[y * w as usize * 4..(y + 1) * w as usize * 4]
                    .copy_from_slice(&mapped[y * pitch..y * pitch + w as usize * 4]);
            }
            tight
        };
        Ok(out)
    }
}

impl ReadbackBuffer {
    /// The staging buffer the resolve is copied into, sized to the frame.
    fn ensure_staging(&mut self, gpu: &WgpuContext, width: u32, height: u32, size: u64) {
        let stale = match &self.cached {
            Some((bw, bh, _)) => *bw != width || *bh != height,
            None => true,
        };
        if !stale {
            return;
        }
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("riode-wgpu-readback"),
            size: size.max(256),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        self.cached = Some((width, height, buffer));
        self._gpu = Some(GpuAllocation::buffer(gpu.meter(), size.max(256)));
    }

    /// The display-encoded resolve target, sized to the frame, rebuilt on a resize.
    fn ensure_resolve(&mut self, gpu: &WgpuContext, width: u32, height: u32) {
        let stale = self
            .resolve
            .as_ref()
            .is_none_or(|resolve| resolve.width != width || resolve.height != height);
        if stale {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("riode-wgpu-readback-resolve"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DISPLAY,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let layout = gpu.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("riode-wgpu-readback-bg-layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });
            let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor::default());
            let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("riode-wgpu-readback-bg"),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&gpu.persistent_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                ],
            });
            // The resolve is the same policy the display gets: this reads back the frame the
            // window would show, and a probe comparing the two arms must not also be comparing
            // two filters.
            let pipeline = crate::pipeline::create_blit_pipeline(
                &gpu.device,
                &layout,
                BlitSpec {
                    format: DISPLAY,
                    render_scale: gpu.render_scale,
                    dither: gpu.options().dither,
                },
                gpu.pipeline_cache.handle(),
            );
            self.resolve = Some(Resolve {
                width,
                height,
                texture,
                view,
                bind_group,
                pipeline,
            });
        }
    }
}

/// Runs the blit that turns the linear intermediate into `DISPLAY` pixels.
fn resolve_into(encoder: &mut wgpu::CommandEncoder, resolve: &Resolve) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("riode-wgpu-readback-resolve"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &resolve.view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        occlusion_query_set: None,
        timestamp_writes: None,
        multiview_mask: None,
    });
    pass.set_pipeline(&resolve.pipeline);
    pass.set_bind_group(0, &resolve.bind_group, &[]);
    // Six vertices: the shader's quad is two triangles, and one of them is half the frame.
    pass.draw(0..6, 0..1);
}

impl Default for ReadbackBuffer {
    fn default() -> Self {
        Self::new()
    }
}
