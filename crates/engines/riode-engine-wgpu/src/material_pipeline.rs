// Responsibility: Caches compiled WGSL shaders, pipelines, and permanent dynamic uniform bind groups.

use riode::foundation::LayerPaint;
use rustc_hash::FxHashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

type MaterialComposition = Arc<riode_primitives::ComposedMaterialShader>;
type EffectComposition = Arc<riode_primitives::ComposedEffectShader>;
const MAX_COMPOSITIONS_PER_KIND: usize = 256;

fn remember_composition<T>(
    cache: &mut FxHashMap<u64, Vec<(LayerPaint, Arc<T>)>>,
    count: &mut usize,
    signature: u64,
    paint: &LayerPaint,
    composed: Arc<T>,
) {
    cache
        .entry(signature)
        .or_default()
        .push((paint.clone(), composed));
    *count += 1;
    while *count > MAX_COMPOSITIONS_PER_KIND {
        let Some(key) = cache.keys().next().copied() else {
            break;
        };
        let remove_bucket = if let Some(entries) = cache.get_mut(&key) {
            entries.pop();
            entries.is_empty()
        } else {
            false
        };
        if remove_bucket {
            cache.remove(&key);
        }
        *count -= 1;
    }
}

fn paint_signature(paint: &LayerPaint) -> u64 {
    let mut hasher = rustc_hash::FxHasher::default();
    let pointers = [
        paint
            .underlay
            .as_ref()
            .map(|chain| Arc::as_ptr(&chain.stages) as usize)
            .unwrap_or(0),
        paint
            .shape
            .as_ref()
            .map(|chain| Arc::as_ptr(&chain.stages) as usize)
            .unwrap_or(0),
        paint
            .surface
            .as_ref()
            .map(|chain| Arc::as_ptr(&chain.stages) as usize)
            .unwrap_or(0),
        paint
            .after_children
            .as_ref()
            .map(|chain| Arc::as_ptr(&chain.stages) as usize)
            .unwrap_or(0),
        paint
            .composite
            .as_ref()
            .map(|chain| Arc::as_ptr(&chain.stages) as usize)
            .unwrap_or(0),
    ];
    pointers.hash(&mut hasher);
    hasher.finish()
}

pub struct MaterialPipelineEntry {
    pub pipeline: wgpu::RenderPipeline,
    pub geo_bind_layout: wgpu::BindGroupLayout,
    pub geo_bind_group: wgpu::BindGroup,
    pub uniform_bind_layout: Option<wgpu::BindGroupLayout>,
    pub uniform_bind_group: Option<wgpu::BindGroup>,
}

pub struct EffectPipelineEntry {
    pub pipeline: wgpu::RenderPipeline,
    pub geo_bind_layout: wgpu::BindGroupLayout,
    pub geo_bind_group: wgpu::BindGroup,
    pub tex_bind_layout: wgpu::BindGroupLayout,
}

#[derive(Default)]
pub struct MaterialPipelineCache {
    pipelines: FxHashMap<Arc<str>, MaterialPipelineEntry>,
    effects: FxHashMap<Arc<str>, EffectPipelineEntry>,
    material_compositions: FxHashMap<u64, Vec<(LayerPaint, MaterialComposition)>>,
    overlay_compositions: FxHashMap<u64, Vec<(LayerPaint, MaterialComposition)>>,
    effect_compositions: FxHashMap<u64, Vec<(LayerPaint, EffectComposition)>>,
    material_composition_count: usize,
    overlay_composition_count: usize,
    effect_composition_count: usize,
}

impl MaterialPipelineCache {
    pub fn compose_material(&mut self, paint: &LayerPaint) -> MaterialComposition {
        let signature = paint_signature(paint);
        if let Some(cached) = self
            .material_compositions
            .get(&signature)
            .and_then(|entries| {
                entries
                    .iter()
                    .find(|(key, _)| key.ptr_eq(paint))
                    .map(|(_, composed)| composed.clone())
            })
        {
            return cached;
        }
        let composed = Arc::new(riode_primitives::compose_material_shader(paint));
        remember_composition(
            &mut self.material_compositions,
            &mut self.material_composition_count,
            signature,
            paint,
            composed.clone(),
        );
        composed
    }

    pub fn compose_after_children(&mut self, paint: &LayerPaint) -> MaterialComposition {
        let signature = paint_signature(paint);
        if let Some(cached) = self
            .overlay_compositions
            .get(&signature)
            .and_then(|entries| {
                entries
                    .iter()
                    .find(|(key, _)| key.ptr_eq(paint))
                    .map(|(_, composed)| composed.clone())
            })
        {
            return cached;
        }
        let composed = Arc::new(riode_primitives::compose_after_children_shader(paint));
        remember_composition(
            &mut self.overlay_compositions,
            &mut self.overlay_composition_count,
            signature,
            paint,
            composed.clone(),
        );
        composed
    }

    pub fn compose_effect(&mut self, paint: &LayerPaint) -> EffectComposition {
        let signature = paint_signature(paint);
        if let Some(cached) = self
            .effect_compositions
            .get(&signature)
            .and_then(|entries| {
                entries
                    .iter()
                    .find(|(key, _)| key.ptr_eq(paint))
                    .map(|(_, composed)| composed.clone())
            })
        {
            return cached;
        }
        let composed = Arc::new(riode_primitives::compose_effect_shader(paint));
        remember_composition(
            &mut self.effect_compositions,
            &mut self.effect_composition_count,
            signature,
            paint,
            composed.clone(),
        );
        composed
    }

    pub fn get_or_create(
        &mut self,
        device: &wgpu::Device,
        material_geo_buf: &wgpu::Buffer,
        material_uniform_buf: &wgpu::Buffer,
        wgsl: &str,
        has_uniforms: bool,
        target_format: wgpu::TextureFormat,
    ) -> &MaterialPipelineEntry {
        if !self.pipelines.contains_key(wgsl) {
            let entry = create_material_pipeline(
                device,
                material_geo_buf,
                material_uniform_buf,
                wgsl,
                has_uniforms,
                target_format,
            );
            self.pipelines.insert(Arc::from(wgsl), entry);
        }
        self.pipelines
            .get(wgsl)
            .expect("inserted material pipeline")
    }

    pub fn get_or_create_effect(
        &mut self,
        device: &wgpu::Device,
        ortho_buf: &wgpu::Buffer,
        material_geo_buf: &wgpu::Buffer,
        wgsl: &str,
        has_uniforms: bool,
        target_format: wgpu::TextureFormat,
    ) -> &EffectPipelineEntry {
        if !self.effects.contains_key(wgsl) {
            let entry = create_effect_pipeline(
                device,
                ortho_buf,
                material_geo_buf,
                wgsl,
                has_uniforms,
                target_format,
            );
            self.effects.insert(Arc::from(wgsl), entry);
        }
        self.effects.get(wgsl).expect("inserted effect pipeline")
    }
}

fn create_material_pipeline(
    device: &wgpu::Device,
    material_geo_buf: &wgpu::Buffer,
    material_uniform_buf: &wgpu::Buffer,
    wgsl: &str,
    has_uniforms: bool,
    target_format: wgpu::TextureFormat,
) -> MaterialPipelineEntry {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("riode-material-module"),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });

    let geo_bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("riode-material-geo-layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            binding: 0,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new(48),
            },
            count: None,
        }],
    });

    let geo_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("riode-material-geo-bg-cached"),
        layout: &geo_bind_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: material_geo_buf,
                offset: 0,
                size: wgpu::BufferSize::new(48),
            }),
        }],
    });

    let (uniform_bind_layout, uniform_bind_group) = if has_uniforms {
        let u_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("riode-material-uniform-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                visibility: wgpu::ShaderStages::FRAGMENT,
                binding: 0,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(256),
                },
                count: None,
            }],
        });
        let u_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("riode-material-uniform-bg-cached"),
            layout: &u_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: material_uniform_buf,
                    offset: 0,
                    size: wgpu::BufferSize::new(256),
                }),
            }],
        });
        (Some(u_layout), Some(u_bg))
    } else {
        (None, None)
    };

    let mut layouts = vec![&geo_bind_layout];
    if let Some(ref u_layout) = uniform_bind_layout {
        layouts.push(u_layout);
    }

    let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("riode-material-pipe-layout"),
        bind_group_layouts: &layouts,
        push_constant_ranges: &[],
    });

    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("riode-material-pipeline"),
        layout: Some(&pipe_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: "vs_main",
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: "fs_main",
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    });

    MaterialPipelineEntry {
        pipeline,
        geo_bind_layout,
        geo_bind_group,
        uniform_bind_layout,
        uniform_bind_group,
    }
}

fn create_effect_pipeline(
    device: &wgpu::Device,
    ortho_buf: &wgpu::Buffer,
    material_geo_buf: &wgpu::Buffer,
    wgsl: &str,
    has_uniforms: bool,
    target_format: wgpu::TextureFormat,
) -> EffectPipelineEntry {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("riode-effect-module"),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });

    let geo_bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("riode-effect-geo-layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                visibility: wgpu::ShaderStages::VERTEX,
                binding: 0,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                visibility: wgpu::ShaderStages::FRAGMENT,
                binding: 1,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(32),
                },
                count: None,
            },
        ],
    });

    let geo_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("riode-effect-g0-bg-cached"),
        layout: &geo_bind_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: ortho_buf,
                    offset: 0,
                    size: None,
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: material_geo_buf,
                    offset: 0,
                    size: wgpu::BufferSize::new(32),
                }),
            },
        ],
    });

    let mut g1_entries = vec![
        wgpu::BindGroupLayoutEntry {
            visibility: wgpu::ShaderStages::FRAGMENT,
            binding: 0,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        },
        wgpu::BindGroupLayoutEntry {
            visibility: wgpu::ShaderStages::FRAGMENT,
            binding: 1,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        },
        wgpu::BindGroupLayoutEntry {
            visibility: wgpu::ShaderStages::FRAGMENT,
            binding: 2,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        },
    ];

    if has_uniforms {
        g1_entries.push(wgpu::BindGroupLayoutEntry {
            visibility: wgpu::ShaderStages::FRAGMENT,
            binding: 3,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new(256),
            },
            count: None,
        });
    }

    let tex_bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("riode-effect-tex-layout"),
        entries: &g1_entries,
    });

    let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("riode-effect-pipe-layout"),
        bind_group_layouts: &[&geo_bind_layout, &tex_bind_layout],
        push_constant_ranges: &[],
    });

    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("riode-effect-pipeline"),
        layout: Some(&pipe_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: "vs_main",
            compilation_options: Default::default(),
            buffers: &[crate::pipeline::RectVertex::layout()],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: "fs_main",
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    });

    EffectPipelineEntry {
        pipeline,
        geo_bind_layout,
        geo_bind_group,
        tex_bind_layout,
    }
}
