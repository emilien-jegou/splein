// Responsibility: Tests physical spacing units across surface scale factors.

use super::*;

fn marker_at(view: fn(&Cx) -> Element, scale: f32) -> (f32, f32) {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("view", || view(&cx));
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(1000)
        .height(300)
        .call();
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
    assert_eq!(
        marker_at(|_| view! { <Side /> }.into_element(), 1.0),
        (40.0, 0.0)
    );
}

/// A device pixel follows the surface: `8px` is eight points at `@1x` and four at `@2x`.
#[test]
fn a_device_pixel_follows_the_surface() {
    assert_eq!(
        marker_at(|_| view! { <Device /> }.into_element(), 1.0),
        (8.0, 8.0)
    );
    assert_eq!(
        marker_at(|_| view! { <Device /> }.into_element(), 2.0),
        (4.0, 4.0)
    );
}

/// And points do not move: the same view written in `pt` is the same box at either scale.
#[test]
fn points_do_not_follow_the_surface() {
    assert_eq!(
        marker(|_| view! { <Points /> }.into_element()),
        (16.0, 16.0)
    );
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
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(1000)
        .height(300)
        .call();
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
    probe.rects.get(1).copied().expect("both markers painted").1
}

/// A gap takes the two units the rest of the family takes, and a device pixel means what it means
/// everywhere: eight points at `@1x`, four at `@2x`. The ten-point first box is what the second one
/// starts above.
#[test]
fn a_gap_axis_takes_a_device_pixel_and_follows_the_surface() {
    assert_eq!(
        second_marker_at(|_| view! { <Spaced /> }.into_element(), 1.0),
        18.0
    );
    assert_eq!(
        second_marker_at(|_| view! { <Spaced /> }.into_element(), 2.0),
        14.0
    );
}

/// `gap-y` is the same kind of answer as `gap`, not a bare number: it is the door that used to turn a
/// written length into a float, and the two must agree about a pixel.
#[test]
fn the_physical_axis_agrees_with_the_pair() {
    assert_eq!(
        second_marker_at(|_| view! { <SpacedAxis /> }.into_element(), 1.0),
        18.0
    );
    assert_eq!(
        second_marker_at(|_| view! { <SpacedAxis /> }.into_element(), 2.0),
        14.0
    );
}
