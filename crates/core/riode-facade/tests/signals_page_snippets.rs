// Responsibility: compile-only pins for the code on the Basics → Signals page.

#![allow(dead_code)]

mod snippets {
    use riode::prelude::*;

    #[component]
    pub fn Counter() -> impl IntoElement {
        let count = use_signal(0);

        view! {
            <col gap=8>
                "{count} items"
                <row gap={8}>
                    <g on:click={move |_| count.increment()}>"+1"</g>
                    <g on:click={move |_| count.decrement()}>"-1"</g>
                </row>
            </col>
        }
    }

    #[component]
    pub fn Reading() -> impl IntoElement {
        let count = use_signal(0);
        let limit = use_signal(10);

        view! {
            <col gap={4}>
                "{count} of {limit}"
            </col>
        }
    }

    #[component]
    pub fn Writing() -> impl IntoElement {
        let count = use_signal(0);
        let name = use_signal(String::from("riode"));
        let open = use_signal(false);

        view! {
            <col gap=8>
                <g on:click={move |_| count.set(0)}>"reset"</g>
                <g on:click={move |_| count.update(|n| *n += 10)}>"+10"</g>
                <g on:click={move |_| name.set(name.get().to_uppercase())}>{name.map(|n| n.to_uppercase())}</g>
                <g on:click={move |_| open.toggle()}>"{open}"</g>
            </col>
        }
    }

    #[component]
    pub fn Derived() -> impl IntoElement {
        let count = use_signal(0);
        let label = count.map(|n| match n {
            0 => String::from("empty"),
            1 => String::from("one item"),
            n => format!("{n} items"),
        });

        view! {
            <col gap=8>
                "{label}"
                <g on:click={move |_| count.increment()}>"add"</g>
            </col>
        }
    }

    fn bump(by: i32, count: Signal<i32>) {
        count.update(|n| *n += by);
    }

    #[component]
    pub fn Copied() -> impl IntoElement {
        let count = use_signal(0);

        view! {
            <col gap=8>
                "{count}"
                <row gap={8}>
                    <g on:click={move |_| bump(1, count)}>"+1"</g>
                    <g on:click={move |_| bump(10, count)}>"+10"</g>
                </row>
            </col>
        }
    }

    #[component]
    pub fn InProps() -> impl IntoElement {
        let size = use_signal(48.0);

        view! {
            <col gap=8>
                <g w={size} h={size} />
                <row gap={8}>
                    <g on:click={move |_| size.increment()}>"bigger"</g>
                    <g on:click={move |_| size.decrement()}>"smaller"</g>
                </row>
            </col>
        }
    }

    #[component]
    pub fn Branch() -> impl IntoElement {
        let open = use_signal(false);

        view! {
            <col gap=8>
                <g on:click={move |_| open.toggle()}>"toggle"</g>
                <if open.get()>
                    "visible now"
                </if>
            </col>
        }
    }

    #[component]
    pub fn Combined() -> impl IntoElement {
        let width = use_signal(3);
        let height = use_signal(4);
        let area = width.combine(height, |w, h| w * h);

        view! {
            <col gap=8>
                "{width} by {height} is {area}"
                <g on:click={move |_| width.increment()}>"wider"</g>
            </col>
        }
    }

    #[component]
    pub fn Ticking() -> impl IntoElement {
        let seconds = use_signal(0);
        use_interval(1.0, move || seconds.increment());

        view! { "{seconds} seconds" }
    }

    #[component]
    pub fn Effected() -> impl IntoElement {
        let count = use_signal(0);
        let doubled = use_signal(0);
        use_effect(move || {
            doubled.set(count.get() * 2);
            || ()
        });

        view! {
            <col gap=8>
                "{count} doubled is {doubled}"
                <g on:click={move |_| count.increment()}>"+1"</g>
            </col>
        }
    }

    #[component]
    pub fn Gliding() -> impl IntoElement {
        let x = use_signal(0.0);
        let glide = Spring::snappy().bind(x);

        view! {
            <col gap=8>
                <g transform={Transform::from_translation(glide.get(), 0.0)} />
                <g on:click={move |_| x.increment()}>"nudge"</g>
            </col>
        }
    }

    #[component]
    pub fn Trap() -> impl IntoElement {
        let count = use_signal(0);
        // Read once, at build time: a plain value, not a live one.
        let snapshot = format!("{} items", count.get());

        view! {
            <col gap=8>
                "{count}"
                {snapshot}
                <g on:click={move |_| count.increment()}>"+1"</g>
            </col>
        }
    }

    #[component]
    pub fn Basket() -> impl IntoElement {
        let apples = use_signal(0);
        let pears = use_signal(0);
        let total = apples.combine(pears, |a, p| a + p);
        let label = total.map(|n| match n {
            0 => String::from("nothing yet"),
            1 => String::from("one fruit"),
            n => format!("{n} fruits"),
        });

        view! {
            <col gap=8>
                "{label}"
                <row gap={8}>
                    <g on:click={move |_| apples.increment()}>"apple"</g>
                    <g on:click={move |_| pears.increment()}>"pear"</g>
                    <g on:click={move |_| {
                        apples.set(0);
                        pears.set(0);
                    }}>
                        "clear"
                    </g>
                </row>
            </col>
        }
    }

    #[component]
    pub fn Keyed() -> impl IntoElement {
        let open = use_signal(false);
        let selected = use_signal!("selected", 0);

        view! {
            <col gap=8>
                <g on:click={move |_| open.toggle()}>"{selected}"</g>
                <g on:click={move |_| selected.increment()}>"next"</g>
            </col>
        }
    }
}
