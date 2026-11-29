// Responsibility: Writes f32 uniform lanes into the byte buffer a pass streams to the backend.

/// Write `value` into the f32 lane at `index`.
///
/// A WGSL uniform struct is a sequence of 4-byte lanes, so every field write is
/// `lane * 4..lane * 4 + 4`: this is the one operation every `Pass::write_uniforms`
/// repeats. Panics on a short buffer, which is the same contract `Pass::uniform_size`
/// holds — the size that decides the shader layout also decides the buffer.
pub fn write_lane(buffer: &mut [u8], index: usize, value: f32) {
    buffer[index * 4..(index + 1) * 4].copy_from_slice(&value.to_ne_bytes());
}

/// Write `lanes` contiguously, the first one at lane `start`.
///
/// Contiguity is what makes this worth naming: a `vec4` field is four lanes at a
/// known offset, and the call site keeps that offset visible (`write_lanes(buffer, 8, &corners)`).
pub fn write_lanes(buffer: &mut [u8], start: usize, lanes: &[f32]) {
    for (offset, lane) in lanes.iter().enumerate() {
        write_lane(buffer, start + offset, *lane);
    }
}
