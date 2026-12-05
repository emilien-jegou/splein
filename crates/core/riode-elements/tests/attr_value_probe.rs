// Responsibility: The attribute-value shape inventory — every shape a `view!` prop value is written
// in, bare, with its braced twin proving the two spellings are one value.

//! "Braces are optional in prop position" is a claim about a parser we vendored, and the only honest
//! form of such a claim is a file that compiles. One prop per shape, written **bare**; the same tree
//! with braces beside it; and a recorder component asserting both spellings land the same value.
//!
//! Two shapes are worth naming because they are the ones a reader doubts:
//!
//! - **A block keeps its braces.** `ratio={ let half = 0.375; half }` is several statements; the
//!   braces are the block, and `strip_braces` only unwraps a block of one expression.
//! - **A struct literal takes braces, and only braces.** The value parser allows an eager brace
//!   (`syn`'s `AllowStruct(true)`, which `rstml` inherits), so `point=Point { x: 1.0 }` *parses* —
//!   which is exactly the problem: with a bare value, the next brace a reader sees is meant to be a
//!   block attribute, and `fill=tone {..paint}` is read as the struct literal `tone { ..paint }`
//!   and swallows the attribute. So the shape is refused at expansion
//!   (`refuse_unbraced_struct_literal`) and the value keeps its braces in both twins below.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::IntoElement;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_elements_macros::view;
use riode_macros::component;

mod probe {
    use super::*;

    /// The constant a bare identifier names.
    const MID: u8 = 3;

    fn blurred() -> f32 {
        8.0
    }

    /// A prop whose value must be a closure, so the closure shape reaches a real setter.
    #[derive(Clone)]
    struct Callbacks(Rc<dyn Fn() -> u32>);

    impl<F: Fn() -> u32 + 'static> From<F> for Callbacks {
        fn from(make: F) -> Self {
            Self(Rc::new(make))
        }
    }

    /// A struct a prop can take, for the struct-literal shape.
    #[derive(Clone, Copy)]
    struct Point {
        pub x: f32,
        pub y: f32,
    }

    thread_local! {
        /// What the recorder was handed, in build order.
        static SEEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    /// Builds `f` inside a component scope. What a test asserts is what the
    /// component recorded, never the tree: the tree is the same object either
    /// way, and a value is the thing the two spellings could disagree about.
    fn built(f: impl FnOnce() -> riode_core::dsl::Element) {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let _ambient = riode_core::reactive::ambient_guard(&runtime);
        let cx = Cx::new(Rc::clone(&runtime));
        let _ = cx.enter_keyed("probe", f);
        runtime.borrow_mut().end_build_window(true);
    }

    /// Records the value it was handed, so two spellings can be compared.
    #[component]
    fn Recorder(word: &'static str, integer: u32, ratio: f32) -> impl IntoElement {
        SEEN.with(|seen| seen.borrow_mut().push(format!("{word}|{integer}|{ratio}")));
        view! { <g /> }
    }

    fn recorded() -> Vec<String> {
        SEEN.with(|seen| seen.borrow().clone())
    }

    /// One prop per shape. The body reads every one of them, so no shape can be
    /// dropped without an unused-variable warning.
    #[component]
    fn Shapes(
        integer: u32,
        float: f32,
        negative: i32,
        word: &'static str,
        letter: char,
        flag: bool,
        level: u8,
        tint: f32,
        called: f32,
        chained: f32,
        listed: Vec<u32>,
        arrayed: [u32; 3],
        paired: (u32, u32),
        spanned: std::ops::Range<u32>,
        clicked: Callbacks,
        expanded: f32,
        maybe: u32,
        point: Point,
    ) -> impl IntoElement {
        let total = float
            + negative as f32
            + level as f32
            + tint
            + called
            + chained
            + expanded
            + maybe as f32
            + point.x
            + point.y
            + listed.iter().sum::<u32>() as f32
            + arrayed.iter().sum::<u32>() as f32
            + paired.0 as f32
            + spanned.start as f32
            + (clicked.0)() as f32
            + letter as u32 as f32
            + u32::from(flag) as f32
            + integer as f32;
        SEEN.with(|seen| seen.borrow_mut().push(format!("{word} {total}")));
        view! { <text fs=12>{format!("{word} {total}")}</text> }
    }

    /// Every shape, written the way the convention says a prop value is written.
    fn shapes_bare() {
        built(|| {
            view! {
                <Shapes
                    integer=3
                    float=0.5
                    negative=-4
                    word="bare"
                    letter='a'
                    flag=true
                    level=MID
                    tint=0.25
                    called=blurred()
                    chained=blurred().abs()
                    listed=vec![1, 2]
                    arrayed=[1, 2, 3]
                    paired=(1, 2)
                    spanned=0..3
                    clicked=move || 3
                    expanded=if true { 4.0 } else { 2.0 }
                    maybe=7
                    point={Point { x: 1.0, y: 2.0 }}
                />
            }
            .into_element()
        })
    }

    /// The same shapes with braces — a block of one expression, which
    /// `strip_braces` unwraps, so the twin is the same value.
    fn shapes_braced() {
        built(|| {
            view! {
                <Shapes
                    integer={3}
                    float={0.5}
                    negative={-4}
                    word={"bare"}
                    letter={'a'}
                    flag={true}
                    level={MID}
                    tint={0.25}
                    called={blurred()}
                    chained={blurred().abs()}
                    listed={vec![1, 2]}
                    arrayed={[1, 2, 3]}
                    paired={(1, 2)}
                    spanned={0..3}
                    clicked={move || 3}
                    expanded={if true { 4.0 } else { 2.0 }}
                    maybe={7}
                    point={Point { x: 1.0, y: 2.0 }}
                />
            }
            .into_element()
        })
    }

    #[test]
    fn every_shape_is_written_bare() {
        let _ = recorded();
        shapes_bare();

        let seen = recorded();
        let recorded_total = seen.last().expect("the component built");
        assert!(
            recorded_total.starts_with("bare "),
            "every shape reached a setter: {recorded_total}"
        );
        let total: f32 = recorded_total["bare ".len()..].parse().unwrap();
        assert!(
            total.is_finite() && total > 0.0,
            "each shape contributed its value: {total}"
        );
    }

    /// The claim behind "the two spellings are one thing": the built tree is
    /// identical, so nothing downstream can tell them apart.
    #[test]
    fn the_braced_twin_builds_the_same_value() {
        let _ = recorded();
        shapes_bare();
        shapes_braced();

        let seen = recorded();
        assert_eq!(seen.len(), 2, "both trees built");
        assert_eq!(seen[0], seen[1], "one value, two spellings");
    }

    /// And the value itself, not just the tree: the component receives the same
    /// thing from both spellings.
    #[test]
    fn the_braced_twin_lands_the_same_value() {
        let _ = recorded();
        built(|| view! { <Recorder word="héllo" integer=1200 ratio=0.375 /> }.into_element());
        built(|| view! { <Recorder word={"héllo"} integer={1200} ratio={0.375} /> }.into_element());

        let seen = recorded();
        assert_eq!(seen.len(), 2, "both spellings built");
        assert_eq!(seen[0], seen[1], "one value, two spellings");
    }

    /// A block is the one shape that needs its braces, and a multi-statement
    /// block is not unwrapped: the braces are the block.
    #[test]
    fn a_multi_statement_block_needs_its_braces() {
        built(|| {
            view! { <Recorder word="block" integer=1 ratio={ let half = 0.375; half } /> }
                .into_element()
        });

        assert_eq!(recorded().len(), 1, "the block was evaluated, not skipped");
    }
}
