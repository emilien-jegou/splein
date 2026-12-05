# Proposed: portal in the DSL — a user-level showcase

Status: **implemented** — `<portal on={…}>`, `PortalRef`, `use_portal()` and
the imperative `mount`/`replace`/`unmount` ship in `riode-core`. The user-level
examples below are pinned as a compile test
(`crates/core/riode-facade/tests/portal_page_snippets.rs`) and driven by
`examples/portal_demo`. Companion to `html-gap.md` ("Portals / teleport —
done"). Two corrections to the sketches as first written are called out where
they appear: `use_signal` takes a value, not a lazy initialiser, and a
component that receives a context read declares `Prop<T>` and evaluates it.

Every example follows the idioms of `examples/`: ambient hooks
(`use_signal`, `use_effect` — no context threading), `#[component]`
functions with typed props, `view!` bodies, `on_pointer_*` handlers, and the
`<for> / <if>` control elements.

## The idea

A portal renders children somewhere else in the scene tree, while the code
that wrote them stays where it is. You declare an anchor — an ordinary,
childless element — and everything portaled to it becomes its children for
layout, painting, and events.

```rust
// The anchor: a plain group with a ref. `use_portal` reads the ambient
// runtime, like any other hook.
let anchor = use_portal();

view! {
    <g ref={anchor} />
}
```

Two ways to put content into it.

**Declarative** — render the content where it is authored, let the portal
place it:

```rust
<portal on={anchor}>
    <text>"Consumed the ref"</text>
</portal>
```

**Imperative** — mount content from code, the way you append children to a
ref in React. This is the escape hatch for content that exists only in an
effect, a gesture handler, or an async task:

```rust
anchor.mount(view! { <text>"hello"</text> });
anchor.unmount();
```

Everything below is what that buys you in real components.

---

## 1. Tooltip that escapes its clipping parents

Tooltips are the classic portal task: the trigger sits inside scroll views
and clipped containers, and the tooltip must paint above all of it, sized to
its own text.

```rust
#[component]
fn Toolbar() -> impl IntoElement {
    let tip_anchor = use_portal();
    view! {
        <g col w="fill">
            <SaveButton label="Save draft" tip_anchor={tip_anchor} />
            // the tooltip's real home: above the toolbar, whatever clips it
            <g ref={tip_anchor} />
        </g>
    }
}

#[component]
fn SaveButton(label: &'static str, tip_anchor: PortalRef) -> impl IntoElement {
    let hovered = use_signal(false);

    view! {
        <g
            col
            w="fill"
            h=40
            place="center"
            on_pointer_enter={move |_: &HoverInfo| hovered.set(true)}
            on_pointer_leave={move |_: &HoverInfo| hovered.set(false)}
        >
            <text s=14 lh=18 color={INK}>{label}</text>
            <if hovered.get()>
                <portal on={tip_anchor}>
                    <text s=12 lh=16 color={MUTED} y=26.0>"Click to save"</text>
                </portal>
            </if>
        </g>
    }
}
```

The tooltip positions in the anchor's coordinate space (`y=26.0` puts it just
below the trigger) but is laid out to its own text size — it never stretches
the button, and it paints above whatever scroll view the button lives in,
because its parent for painting is the anchor.

## 2. Dropdown menu from a select

The menu opens "from" the field but must not be clipped by the field's box,
and the field must not resize to fit the menu.

```rust
#[component]
fn Select(value: Signal<String>, options: Signal<Vec<String>>) -> impl IntoElement {
    let menu = use_portal();
    let open = use_signal(false);

    view! {
        <g col w=220>
            <g ref={menu} />
            <g
                row w="fill" h=36 p=8
                hit_test="opaque"
                on_click={move |_| open.set(!open.get())}
            >
                <text s=13 color={INK}>"{value}"</text>
                <text s=13 color={MUTED}>"▾"</text>
            </g>
            <if open.get()>
                <portal on={menu}>
                    <g col w="fill" y=40.0>
                        <for option in options.get() key={option.clone()}>
                            <text
                                s=13
                                lh=28.0
                                color={INK}
                                on_click={move |_| {
                                    value.set(option.clone());
                                    open.set(false);
                                }}
                            >{option.clone()}</text>
                        </for>
                    </g>
                </portal>
            </if>
        </g>
    }
}
```

The menu's option clicks land on the real tree under the anchor; the field's
`on_pointer_leave` doesn't fight the menu, because the pointer travelling
from field to menu crosses the anchor's subtree, not a sibling popup layer.

## 3. Toasts distributed through context: the anchor as a provided service

This is the case that makes portals scale: the anchor lives at the shell,
but *any* feature deep in the tree needs to raise a toast. The ref travels
through reactive context — declared once, provided once, consumed anywhere
under the provider without prop threading.

```rust
// Declared once, at module scope — the call site is the identity:
static TOASTS: Context<PortalRef> = initContext!();
```

The shell provides it. `Context::provide` takes a `Signal<T>`, so the anchor
rides in a signal; `PortalRef` is `Clone`, and its identity never changes
after creation, so the signal is write-once:

```rust
#[component]
fn ToastProvider() -> impl IntoElement {
    let anchor = use_portal();
    let channel = use_signal(move || anchor);

    view! {
        <Provider grant={TOASTS.provide(channel)}>
            <g col w="fill" h="fill">
                {children}
                <ToastHost toasts={TOASTS.get()} />
            </g>
        </Provider>
    }
}

// The host binds the anchor it was given — it does not mint its own:
#[component]
fn ToastHost(toasts: PortalRef) -> impl IntoElement {
    view! {
        <g ref={toasts} col x=24.0 y=900.0 gap=8 />
    }
}
```

Any feature under the provider consumes it. `TOASTS.get()` returns a lazy
marker: bind it into a child's props (it resolves against the nearest
enclosing provider when the prop is evaluated) — never read it eagerly in
the component body:

```rust
#[component]
fn DangerZone(toasts: PortalRef) -> impl IntoElement {
    view! {
        <g>
            <text
                s=14
                color={DANGER}
                on_click={move |_| push_toast(&toasts, "Account deleted".into())}
            >"Delete account…"</text>
        </g>
    }
}

// The wiring — the context value lands in the child's prop:
#[component]
fn SettingsPage() -> impl IntoElement {
    let toasts = TOASTS.get();
    view! {
        <DangerZone toasts={toasts} />
    }
}
```

There is exactly one handle in this story: `use_portal()` minted it once in
the provider, the context carried it to `ToastHost` (which binds it as the
anchor) and to `DangerZone` (which mounts into it). Nobody mints a second
handle and hopes they match.

Missing provider is a loud failure, not a silent one: `TOASTS.get()` with no
`ToastProvider` above panics at evaluation with the context identity, and the
reconciler turns it into a placeholder plus a console error — one unprovided
consumer cannot take down the frame, but it cannot fail silently either.

## 4. Modal that lives above the app, declared inside a feature

A settings panel deep inside a feature tree needs a scrim over the whole
window. Without a portal the feature must render the modal at the root and
thread open/close signals through every layer; with a portal the feature
keeps its own state.

```rust
#[component]
fn DangerZone() -> impl IntoElement {
    let modal = use_portal();
    let confirming = use_signal(false);

    view! {
        <g col w="fill" gap=8>
            <text s=14 color={DANGER} on_click={move |_| confirming.set(true)}>
                {"Delete account…"}
            </text>
            <if confirming.get() presence="pop">
                <portal on={modal}>
                    <g w="fill" h="fill" hit_test="opaque" on_click={move |_| confirming.set(false)}>
                        <g col w=320 h=140 place="center" gap=12 fill={SURFACE} hit_test="opaque">
                            <text s=14 color={INK}>"Really delete?"</text>
                            <text s=13 color={DANGER} on_click={do_delete}>"Yes"</text>
                        </g>
                    </g>
                </portal>
            </if>
        </g>
    }
}

// Where the modal lands — the shell owns the anchor:
#[component]
fn AppShell() -> impl IntoElement {
    let modal = use_portal();
    view! {
        <g col w="fill" h="fill">
            <SettingsPage />
            <g ref={modal} />   // the modal's real home, above everything
        </g>
    }
}
```

`confirming` never leaves this function. The scrim's hit area covers the
window because its parent for layout and events is the anchor at the root,
and `presence="pop"` keeps the whole scrim mounted while its exit runs.

## 5. Drag ghost

While dragging, the dragged row follows the pointer above everything. The
ghost is created by the gesture, lives for the gesture, dies with it — and
it is declarative end to end: state drives it, no imperative mounting.

```rust
#[component]
fn DraggableRow(row: RowSpec, ghost: PortalRef) -> impl IntoElement {
    let pos = use_signal(Point::ZERO);
    let dragging = use_signal(false);

    view! {
        <g
            row w="fill" h=44 place="center"
            on_pointer_down={move |_: &PointerEvent| {
                dragging.set(true);
            }}
            on_pointer_move={move |e: &PointerEvent| {
                if dragging.get() { pos.set(e.position); }
            }}
            on_pointer_up={move |_: &PointerEvent| {
                dragging.set(false);
                pos.set(Point::ZERO);
            }}
        >
            // …the row's real content…
        </g>
        <if dragging.get()>
            <portal on={ghost}>
                <g
                    x={move || pos.get().x}
                    y={move || pos.get().y}
                    opacity=0.85
                    hit_test="passthrough"
                >
                    {row.preview()}
                </g>
            </portal>
        </if>
    }
}
```

State drives everything: `dragging` mounts and unmounts the portal through
the ordinary `<if>` path, `pos` moves the ghost and is reset on release. The
ghost is `hit_test="passthrough"` so it never intercepts the pointer it
follows.

## 6. Notification badge on a dock icon

The dock icon is rendered by the shell; the badge count belongs to the app's
state. Portal the badge to the icon instead of exposing icon internals.

```rust
// Shell:
#[component]
fn MailIcon(badge_anchor: PortalRef) -> impl IntoElement {
    view! { <icon name="mail" ref={badge_anchor} /> }
}

// App feature:
#[component]
fn UnreadBadge(unread: Signal<u32>, badge_anchor: PortalRef) -> impl IntoElement {
    view! {
        <if unread.get() > 0>
            <portal on={badge_anchor}>
                <g w=16 h=16 place="center" fill=0xCC3300>
                    <text s=10 color={Color::WHITE}>"{unread}"</text>
                </g>
            </portal>
        </if>
    }
}
```

---

## Mixing imperative and declarative writes on one anchor

Both drive the *same* child list through the *same* owner, so they compose:
`mount()` appends alongside whatever the `<portal>` rendered, and the
portal's removal tears down only its own contribution — the keyed diff
distinguishes the two by the portal's identity. The rule that makes this
safe is the same one-writer rule as everywhere else: one anchor, one owner;
`mount()`/`replace()`/`unmount()` and a mounted `<portal>` are all clients
of that owner, not competing owners.

What is still an error is two *declarative* portals (two `<portal>`s) on one
ref — two owners of one list — and that stays rejected (FAQ).

## What portal does and does not do

| | |
|---|---|
| Layout | Portaled children are the anchor's children: they position in the anchor's coordinate space and size the anchor. Give the anchor an explicit size if it must not grow. |
| Painting | Portaled content paints with the anchor's layer/z-order — above clipped ancestors of the authoring site. |
| Events | Hits follow the real tree: they bubble through the anchor's ancestors, not the authoring site's. |
| Inherited style | Flows from the anchor's ancestors, not the authoring site's. A portal inside an `opacity={0.5}` container does not dim its content. |
| Reactivity | Unchanged: props, signals, effects run in the scope where the content is written. |
| Lifetime | The anchor dying removes portaled content; `<if>` around a `<portal>` unmounts (with `exit=` animations) like any conditional. |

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
let layer = use_portal();

view! {
    <g col w="fill" gap=8>
        <text>"Card title"</text>
        <rows/>
        // dedicated slot for portaled content, sized and placed like any child
        <g ref={layer} w="fill" h=120 />
    </g>
}
```

### "How do I share a portal across the tree — props or context?"

Context. That is how every cross-tree handle in this engine travels, and a
portal anchor is exactly that. Threading the ref through props works for one
hop (§6 passes it one level), but a toast anchor needed three layers deep
would drag `toasts` through every intermediate component. Context keeps the
intermediates untouched:

```rust
static TOASTS: Context<PortalRef> = initContext!();

// provider (§3), consumer (§3's DangerZone). The ref travels down through
// context; the toasts travel up through the portal. Neither crosses the
// components in between.
```

### "How do I remove one specific toast, not everything?"

Key the mounted content and mount a replacement batch. Mounts diff against
what is already under the anchor, so a key that survives stays mounted and a
key that disappears animates out (see the `replace` example above, §3's
FAQ).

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

Yes — `hit_test="passthrough"` skips the subtree in collision, the same as
for any element:

```rust
view! {
    <portal on={overlay_anchor}>
        <g hit_test="passthrough">
            <text>"read-only overlay, clicks pass through"</text>
        </g>
    </portal>
}
```

The scrim in the modal example (§4) is the opposite: `hit_test="opaque"`
absorbs hits on purpose, so a click outside the dialog closes it.

### "What happens if the anchor unmounts while content is portaled to it?"

The portaled content goes with it, exactly like children do. There is no
dangling anchor to clean up, and re-declaring the anchor reattaches future
content — but content mounted in between is dropped, so anchors should live
as long as their producers:

```rust
// anchor inside a conditional: the toast dies with the page
<for page in pages key={page.id.clone()}>
    <g col key={page.id.clone()}>
        {page.body}
        <g ref={page.toast_anchor} />
    </g>
</for>
```

If the producer must outlive the page, anchor it at the shell level (§3)
instead of inside the conditional.

### "Two portals point at the same ref — what happens?"

One writer per anchor. Two `<portal>`s mounting into the same anchor means
two reconcilers driving one child list; whichever diffs second sees the
first's nodes as unkeyed strays and tears them down. V0 refuses the claim
rather than picking a winner, and it refuses it *without a panic*: the rival
`<portal>` renders nothing of its own, so the first owner's content simply
stands and the console names the mistake once:

```rust
let shared = use_portal();

// refused with one console error: "a portal anchor is claimed by two
// <portal>s; the first one keeps it" — the rival's content never mounts, and
// nothing around it is disturbed
view! {
    <portal on={shared}><text>"A"</text></portal>
    <portal on={shared}><text>"B"</text></portal>
}
```

Note the difference from two `mount()` calls on one ref (§3): successive
mounts *append* through one owner — that is the toast pattern and it is
fine. Two *portals* are two owners of one list, and that is the error. If two
features genuinely need the same screen region, chain them: the anchor holds
one portal whose content contains a second anchor.

### "What if I mount before the anchor exists?"

The mount queues. A `PortalRef` created in one component can be mounted
before the component declaring `<g ref={...}>` has ever run — the mount is
buffered and flushed on the first frame the anchor is bound:

```rust
// producer runs first — fine, the mount waits
fn boot_notifier(toasts: &PortalRef) {
    toasts.mount(view! { <text>"started"</text> });   // buffered
}

// host declares the anchor later in the same frame
#[component]
fn ToastHost(toasts: PortalRef) -> impl IntoElement {
    view! { <g ref={toasts} col x=24.0 y=900.0 /> }
}
```

The reverse order — host first, producer later — is the ordinary §3 flow.
Either order works; pairing is by shared handle, not by ordering.

### "Can a portal contain its own anchor?"

No — that is a cycle: the anchor's children would contain the portal whose
children contain the anchor. V0 rejects it at mount (same loud rejection as
the two-portal case):

```rust
let self_ref = use_portal();
view! {
    <portal on={self_ref}>
        <g ref={self_ref} />    // rejected: anchor inside its own portal
    </portal>
}
```

Chaining through a *different* anchor is fine and is the intended way to
nest layers (§4's modal portal is exactly this, one level deep).

## Implementation (landed — the sketch below is corrected where it was wrong)

`ElementRef` stays read-only by design (`element_ref.rs`: geometry pull
handle, `bind()`/`node_id()` are `pub(crate)`); portals need a sibling
`PortalRef` with an ambient `use_portal()` hook, bound through the same
`ref=` lowering (`primitives/attr.rs:8` maps `ref` → `bind_ref`). Mounts must
go *through* `reconcile_children` (`reconcile_children.rs:74`) at drain time
— never raw `TreeArena::set_children` (`tree/arena.rs:384`), or the next
keyed diff of the anchor's declared children will reuse or delete the
portaled nodes. `<portal>` **does** need a macro change, contrary to what this
sketch first claimed. A lowercase tag is handled by `engine/generic.rs` as an
*element*: it lowers to `tag::build()` plus attribute setters and child
wiring, never to a component. So `portal` joined `is_builtin_element`, its tag
resolves to `#runtime::dsl::portal` (a core element, not an elements widget),
and the tag has its own `append_children` arm that keeps its children as
`ChildSegment`s — `<if>`, `<for>` and `{}` inside a portal stay control flow
and are flattened in the authoring scope, where their hooks belong. The
builder (`PortalBuilder::on` / `child_segments`) exists only for that
lowering; `portal(on, children)` remains the Rust-side constructor.

Three things the sketch did not anticipate, all now implemented:

- **Teardown.** `ElementNode` has no unmount hook, and `Drop` fires on every
  rebuild (elements are recreated each reconcile), so ownership is tracked by
  the marker node id. The drain drops a portal's content when its owner node
  is no longer valid — `NodeId` is generational, so a recycled slot cannot
  pass for a live owner.
- **Cycle.** A content group binding the same handle moves the anchor into its
  own subtree. `PortalRef::bind` refuses a rebind to a descendant
  (`arena.parent`), and the drain re-checks after reconciling, because a
  parent link is written *after* the child that mounts it reconciles.
- **Bounded drain.** The scheduler alternates portal drain and reactive drain;
  that loop is now capped at four rounds like the typed-event loop, and logs
  when a mount keeps writing signals.

V0 constraint, enforced at `GroupDef::bind_handles`: an anchor that declares
children of its own binds no portal (one owner per child list, and a loud
log).
