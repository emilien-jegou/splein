# Proposed: portal in the DSL — a user-level showcase

Status: proposal, not implemented. Companion to `html-gap.md` ("Portals /
teleport — absent"). This document is about *using* portals, not building
them; the implementation notes live at the bottom.

## The idea

A portal renders children somewhere else in the scene tree, while the code
that wrote them stays where it is. You declare an anchor — an ordinary
element — and everything portaled to it becomes its children for layout,
painting, and events.

```rust
// The anchor: a plain group with a ref.
let tooltip_anchor = PortalRef::new(cx.runtime());

view! {
    <g ref={tooltip_anchor} />
}
```

Two ways to put content into it.

**Declarative** — render the content where it is authored, let the portal
place it:

```rust
<portal on={tooltip_anchor}>
    <text>"Consumed the ref"</text>
</portal>
```

**Imperative** — mount content from code, the way you append children to a
ref in React. This is the escape hatch for content that exists only in an
effect, a gesture handler, or an async task:

```rust
portal_anchor.mount(view! {
    <text>"hello"</text>
});
portal_anchor.unmount();
```

Everything below is what that buys you in real components.

---

## 1. Tooltip that escapes its clipping parents

Tooltips are the classic portal task: the trigger sits inside scroll views
and clipped containers, and the tooltip must paint above all of it, sized to
its own text.

```rust
fn button_with_tooltip(cx: &Cx, label: Signal<String>) -> impl IntoElement {
    let tip = PortalRef::new(cx.runtime());
    let hover = use_signal(cx, false);

    view! {
        <g
            on:enter={move |_| hover.set(true)}
            on:leave={move |_| hover.set(false)}
        >
            <text s={14.0}>{label}</text>
            <portal on={tip} when={hover}>
                // positioned relative to the anchor, painted with it
                <text s={12.0} y={24.0}>"Click to save"</text>
            </portal>
        </g>
    }
}
```

The tooltip participates in the anchor's coordinate space (`y={24.0}` puts it
just below the trigger) but is laid out to its own text size — it never
stretches the button, and it paints with the anchor's z-order rather than
inside whatever scroll view the button happens to live in.

## 2. Dropdown menu from a select

The menu opens "from" the field but must not be clipped by the field's box,
and the field must not resize to fit the menu.

```rust
fn select(cx: &Cx, options: Readable<Vec<String>>, value: Signal<String>) -> impl IntoElement {
    let menu = PortalRef::new(cx.runtime());
    let open = use_signal(cx, false);

    view! {
        <g class="select-field">
            <text>{move || value.get()}</text>
            <text>"▾"</text>

            <portal on={menu} when={open}>
                <g class="select-menu" y={32.0} w={220.0}>
                    <for each={options} let(option) {
                        <text
                            on:click={move |_| { value.set(option.clone()); open.set(false); }}
                        >{option.clone()}</text>
                    </for>
                </g>
            </portal>
        </g>
    }
}
```

The menu's clicks land on the real tree under the anchor, so the field's
`on:leave` doesn't fight the menu: the pointer travelling from field to menu
crosses the anchor's subtree, not a sibling popup layer.

## 3. Toast host: one anchor, many producers

Any component can raise a toast without the toast host knowing who produced
it. The host declares one anchor; producers mount into it from wherever they
are.

```rust
// In the shell, once:
let toasts = PortalRef::new(cx.runtime());

view! {
    <g class="toast-host" x={24.0} y={900.0} />
}

// Anywhere else — a task, an effect, a network callback:
fn push_toast(toasts: &PortalRef, message: String) {
    toasts.mount(view! {
        <g class="toast" enter="fade+slide-up" exit="fade" key={message.clone()}>
            <text>{message}</text>
        </g>
    });
}
```

`mount` composes: successive mounts append to the anchor, keyed diff keeps
the existing toasts alive, and `exit=` still animates them out because the
nodes really live under the anchor.

## 4. Modal that lives above the app, declared inside a feature

A settings panel deep inside a feature tree needs a scrim over the whole
window. Without a portal the feature must render the modal at the root and
thread open/close signals through every layer; with a portal the feature
keeps its own state.

```rust
fn danger_zone(cx: &Cx) -> impl IntoElement {
    let modal = PortalRef::new(cx.runtime());
    let confirming = use_signal(cx, false);

    view! {
        <g>
            <text on:click={move |_| confirming.set(true)}>"Delete account…"</text>

            <portal on={modal} when={confirming}>
                <g class="scrim" on:click={move |_| confirming.set(false)}>
                    <g class="dialog">
                        <text>"Really delete?"</text>
                        <text on:click={do_delete}>"Yes"</text>
                    </g>
                </g>
            </portal>
        </g>
    }
}
```

`confirming` never leaves this function. The scrim's hit area covers the
window because its parent for layout and events is the anchor at the root.

## 5. Drag ghost

While dragging, the dragged row follows the pointer above everything. The
ghost is created by the gesture, lives for the gesture, dies with it.

```rust
let ghost = PortalRef::new(cx.runtime());
let pos = use_signal(cx, Point::ZERO);

view! {
    <g
        on:drag={move |d: DragInfo| {
            pos.set(d.position);
            if d.started { ghost.mount(view! { <row_preview/> }); }
            if d.ended   { ghost.unmount(); }
        }}
    >
        // …the real list…
    </g>
    <portal on={ghost}>
        <g x={move || pos.get().x} y={move || pos.get().y} opacity={0.85}>
            <row_preview/>
        </g>
    </portal>
}
```

The imperative and declarative halves meet on the same ref: the gesture
mounts the ghost, the `<portal>` gives it a home above the list, the signal
moves it.

## 6. Notification badge on a dock icon

The dock icon is rendered by the shell; the badge count belongs to the app's
state. Portal the badge to the icon instead of exposing icon internals.

```rust
// Shell:
let badge_anchor = PortalRef::new(cx.runtime());
view! { <icon name="mail" ref={badge_anchor} /> }

// App feature:
view! {
    <portal on={badge_anchor} when={move || unread.get() > 0}>
        <g class="badge">
            <text s={10.0}>{move || format!("{}", unread.get())}</text>
        </g>
    </portal>
}
```

---

## What portal does and does not do

| | |
|---|---|
| Layout | Portaled children are the anchor's children: they position in the anchor's coordinate space and size the anchor. Give the anchor an explicit size if it must not grow. |
| Painting | Portaled content paints with the anchor's layer/z-order — above clipped ancestors of the authoring site. |
| Events | Hits follow the real tree: they bubble through the anchor's ancestors, not the authoring site's. |
| Inherited style | Flows from the anchor's ancestors, not the authoring site's. A portal inside a `opacity={0.5}` container does not dim its content. |
| Reactivity | Unchanged: props, signals, effects run in the scope where the content is written. |
| Lifetime | The anchor dying removes portaled content; `<portal when={false}>` unmounts (with exit animations) like any conditional. |

Rules of thumb: use `<portal>` when the content is *declared with* the
feature that owns it (tooltips, modals, badges); use `ref.mount()` when the
content is *produced by* code that has no render site (tasks, gestures,
callbacks). If you find yourself portaling to an anchor that also declares
children of its own, give the anchor a dedicated childless group instead —
portals compose best with empty anchors.

## FAQ

### "Can I portal into an anchor that already has children?"

Not in v0 — and you usually don't want to. The anchor's own children and the
portaled children would share one child list, so position indices stop
meaning what you think. Give the anchor a dedicated childless group:

```rust
let layer = PortalRef::new(cx.runtime());

view! {
    <g class="card">
        <text>"Card title"</text>
        <rows/>
        // dedicated slot for portaled content, sized and placed like any child
        <g ref={layer} y={48.0} h={120.0} />
    </g>
}
```

### "How do I remove one specific toast, not everything?"

Key the mounted content and mount a replacement batch. `mount` diffs against
what is already under the anchor, so a key that survives stays mounted and a
key that disappears animates out:

```rust
// everything currently showing
let visible: Vec<Element> = toasts.iter().map(|t| {
    view! { <g key={t.id} class="toast" exit="fade"><text>{t.text.clone()}</text></g> }
}).collect();

// drop the one that timed out; the others are untouched
toasts.replace(visible);
```

For a single-content portal (tooltip, modal, badge) you don't need keys at
all: `<portal when={open}>` or `unmount()` removes the whole content.

### "Does the portaled content inherit styles from where I wrote it?"

No — from where it *lands*. Inherited style and clipping flow through the
real tree, so the anchor's ancestors decide:

```rust
view! {
    <g opacity={0.4}>                       // does NOT dim the portal content
        <portal on={badge_anchor}>
            <text>"badge: fully opaque"</text>
        </portal>
    </g>
}
```

If you need the authoring site's look, pass it explicitly — the portal keeps
the reactivity of the authoring scope, only the tree position moves.

### "Can I click through a portal to what's underneath?"

Yes, if the portaled root opts out of hits — same as any element:

```rust
view! {
    <portal on={overlay_anchor}>
        <g class="hud" pointer-events={false}>
            <text>"read-only overlay, clicks pass through"</text>
        </g>
    </portal>
}
```

The scrim in the modal example (§4) is the opposite: it *keeps* hits on
purpose, so a click outside the dialog closes it.

### "What happens if the anchor unmounts while content is portaled to it?"

The portaled content goes with it, exactly like children do. There is no
dangling anchor to clean up, and re-declaring the anchor reattaches future
content — but content mounted in between is dropped, so anchors should live
as long as their producers:

```rust
// anchor inside a conditional: the toast dies with the page
<for each={pages} let(page) {
    <g key={page.id}>
        {page.body}
        <g ref={page.toast_anchor} />
    </g>
}
```

If the producer must outlive the page, anchor it at the shell level (§3)
instead of inside the conditional.

## Implementation sketch (for the implementer, not the user)

`ElementRef` stays read-only by design (`element_ref.rs`: geometry pull
handle, `bind()`/`node_id()` are `pub(crate)`); portals need a sibling
`PortalRef` bound through the same `ref=` lowering (`primitives/attr.rs:8`
maps `ref` → `bind_ref`). Mounts must go *through* `reconcile_children`
(`reconcile_children.rs:74`) at drain time — never raw `TreeArena::set_children`
(`tree/arena.rs:384`), or the next keyed diff of the anchor's declared
children will reuse or delete the portaled nodes. `<portal>` lowers to an
ident (`component_arms.rs:131`), so it is a plain component with a parent
override, no macro changes. V0 constraint: anchors declare no children of
their own (assert in the drain).
