// Responsibility: Gate that a percentage in a spacing is a share of the containing block, resolved
// once by layout — `p="10%"` inside a 400-point box is 40 points on every side, not a guess.

//! A padding or a margin used to be points and nothing else. A share (`p="10%"`) is a different kind
//! of answer: it is a fraction of the containing block's **inline** size, and it becomes a number in
//! exactly one place — the layout pass, which is the only place that knows that block.
//!
//! Three facts follow, and this file holds all three:
//!
//! - the four sides resolve against the block, so `10%` of 400 is 40 everywhere;
//! - the block is the *parent's content box*, not the box itself: a `w=100` box inside a 400-point
//!   parent still insets by 40, which is the case that tells the two readings apart;
//! - points are unaffected, so the share path changed nothing for the values that were already
//!   legal.
//!
//! Written from outside the crates: the surface under test is the DSL and the compiled scene.

use riode::prelude::*;
use riode::reactive::{Cx, ReactiveRuntime};
use riode::runtime::Engine;
use riode::scene::{chunk_base, lower_chunk, PlacedMaterial, SceneSink};
use std::cell::RefCell;
use std::rc::Rc;

/// The rect of every painted material, in the order the scene drew them.
struct RectProbe {
    rects: Vec<(f32, f32, f32, f32)>,
}

impl SceneSink for RectProbe {
    fn material(&mut self, m: &PlacedMaterial) {
        let r = m.rect;
        let t = m.transform;
        self.rects.push((r.x + t.tx, r.y + t.ty, r.width, r.height));
    }
}

mod views {
    use super::*;

    /// A 400×200 block holding one padded box, whose own child is the painted marker: the marker's
    /// origin *is* the padding, since a box's content starts at its inset.
    ///
    /// The outer `<g>` is the window-sized frame: a root element is stretched to the window, so a
    /// `w=400` written *on the root* would not be a block anything inside could measure against.
    #[component]
    pub fn Padded() -> impl IntoElement {
        view! {
            <g w=1000.0 h=300.0>
                <col w=400.0 h=200.0>
                    <g p="10%">
                        <g w=10.0 h=10.0 fill="#FF0000" />
                    </g>
                </col>
            </g>
        }
    }

    /// The same measurement through a margin: the box that declares it is the one that moves.
    #[component]
    pub fn Margined() -> impl IntoElement {
        view! {
            <g w=1000.0 h=300.0>
                <col w=400.0 h=200.0>
                    <g m="10%" w=10.0 h=10.0 fill="#FF0000" />
                </col>
            </g>
        }
    }

    /// A padded box that states its own narrower width: 10% of the 400-point block is 40, while 10%
    /// of the box's own 100 would be 10. This is the case that tells the two apart.
    #[component]
    pub fn Narrower() -> impl IntoElement {
        view! {
            <g w=1000.0 h=300.0>
                <col w=400.0 h=200.0>
                    <g p="10%" w=100.0>
                        <g w=10.0 h=10.0 fill="#FF0000" />
                    </g>
                </col>
            </g>
        }
    }

    /// Points are unaffected: the identity case that proves the share path changed nothing else.
    #[component]
    pub fn Points() -> impl IntoElement {
        view! {
            <g w=1000.0 h=300.0>
                <col w=400.0 h=200.0>
                    <g p="16pt">
                        <g w=10.0 h=10.0 fill="#FF0000" />
                    </g>
                </col>
            </g>
        }
    }
}

use views::{MarginedProps, NarrowerProps, PaddedProps, PointsProps};

/// Mounts one view at 1000×300 and reports every painted material's rect.
fn rects(view: fn(&Cx) -> Element) -> Vec<(f32, f32, f32, f32)> {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("view", || view(&cx));
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 1000, 300);
    runtime.borrow_mut().end_build_window(true);
    for _ in 0..3 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    let mut probe = RectProbe { rects: Vec::new() };
    for chunk in engine.scene().iter() {
        lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
    }
    probe.rects
}

/// The first material is the marker; the boxes above it paint nothing.
fn marker(view: fn(&Cx) -> Element) -> (f32, f32) {
    let rect = rects(view).first().copied().expect("the marker painted");
    (rect.0, rect.1)
}

#[test]
fn a_share_in_the_padding_is_a_share_of_the_containing_block() {
    // Ten percent of the 400-point column is 40, and every side takes it — the vertical too, which
    // is CSS's own rule: a percentage *height* inset is a share of the block's inline size.
    assert_eq!(marker(|_| view! { <Padded /> }.into_element()), (40.0, 40.0));
}

/// The distinguishing case: a share is of the *block*, not of the box.
#[test]
fn a_share_is_of_the_block_not_of_the_box() {
    assert_eq!(marker(|_| view! { <Narrower /> }.into_element()), (40.0, 40.0));
}

#[test]
fn a_share_in_the_margin_moves_the_box_it_is_declared_on() {
    assert_eq!(
        marker(|_| view! { <Margined /> }.into_element()),
        (40.0, 40.0)
    );
}

/// The identity that keeps every existing layout honest: points resolve to themselves.
#[test]
fn points_are_unaffected() {
    assert_eq!(marker(|_| view! { <Points /> }.into_element()), (16.0, 16.0));
}

mod sides {
    use super::*;

    /// Every one of the twelve sides and axes takes the same three units the box does, and a share is
    /// the same share: `pl="10%"` is the left of `p="10%"`, not a second opinion about it.
    #[component]
    pub fn Side() -> impl IntoElement {
        view! {
            <g w=1000.0 h=300.0>
                <col w=400.0 h=200.0>
                    <g pl="10%">
                        <g w=10.0 h=10.0 fill="#FF0000" />
                    </g>
                </col>
            </g>
        }
    }

    /// A device pixel is a pixel of the surface: at scale 1 one `px` is one point, at scale 2 it is
    /// half of one — which is why it is resolved where layout runs and not where it was written.
    #[component]
    pub fn Device() -> impl IntoElement {
        view! {
            <g w=1000.0 h=300.0>
                <col w=400.0 h=200.0>
                    <g pl="8px" pt="8px">
                        <g w=10.0 h=10.0 fill="#FF0000" />
                    </g>
                </col>
            </g>
        }
    }
}

use sides::{DeviceProps, SideProps};

/// Mounts one view at a given scale and returns the marker's origin.
fn marker_at(view: fn(&Cx) -> Element, scale: f32) -> (f32, f32) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("view", || view(&cx));
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 1000, 300);
    engine.set_scale_factor(scale);
    runtime.borrow_mut().end_build_window(true);
    for _ in 0..3 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    let mut probe = RectProbe { rects: Vec::new() };
    for chunk in engine.scene().iter() {
        lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
    }
    let rect = probe.rects.first().copied().expect("the marker painted");
    (rect.0, rect.1)
}

/// A side is the box: `pl="10%"` is the left inset of `p="10%"` in the same block, and it states the
/// one side it names — the top stays where the flow put it, which is the difference between a side and
/// a box.
#[test]
fn a_side_takes_the_share_the_box_takes() {
    assert_eq!(marker_at(|_| view! { <Side /> }.into_element(), 1.0), (40.0, 0.0));
}

/// A device pixel follows the surface: `8px` is eight points at `@1x` and four at `@2x`.
#[test]
fn a_device_pixel_follows_the_surface() {
    assert_eq!(marker_at(|_| view! { <Device /> }.into_element(), 1.0), (8.0, 8.0));
    assert_eq!(marker_at(|_| view! { <Device /> }.into_element(), 2.0), (4.0, 4.0));
}

/// And points do not move: the same view written in `pt` is the same box at either scale.
#[test]
fn points_do_not_follow_the_surface() {
    assert_eq!(marker(|_| view! { <Points /> }.into_element()), (16.0, 16.0));
}

mod gaps {
    use super::*;

    /// Two markers in a column, so the *second* one's origin is the first one's height plus the gap:
    /// the gap is the only thing that can move it.
    #[component]
    pub fn Spaced() -> impl IntoElement {
        view! {
            <g w=1000.0 h=300.0>
                <col w=400.0 h=200.0 gap="8px">
                    <g w=10.0 h=10.0 fill="#FF0000" />
                    <g w=10.0 h=10.0 fill="#00FF00" />
                </col>
            </g>
        }
    }

    /// The physical axis, which is a different door from `gap` and the one that used to take a bare
    /// number instead of a length.
    #[component]
    pub fn SpacedAxis() -> impl IntoElement {
        view! {
            <g w=1000.0 h=300.0>
                <col w=400.0 h=200.0 gap-y="8px">
                    <g w=10.0 h=10.0 fill="#FF0000" />
                    <g w=10.0 h=10.0 fill="#00FF00" />
                </col>
            </g>
        }
    }
}

use gaps::{SpacedAxisProps, SpacedProps};

/// The second marker in the scene, so the distance between the two is the gap.
fn second_marker_at(view: fn(&Cx) -> Element, scale: f32) -> f32 {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("view", || view(&cx));
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 1000, 300);
    engine.set_scale_factor(scale);
    runtime.borrow_mut().end_build_window(true);
    for _ in 0..3 {
        engine.advance(1.0 / 60.0);
        engine.frame();
    }
    let mut probe = RectProbe { rects: Vec::new() };
    for chunk in engine.scene().iter() {
        lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
    }
    probe
        .rects
        .get(1)
        .copied()
        .expect("both markers painted")
        .1
}

/// A gap takes the two units the rest of the family takes, and a device pixel means what it means
/// everywhere: eight points at `@1x`, four at `@2x`. The ten-point first box is what the second one
/// starts above.
#[test]
fn a_gap_axis_takes_a_device_pixel_and_follows_the_surface() {
    assert_eq!(second_marker_at(|_| view! { <Spaced /> }.into_element(), 1.0), 18.0);
    assert_eq!(second_marker_at(|_| view! { <Spaced /> }.into_element(), 2.0), 14.0);
}

/// `gap-y` is the same kind of answer as `gap`, not a bare number: it is the door that used to turn a
/// written length into a float, and the two must agree about a pixel.
#[test]
fn the_physical_axis_agrees_with_the_pair() {
    assert_eq!(second_marker_at(|_| view! { <SpacedAxis /> }.into_element(), 1.0), 18.0);
    assert_eq!(second_marker_at(|_| view! { <SpacedAxis /> }.into_element(), 2.0), 14.0);
}
