// Responsibility: compile-only pins for the code on the Basics → Signals page.

#![allow(dead_code)]

mod snippets {
    use riode::prelude::*;
    use riode::reactive::use_transition;

    #[component]
    pub fn Counter() -> impl IntoElement {
        let count = use_signal(0);

        view! {
            <g col gap={8}>
                <text>"{count} items"</text>
                <g row gap={8}>
                    <g on:click={count.increment}>
                        <text>"+1"</text>
                    </g>
                    <g on:click={count.decrement}>
                        <text>"-1"</text>
                    </g>
                </g>
            </g>
        }
    }

    #[component]
    pub fn Reading() -> impl IntoElement {
        let count = use_signal(0);
        let limit = use_signal(10);

        view! {
            <g col gap={4}>
                <text>"{count} of {limit}"</text>
            </g>
        }
    }

    #[component]
    pub fn Writing() -> impl IntoElement {
        let count = use_signal(0);
        let name = use_signal(String::from("riode"));
        let open = use_signal(false);

        view! {
            <g col gap={8}>
                <g on:click={move |_| count.set(0)}>
                    <text>"reset"</text>
                </g>
                <g on:click={move |_| count.update(|n| *n += 10)}>
                    <text>"+10"</text>
                </g>
                <g on:click={move |_| name.set(name.get().to_uppercase())}>
                    <text>{name.map(|n| n.to_uppercase())}</text>
                </g>
                <g on:click={open.toggle}>
                    <text>"{open}"</text>
                </g>
            </g>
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
            <g col gap={8}>
                <text>"{label}"</text>
                <g on:click={count.increment}>
                    <text>"add"</text>
                </g>
            </g>
        }
    }

    fn bump(by: i32, count: Signal<i32>) {
        count.update(|n| *n += by);
    }

    #[component]
    pub fn Copied() -> impl IntoElement {
        let count = use_signal(0);

        view! {
            <g col gap={8}>
                <text>"{count}"</text>
                <g row gap={8}>
                    <g on:click={move |_| bump(1, count)}>
                        <text>"+1"</text>
                    </g>
                    <g on:click={move |_| bump(10, count)}>
                        <text>"+10"</text>
                    </g>
                </g>
            </g>
        }
    }

    #[component]
    pub fn InProps() -> impl IntoElement {
        let size = use_signal(48.0);

        view! {
            <g col gap={8}>
                <g w={size} h={size} />
                <g row gap={8}>
                    <g on:click={size.increment}>
                        <text>"bigger"</text>
                    </g>
                    <g on:click={size.decrement}>
                        <text>"smaller"</text>
                    </g>
                </g>
            </g>
        }
    }

    #[component]
    pub fn Branch() -> impl IntoElement {
        let open = use_signal(false);

        view! {
            <g col gap={8}>
                <g on:click={open.toggle}>
                    <text>"toggle"</text>
                </g>
                <if open.get()>
                    <text>"visible now"</text>
                </if>
            </g>
        }
    }

    #[component]
    pub fn Combined() -> impl IntoElement {
        let width = use_signal(3);
        let height = use_signal(4);
        let area = width.combine(height, |w, h| w * h);

        view! {
            <g col gap={8}>
                <text>"{width} by {height} is {area}"</text>
                <g on:click={width.increment}>
                    <text>"wider"</text>
                </g>
            </g>
        }
    }

    #[component]
    pub fn Ticking() -> impl IntoElement {
        let seconds = use_signal(0);
        use_interval(1.0, move || seconds.increment());

        view! { <text>"{seconds} seconds"</text> }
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
            <g col gap={8}>
                <text>"{count} doubled is {doubled}"</text>
                <g on:click={count.increment}>
                    <text>"+1"</text>
                </g>
            </g>
        }
    }

    #[component]
    pub fn Gliding() -> impl IntoElement {
        let x = use_signal(0.0);
        let glide = use_transition(Transition::spring(Spring::snappy()), x);

        view! {
            <g col gap={8}>
                <g transform={Transform::from_translation(glide.get(), 0.0)} />
                <g on:click={x.increment}>
                    <text>"nudge"</text>
                </g>
            </g>
        }
    }

    #[component]
    pub fn Trap() -> impl IntoElement {
        let count = use_signal(0);
        // Read once, at build time: a plain value, not a live one.
        let snapshot = format!("{} items", count.get());

        view! {
            <g col gap={8}>
                <text>"{count}"</text>
                <text>{snapshot}</text>
                <g on:click={count.increment}>
                    <text>"+1"</text>
                </g>
            </g>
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
            <g col gap={8}>
                <text>"{label}"</text>
                <g row gap={8}>
                    <g on:click={apples.increment}>
                        <text>"apple"</text>
                    </g>
                    <g on:click={pears.increment}>
                        <text>"pear"</text>
                    </g>
                    <g on:click={move |_| {
                        apples.set(0);
                        pears.set(0);
                    }}>
                        <text>"clear"</text>
                    </g>
                </g>
            </g>
        }
    }

    #[component]
    pub fn Keyed() -> impl IntoElement {
        let open = use_signal(false);
        let selected = use_signal!("selected", 0);

        view! {
            <g col gap={8}>
                <g on:click={open.toggle}>
                    <text>"{selected}"</text>
                </g>
                <g on:click={selected.increment}>
                    <text>"next"</text>
                </g>
            </g>
        }
    }
}
