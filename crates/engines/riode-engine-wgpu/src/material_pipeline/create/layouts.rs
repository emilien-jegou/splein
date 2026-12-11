// Responsibility: The bind group layouts a material pipeline is built against, one arm per lane.

use super::super::super::compose::Lane;

/// Bytes of the dynamic uniform binding holding `ElementGeo`.
pub(super) fn element_geo_bytes() -> u64 {
    crate::material_pipeline::ELEMENT_GEO_BYTES
}

/// Rounds a uniform struct size the way the generated shader declares it.
///
/// The generated shader declares `array<vec4<f32>, total/16>`, so the binding must expose the whole
/// composed struct, not a fixed 256 bytes (a shadow alone is ~240 B and any second stage overflows
/// it).
pub(super) fn binding_size(uniform_size: usize) -> u64 {
    uniform_size.max(16).next_multiple_of(16) as u64
}

pub(super) fn geo_layout(device: &wgpu::Device, lane: Lane) -> wgpu::BindGroupLayout {
    let uniform = wgpu::BindGroupLayoutEntry {
        visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
        binding: 0,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: true,
            min_binding_size: wgpu::BufferSize::new(element_geo_bytes()),
        },
        count: None,
    };
    // The instance lane reads the same ring as an array of slots, at the same base offset: the
    // dynamic offset is the batch's first slot either way, so both bindings take it.
    let slots = wgpu::BindGroupLayoutEntry {
        visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
        binding: 1,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: true,
            min_binding_size: wgpu::BufferSize::new(element_geo_bytes()),
        },
        count: None,
    };
    let entries = match lane {
        Lane::One => vec![uniform],
        Lane::Instances => vec![uniform, slots],
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("riode-material-geo-layout"),
        entries: &entries,
    })
}

pub(super) fn uniform_layout(
    device: &wgpu::Device,
    uniform_size: usize,
    lane: Lane,
) -> wgpu::BindGroupLayout {
    // An instance's payload slot is the ring's stride, not the block's size: the shader's
    // `ParamSlot` is padded out to exactly this, and the two cannot be read independently.
    let (ty, min_binding_size) = match lane {
        Lane::One => (wgpu::BufferBindingType::Uniform, binding_size(uniform_size)),
        Lane::Instances => (
            wgpu::BufferBindingType::Storage { read_only: true },
            u64::try_from(super::super::super::compose::param_slot_bytes(uniform_size))
                .unwrap_or(u64::MAX),
        ),
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("riode-material-uniform-layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            visibility: wgpu::ShaderStages::FRAGMENT,
            binding: 0,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new(min_binding_size),
            },
            count: None,
        }],
    })
}

/// The capture's layout: the same texture and filtering sampler the composite phase binds,
/// in the group after the uniforms (see `super::super::super::compose::capture_group`).
pub(super) fn capture_layout(device: &wgpu::Device, label: &str) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[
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
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}
