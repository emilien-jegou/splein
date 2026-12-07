// Responsibility: Test doubles for a paint that samples past its own box.

use riode::foundation::{Geo, Needs, Outsets, Pass, Reach};

/// A reader that samples `reach` px past its own box, wherever in the bundle it lives.
#[derive(Clone, Copy)]
pub(crate) struct SamplingReader(pub(crate) f32);

impl Pass for SamplingReader {
    fn own_body(&self) -> Option<&'static str> {
        Some("fn pass_apply(payload: ptr<function, FragmentPayload>) {}\n")
    }
    fn param_lanes(&self) -> usize {
        0
    }
    fn params(&self, _geo: &Geo, _buffer: &mut [f32]) {}
    fn needs(&self) -> Needs {
        Needs::backdrop(true)
    }
    fn reach(&self, _geo: &Geo) -> Reach {
        Reach::sampling(Outsets::all(self.0))
    }
}
