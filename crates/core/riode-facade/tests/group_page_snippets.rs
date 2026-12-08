// Responsibility: compile-only pins for the code on the Group, Text, Alignment and Auto grid pages.

#![allow(dead_code)]

mod snippets {
    use riode::prelude::*;
    use riode_primitives::props::{fill, rounded};

    /// The `Group` page's opening example: the three tags, one element.
    #[component]
    pub fn Page() -> impl IntoElement {
        view! {
            <col w="fill" h="fill" gap={16} p={24} fill="#101014">
                // a <col> lays its children out vertically; <row> horizontally
                <row gap={8} items="center" text:fs={13} text:color="#FFFFFF">
                    "Sidebar"                       // a raw run belongs to this row
                </row>
                <g w="fill" h="fill" rounded={16} fill="#1C1C22">
                    // a content box: a shape with children, no flow vocabulary of its own
                </g>
            </col>
        }
    }

    /// "The axis belongs to the tag, not to an attribute" — the accepted spelling.
    #[component]
    pub fn FlowTag() -> impl IntoElement {
        view! {
            <row gap={8} items="center">
                "ok"
            </row>
        }
    }

    /// "The axis belongs to the tag, not to an attribute" — including when the direction comes
    /// from state: a condition names an axis its tag declares, and a `<g>` declares interaction
    /// states, not flow, so the body picks the tag instead.
    #[component]
    pub fn RuntimeAxis(vertical: bool) -> impl IntoElement {
        if vertical {
            view! { <col w="fill" h="fill">"inside"</col> }.into_element()
        } else {
            view! { <row w="fill" h="fill">"inside"</row> }.into_element()
        }
    }

    /// "A container owns its text": the namespace styles exactly the runs written next to it,
    /// and source order survives a mix of runs and elements.
    #[component]
    pub fn OwnsItsText() -> impl IntoElement {
        let count = use_signal(0);

        view! {
            <row gap={8} on:click={move |_| count.increment()} text:fs={14} text:fw={700} text:color="#ffffff">
                "+1"
                <g w={16} h={16} />
                "again"
            </row>
        }
    }

    /// "Nothing is inherited": the outer box has no run of its own.
    #[component]
    pub fn NoInheritance() -> impl IntoElement {
        view! {
            <g text:fs={9}>
                <g>"Hello"</g>
            </g>
        }
    }

    /// The `Text` page's opening example: container typography plus the runs that need an element.
    #[component]
    pub fn TextPage() -> impl IntoElement {
        view! {
            <col gap={12} text:fs={15} text:color="#9CA3AF">
                <text fs={28} fw={700} color="#FFFFFF">"Display"</text>
                "A raw run belongs to the <col> it is written in."
                <text fs={12} italic color="#6B7280">
                    "Italic, tracked, any OpenType variation you ask for."
                </text>
            </col>
        }
    }

    /// "When you do not need a `<text>` at all."
    #[component]
    pub fn RunWithoutTextElement() -> impl IntoElement {
        view! {
            <row gap={8} text:fs={13} text:color="#FFFFFF">"Sidebar"</row>
        }
    }

    /// The two ways to write a colour.
    #[component]
    pub fn TwoSpellings() -> impl IntoElement {
        view! {
            <col>
                <text fs={15} color="#9CA3AF">"a static run"</text>
                <text fs={15} color={Color::hex(0x9CA3AF)}>"the same colour, spelled as a value"</text>
                <text fs={15} color={Color::hex_alpha(0x9CA3AF, 0.6)}>"with an explicit alpha"</text>
            </col>
        }
    }

    /// "A `{…}` child is decided by its type" — the Group and Text pages' promise, compiled.
    ///
    /// An owned `String`, a signal, a `Prop<String>` and a holed literal each become one run
    /// carrying the container's own typography; an element tree is spliced in unchanged.
    #[component]
    pub fn TypedChild(message: String, name: Signal<String>, bound: Prop<String>) -> impl IntoElement {
        let rows = vec![Element::empty()];
        view! {
            <col gap={6} p={10} text:fs={12} text:color="#FFD9D6">
                {message}
                {name}
                {bound}
                "{name}"
                <g>{rows}</g>
            </col>
        }
    }

    /// The `Components` page: children cross the seam like any other child position, so a
    /// component called with a run needs no text element wrapped round it.
    #[component]
    pub fn Card(children: Vec<Element>) -> impl IntoElement {
        view! { <col gap={8} p={16} rounded={12} fill="#1C1C22">{children}</col> }
    }

    #[component]
    pub fn CardWithRun() -> impl IntoElement {
        let label = String::from("inside");
        view! { <Card>{label}</Card> }
    }

    /// The `Alignment` page: justify on the main axis, items on the cross axis, place for both.
    #[component]
    pub fn Alignment() -> impl IntoElement {
        view! {
            <col gap={8}>
                <row justify="between" items="center" h={48}>
                    "left"
                    "right"
                </row>
                <row justify="center" items="center" w="fill">"centered both ways"</row>
                <row place="center" w="fill" h={80}>"the only child, centered"</row>
            </col>
        }
    }

    /// The `Scroll` page: the viewport is a tag, and `axis=` is the one required word.
    #[component]
    pub fn ScrollPage() -> impl IntoElement {
        view! {
            <scroll axis="vertical" w={280} h={400}>
                <col gap={8} p={12}>
                    <for i in 0..40>
                        <text fs={13}>{format!("row {i}")}</text>
                    </for>
                </col>
            </scroll>
        }
    }

    /// A horizontal viewport: `axis` is the content's main axis too, so this is a row that scrolls.
    #[component]
    pub fn HorizontalViewport() -> impl IntoElement {
        view! {
            <scroll axis="horizontal" w="fill" h={120} gap={8} overscroll="12px">
                "a" "b" "c"
            </scroll>
        }
    }

    /// A page that pans both ways: `both` is two channels, not a third direction.
    #[component]
    pub fn TwoAxisViewport() -> impl IntoElement {
        view! {
            <scroll axis="both" w="fill" h={300} overscroll="24px">
                <col gap={8}>
                    <text fs={13}>"a page that also pans sideways"</text>
                </col>
            </scroll>
        }
    }

    /// `axis="none"` is `overflow: hidden`: it clips, and nothing may drive an offset it does not own.
    #[component]
    pub fn ClippedBox() -> impl IntoElement {
        view! {
            <scroll axis="none" w={200} h={120}>
                "clipped, not scrolled"
            </scroll>
        }
    }

    /// The `Auto grid` page: `cols` is a flow prop, so it is stated on the tag that flows.
    #[component]
    pub fn AutoGrid() -> impl IntoElement {
        view! {
            <row cols="repeat(auto-fit, 180)" gap={12} w="fill">
                <for i in 0..12>
                    <g h={80} rounded={8} fill={if i % 2 == 0 { 0x1C1C22 } else { 0x24242C }} />
                </for>
            </row>
        }
    }
}
