// Responsibility: compile pins for the Portal page — the `<portal>` tag and the anchors it targets.

#![allow(dead_code)]

mod snippets {
    use riode::prelude::*;
    use riode_primitives::props::fill;

    const INK: u32 = 0x1F1F1F;
    const MUTED: u32 = 0x606060;
    const DANGER: u32 = 0xB3261E;
    const SURFACE: u32 = 0xFFFFFF;

    static TOASTS: Context<PortalRef> = initContext!();

    #[component]
    pub fn Toolbar() -> impl IntoElement {
        let tip_anchor = use_portal();
        view! {
            <col w="fill" gap={4}>
                <SaveButton label="Save draft" tip_anchor={tip_anchor.clone()} />
                <g ref={tip_anchor} />
            </col>
        }
    }

    #[component]
    pub fn SaveButton(label: &'static str, tip_anchor: PortalRef) -> impl IntoElement {
        let hovered = use_signal(false);

        view! {
            <col
                w="fill"
                h=40
                place="center"
                text:fs=14
                text:lh=18
                text:color={INK}
                on:pointer-enter={move |_: &HoverInfo| hovered.set(true)}
                on:pointer-leave={move |_: &HoverInfo| hovered.set(false)}
            >
                {label}
                <if hovered.get()>
                    <portal on={tip_anchor.clone()}>
                        <text fs=12 lh=16 color={MUTED} y=26.0>"Click to save"</text>
                    </portal>
                </if>
            </col>
        }
    }

    // A control-flow child inside the portal: the `<for>` keeps its segments
    // and is flattened in the authoring scope.
    #[component]
    pub fn Select(value: Signal<String>, _options: Signal<Vec<String>>) -> impl IntoElement {
        let menu = use_portal();
        let open = use_signal(false);

        view! {
            <col w=220>
                <g ref={menu.clone()} />
                <row w="fill" h=36 p=8 on:click={move |_| open.set(!open.get())}>
                    <text fs=13 color={INK}>"{value}"</text>
                    <text fs=13 color={MUTED}>"v"</text>
                </row>
                <if open.get()>
                    <portal on={menu.clone()}>
                        <text fs=13 lh=28.0 color={MUTED}>"open"</text>
                    </portal>
                </if>
            </col>
        }
    }

    // The anchor as a provided service: one handle minted at the shell, carried
    // by context, consumed anywhere under the provider.
    #[component]
    pub fn ToastProvider() -> impl IntoElement {
        let anchor = use_portal();
        let channel = use_signal(anchor.clone());

        view! {
            <Provider grant={TOASTS.provide(channel)}>
                <col w="fill" h="fill">
                    <SettingsPage />
                    <ToastHost toasts={TOASTS.get()} />
                </col>
            </Provider>
        }
    }

    #[component]
    pub fn ToastHost(toasts: Prop<PortalRef>) -> impl IntoElement {
        let anchor = toasts.evaluate();
        view! {
            <col ref={anchor} x={24.0} y={900.0} gap={8} />
        }
    }

    fn push_toast(toasts: &PortalRef, message: String) {
        toasts.mount(view! {
            <col w={280.0} h={48.0} p={10.0} fill="#FFFFFF" exit="opacity 0 ease 0.15"
                 text:fs={13.0} text:color={INK}>
                {message}
            </col>
        });
    }

    #[component]
    pub fn SettingsPage() -> impl IntoElement {
        let toasts = TOASTS.get();
        view! {
            <DangerZone toasts={toasts} />
        }
    }

    #[component]
    pub fn DangerZone(toasts: Prop<PortalRef>) -> impl IntoElement {
        let modal = use_portal();
        let confirming = use_signal(false);
        let raised = toasts.evaluate();

        view! {
            <col w="fill" gap=8>
                <text
                    fs=14
                    color={DANGER}
                    on:click={move |_| push_toast(&raised, "Account deleted".into())}
                >"Delete account"</text>
                <text fs=14 color={DANGER} on:click={move |_| confirming.set(true)}>
                    "Delete account, for real"
                </text>
                <if confirming.get() presence="pop">
                    <portal on={modal.clone()}>
                        <g w="fill" h="fill" hit_test="opaque" on:click={move |_| confirming.set(false)}>
                            <col w=320 h=140 place="center" gap=12 fill="#FFFFFF" hit_test="opaque">
                                <text fs=14 color={INK}>"Really delete?"</text>
                                <text fs=13 color={DANGER} on:click={move |_| confirming.set(false)}>
                                    "Yes"
                                </text>
                            </col>
                        </g>
                    </portal>
                </if>
            </col>
        }
    }

    // The imperative half: content produced by code with no render site.
    pub fn boot_notifier(toasts: &PortalRef) {
        toasts.mount(view! { "started" });
        toasts.unmount();
        toasts.replace(Vec::new());
    }
}
