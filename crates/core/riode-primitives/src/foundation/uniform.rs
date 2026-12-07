// Responsibility: The lane writers a pass composes its parameters with — the one place a parameter
// becomes a number in a uniform block.

/// Write `value` into the parameter lane at `index`.
///
/// A pass fills the lanes the composer hands it, so the index is a lane index and not a byte
/// offset: nothing here can split a float in half, and a lane past the end of the slice is
/// dropped rather than panicking. That is the contract the composer holds by construction — it
/// allocates `pass.param_lanes()` of them — and a writer cannot break it.
pub fn write_lane(lanes: &mut [f32], index: usize, value: f32) {
    if let Some(slot) = lanes.get_mut(index) {
        *slot = value;
    }
}

/// Write `values` contiguously, the first one at lane `start`.
///
/// Contiguity is what makes this worth naming: a `vec4` field is four lanes at a
/// known offset, and the call site keeps that offset visible (`write_lanes(lanes, 8, &corners)`).
pub fn write_lanes(lanes: &mut [f32], start: usize, values: &[f32]) {
    for (offset, value) in values.iter().enumerate() {
        write_lane(lanes, start + offset, *value);
    }
}
