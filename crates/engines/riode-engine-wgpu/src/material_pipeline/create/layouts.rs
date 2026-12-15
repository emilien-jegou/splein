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
    // The instance lane reads the same ring as an array of slots — the whole ring, and *without* a
    // dynamic offset. A dynamic offset is checked as `offset + dynamic + size <= buffer size`, so a
    // binding that covers the ring has no room to be offset at all; the base slot travels in
    // binding 0 instead, as a value (`BatchBase`).
    //
    // The bound is the **slot**, not `ElementGeo`: an array's element is a `GeoSlot`, the struct
    // padded out to the ring's 256-byte stride, and wgpu compares `min_binding_size` against that
    // element's size. Declared at 80 bytes it read as "the binding is smaller than the array
    // element it starts" and the pipeline failed to build ("Buffer structure size 256 … greater
    // than the given `min_binding_size`, which is 80"), which is what the lane reported the first
    // time it actually drew a batch.
    let slots = wgpu::BindGroupLayoutEntry {
        visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
        binding: 1,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: wgpu::BufferSize::new(u64::from(
                super::super::super::compose::GEO_SLOT_BYTES as u32,
            )),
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
    //
    // The batch's payload is an array over the whole ring, so — for the reason `stage` gives — it
    // takes no dynamic offset either: which slot the elements start at arrives in the header that
    // group 0's offset names.
    let (ty, min_binding_size, dynamic) = match lane {
        Lane::One => (
            wgpu::BufferBindingType::Uniform,
            binding_size(uniform_size),
            true,
        ),
        Lane::Instances => (
            wgpu::BufferBindingType::Storage { read_only: true },
            u64::try_from(super::super::super::compose::param_slot_bytes(uniform_size))
                .unwrap_or(u64::MAX),
            false,
        ),
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("riode-material-uniform-layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            visibility: wgpu::ShaderStages::FRAGMENT,
            binding: 0,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: dynamic,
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
