# dsl-change.md — every desired API change, in one place

> **What this is.** Every proposal in `roadmap/` that changes what an app author writes, gathered
> into one Rust listing so the set can be judged as a whole instead of file by file. Nothing here is
> implemented unless it says `LANDED`; the code is illustrative — it is written the way it would be
> written in a view, not as a compiling program.
>
> **Where the truth lives.** Each section names its roadmap file. That file owns the reasoning, the
> gate and the design decisions; this document owns only the *shape of the surface*. When a section
> is built or dropped, the roadmap file changes and this file is regenerated from it. The hook sweep
> in section 6 is planned item by item in `roadmap/hooks.md`.
>
> **How to read the status.**
>
> | Mark | Means |
> | :-- | :-- |
> | `OPEN` | proposed, not written. The shape is decided, the code is not. |
> | `NEXT` | the highest-priority item of its file — the one that lands first. |
> | `LANDED` | in the tree today; shown so the whole surface reads as one language. |
> | `DEFERRED` | parked with a reason. Shown because a parked spelling still constrains the open ones. |
> | `INTERNAL` | not author-facing: an extension point, a gate, a Rust-side API. Listed so nothing is lost. |
>
> **The four rules every proposal below is judged against** (`.agents/coding-style.md`, and
> `roadmap/signatures.md` for the last two):
>
> 1. **A prop is a word, a value is a value.** `p={12}` and `p="10 20"` are one prop with two
>    spellings only where the string cannot be expressed as a value.
> 2. **A grammar is checked while compiling.** No prop grammar parses at startup; the last one
>    (`enter=`, `exit=`) moved in 2026-12-07.
> 3. **A constructor takes the minimum, then chains.** A default spelled out as an argument is a
>    decision the reader has to un-read.
> 4. **A hook that takes a value is a method on that value.** The verb is `.bind` — `use` is a Rust
>    keyword, so `.use(x)` would only compile as `.r#use(x)`, and `bind` already means "tie a value
>    to a live thing" in `bind_ref=`, the keymap and the drag region. `.bind(x)` recalls a slot,
>    `.bind()` claims this node's slots, `.track(x)` claims none. The other half of the rule is
>    **direction**: a verb says what happens to the *returned* value, never to the argument.
>    `Transition::ease(0.2).track(pointer_x)` is a curve tracking `pointer_x` — the source feeds
>    the result, so `x.tracked(t)` (the value-side mirror) is `t.track(x)` and not the reverse.
>    `use_` survives only for the hooks
>    that claim a slot and have no subject (`use_signal`, `use_effect`, `use_window_size`); `on` is
>    reserved for events.

---

```rust
// ════════════════════════════════════════════════════════════════════════════════════════════════
// 1 · CHILD POSITION — control flow, and what counts as a child
//     roadmap/dsl-control-flow.md · roadmap/seams.md                          OPEN
// ════════════════════════════════════════════════════════════════════════════════════════════════

// Rust-style control flow between children. Braces where Rust puts them, bindings and guards from
// Rust, and position alone decides whether it selects elements or evaluates to a value.
if *open { <g p={12}>"on"</g> } else { <text fs={13}>"off"</text> }

match state.get() {
    Some(id) if id > 0 => { <Row id={id} /> },
    _ => { "none" },
}

for (i, row) in rows key={|row| row.id} {
    <Row row={row} />
}

// The same file: a *prop-position* `if` stays a conditional assignment, a child-position one selects
// elements. Neither needs a marker to tell them apart.
<g @hovered={hovered} if @hovered { fill=0x27272A }>
    if hovered.get() { <text fs={13}>"on"</text> }
</g>

// A child is any value that can become one — not only `Element`, not only a string literal.
// The four seams that are still refused today:
<col>{count}</col>                      // Signal<f32> — any Display handle becomes the run
<col>{rows}</col>                       // Vec<GroupElement> — impl<T: IntoElement> IntoSplice for Vec<T>
<col text:fs={13}>{maybe_label}</col>   // Option<String> — None splices nothing
view! { {data.data.get()} }             // a {expr} as the view root, spliced through text::run

// And one name for both halves of a builder: `child` takes the value `splice` takes.
card.child(label)
card.splice(label).text_fs(12)          // 12 px — the moment changes, the spelling does not
card.text_fs(12).splice(label)          // 12 px


// ════════════════════════════════════════════════════════════════════════════════════════════════
// 2 · GRAMMARS — one parser, one spelling, checked while compiling
//     roadmap/grammars.md                                                     NEXT
// ════════════════════════════════════════════════════════════════════════════════════════════════

// ── LANDED (2026-12-07) — every attribute grammar is now build-time ──────────────────────────────
<g transition="spring:bounce=0.4:duration=0.6" />     // was a startup panic in debug
<g enter="opacity 0 y 20" exit="opacity 0 y -20 ease 0.15 out" />
<g p="10 20" />                                        // 1–4 values, CSS order
<g w="100vw" h="60vh" />                               // vmin/vmax/fill-min too
<g fill="#f80" />                                      // short hex, same list as Color::from
<g filter="grayscale, saturate 0.5" />
<col text:text_shadow="0 2 4 #00000066">"legible"</col>

// ── LANDED — the call-site twins, for a value built in Rust rather than on a box ─────────────────
let snappy = transition!("spring:snappy");
let dragged = drag!("x snap=0,110,220 elastic=0.15 momentum");
let toast: Shadow = shadow!("0 8 24 #00000066");
let muted: ColorMatrix = filter!("grayscale, saturate 0.5");
let halo: GlyphShadow = text_shadow!("0 0 12 #00000055, 0 1 2 #00000099");
let wide: Size = sizing!("100vw");
// and the paint family, unchanged: `fill!` `stroke!` `outline!` `shape!` `mask!` `transform!`

// ── OPEN — the spacing grammar has no call-site twin yet ────────────────────────────────────────
// `p="10 20"` is build-time on a box (LANDED above); a *value* built in Rust still has to reach
// for the constructors. One macro per family, the same shape as the others:
let box4: Padding = padding!("8 16 24 32");
let gap2: Gap = gap!("8 16");

// ── OPEN — holes: a live segment inside a grammar ───────────────────────────────────────────────
// The literal keeps its grammar and takes the live value. One rule, whichever prop:
<g shadow="0 8 {blur} #00000066" />
<g fill="linear-gradient(90deg, #101014, {tint})" />
<g filter="grayscale {amount}" />          // amount: Signal<f32> — live, no re-parse

// ── OPEN — a user-authored grammar is a kit call, not a fork ────────────────────────────────────
// A third-party prop's string form cannot be written without forking the value-parser crate today.
riode_grammar! { accent { coral | teal | slate } }
<Card accent="coral" />
<Card accent={accent} />                   // the Rust value still works: one prop, two spellings

// ── OPEN — the parity audit (four checks per grammar: coverage, defaults, composition, one obvious
//    spelling). The asymmetries it must decide, named now so they are not discovered later:
//      p takes a box, px does not  ·  m takes a box, mx does not
//      shadow layers and fill stages touch the same surface
//      enter/exit timing vs the element's transition= — who wins, and is it sayable?

// ── OPEN — the value on the right of `=`, and the name on the left (roadmap/props.md) ───────────
// Braces in prop position mean "this is a block". A value is written bare, and the compiler already
// agrees: `strip_braces` unwraps a single-expression block, so the two spellings are one token
// stream. Two exceptions, both real: a multi-statement block, and a struct literal (whose `{` the
// parser reads as children — that case gets a diagnostic naming the fix).
<col gap={8} text:fs={14}>"braces that mean nothing"</col>       // what the pages teach today
<col gap=8 text:fs=14>"the same prop, written once"</col>

// The name on the left: `-` and `:` already map to `_` before the setter is resolved, so an event
// is named the way the platform names it. Rust keeps `on_pointer_down`; the view says:
<g on:pointer-down={move |e: &PointerEvent| press(e)} />
// and kebab stops there — a prop whose value is Rust (`align_self=Align::End`) stays snake_case.


// ════════════════════════════════════════════════════════════════════════════════════════════════
// 3 · LAYOUT AND MOTION — writes are transactions, motion starts itself
//     roadmap/animation-triggers.md                                           NEXT
// ════════════════════════════════════════════════════════════════════════════════════════════════

// ── LANDED — a moved box glides, measured where the move is made ────────────────────────────────
anim::config::set_layout_motion(true);     // once, in setup
<g layout_motion="none" />                 // this one must jump

// ── NEXT — a layout write is a transaction, not a hook with begin()/end() ───────────────────────
// One closure, because none of that state belongs to an element: it is one engine-wide window plus
// the writes inside it. A closure cannot be left open by an early return.
layout::transaction(|| {
    w.set(320.0);
    h.set(180.0);
});
layout::forget(&r);                        // the next diff reads the box as new

layout::transaction(|| {                   // the ordinary case the hook never had a spelling for
    size.set(Sizes::Wide);
    density.set(1.2);
    mode.set(Mode::Compact);
});

// ── OPEN — two-pointer gestures, and a drag that starts on another element ──────────────────────
// `on:pinch` is the elegance reference for everything in section 4: a handler says what it does, at
// the place it does it. The `on:` namespace itself is section 6.
<g on:pinch={move |p: &PinchInfo| zoom.set(p.scale)}>

// ── OPEN — the gesture vocabulary: one prop per recognisable gesture (roadmap/gestures.md) ──────
// Samples are complete and they are not what an app writes. Only `on:drag-*` is a gesture today.
// LANDED — scale, rotation and a two-finger pan (scale == 1.0) are one event, aimed at the
// centroid, routed to the common ancestor of both contacts, and cumulative since the start.
<g on:pinch={move |p: &PinchInfo| zoom.set(p.scale)}>
// LANDED — fired once, when the throw passes SWIPE_SPEED and SWIPE_DISTANCE; one finger or two.
<g on:swipe={move |s: &SwipeInfo| if s.direction == SwipeDirection::Left { next() }} />
// LANDED — the gesture was taken away (focus lost, pointer gone, compositor grab).
<g on:pointer-cancel={move |c: &CancelInfo| row.home()} />
// LANDED — the secondary press, named; fires while the press is still a press.
<g on:context-menu={move |c: &ContextInfo| menu.open_at(c.position)} />
// LANDED — one contact, held still past LONG_PRESS_SECS; disarmed by travel, release or cancel.
<g on:long-press={move |p: &LongPressInfo| peek.begin(p.position)} />
<g on:key-up={move |k: &KeyEvent| peek.end()} />
<g on:focus={…} on:blur={…} />
// a tap is a tap whatever the finger count — smart zoom needs no prop of its own
<g on:click={move |c: &ClickInfo| if (c.click_count, c.contacts) == (2, 2) { toggle_zoom() }} />
// a pen in proximity is not a mouse, and enter/leave is already the right life for it
<g on:pointer-enter={move |h: &HoverInfo| if h.kind == PointerKind::Pen { preview.set(Some(h.position)) }} />

// ── OPEN — a scroll-driven timeline, declared on the element ────────────────────────────────────
<g from="opacity 0" timeline="view entry cover 40%" transition={spring} />

// ── OPEN — scroll release behaviours ────────────────────────────────────────────────────────────
let shown = card.viewport_progress().map(|v| v >= 0.3).once();
scrub_with(handle, progress, Scrub::Snap);

// ── LANDED — the stagger the grammar already has (not a constructor taking the index) ───────────
<for row in rows key={|r| r.id}>
    <g enter="opacity 0 stagger 0.04" />   // the index exists here; the author should not name it
</for>

// ── LANDED — a 2-D stagger, and a per-item target computed at play time ─────────────────────────
let s = Stagger::grid(rows, cols, 0.05, StaggerFrom::Center);   // rings, not indices
timeline().stagger_each().stagger(s).from(0.0)
    .to(|index| cells[index].offset)      // called at play, not at declaration
    .transition(t).write(move |i, v| cells[i].set(v)).call().play();

// ── OPEN — the element form of `animate`, and the steady-state prop ─────────────────────────────
animate(&target, x, 100.0);
animate_with(&target, x, 100.0, Transition::spring(Spring::bouncy()));
<g animate="opacity 1 x 0" exit="opacity 0 ease 0.15" />   // enter/steady/exit, one grammar

// ── OPEN — an imperative control surface, naming every animation on the element ─────────────────
let anim = target.controls();
anim.stop();                               // leaves the value where it is, not at the target
anim.start(reveal).finished();

// ── OPEN — target-first timeline segments, and a finite repeat with a gap ───────────────────────
timeline().to(&x, 100.0, spring).play();    // `from` defaults to the value at play time
timeline().then(0.0, 1.0, pulse, move |v| o.set(v)).play().repeat(3).delay(0.2);

// ── OPEN — a zero-duration transition, and a jump that does not disarm the next one ─────────────
x.jump_to(400.0);                          // this update lands; the transition stays armed

// ── OPEN — presence: a third mode, and variants orchestrated once ──────────────────────────────
<if open.get() presence="sync">            // the entrant mounts while the leaver is still leaving
    <g exit="opacity 0 y -8">"tab"</g>
</if>

<g variants={card_variants} stagger_children=0.05>


// ════════════════════════════════════════════════════════════════════════════════════════════════
// 4 · ELEMENT-LEVEL BINDINGS — the words on the box, never a value handed to `attach`
//     roadmap/animation-triggers.md · roadmap/grammars.md                      OPEN
// ════════════════════════════════════════════════════════════════════════════════════════════════

// ── OPEN — `drag=` as an attribute (owner's call: words on the box, not a `Drag` trait) ─────────
<g drag="x snap=0,110,220 elastic=0.15 momentum" w={220} h={36} />

// ── LANDED, unchanged — the spec still exists as a value for a box built at run time ────────────
let drag = use_drag(drag!("x snap=0,110,220 elastic=0.15 momentum"));
<g attach={drag} w={220} h={36} />

// ── OPEN — and the run-time spec claims its own slot instead of being handed to a free function
//    (section 6: `.bind()` with no argument means what `bind_ref=` means)
let drag = drag!("x snap=0,110,220 elastic=0.15 momentum").bind();
<g attach={drag} w={220} h={36} />

// ── OPEN — `input.reveal`, reachable from a view that holds the ref and the scrollers ───────────
input.reveal(&row, &[list, outer]);


// ════════════════════════════════════════════════════════════════════════════════════════════════
// 5 · TIMING AND EASING VALUES — the minimum, then a chain
//     roadmap/animation.md · roadmap/signatures.md                            NEXT
// ════════════════════════════════════════════════════════════════════════════════════════════════

// ── NEXT — a curve is a decision only when it is not the default ────────────────────────────────
Transition::ease(1.0)                      // linear, because that is what it means
Transition::ease(0.25).out_cubic()         // and the curve when it is
Transition::ease(0.25).steps(5)            // a stepped curve, named

// ── OPEN — spring sugar: author the feel, the solver finds the numbers ──────────────────────────
Spring::bounce(0.4, 0.6)                   // was `Spring::new(250.0, 14.0, 1.0)`: three numbers to read
Spring::snappy()                           // and the presets stay presets

// ── OPEN — the shapes still missing from `Ease` ─────────────────────────────────────────────────
Transition::ease(1.0).steps(5)              // 5 discrete ticks, not a smooth ramp
Ease::back(0.3)                             // and the back/anticipate family beside it
Ease::anticipate(0.3)


// ════════════════════════════════════════════════════════════════════════════════════════════════
// 6 · HOOKS AND CONSTRUCTORS — the rule, applied to every hook in the tree
//     roadmap/hooks.md                                                        NEXT
// ════════════════════════════════════════════════════════════════════════════════════════════════

// ── THE RULE ────────────────────────────────────────────────────────────────────────────────────
// A hook whose subject is a value the engine owns becomes a method on that value, with the subject
// moved to the front. Three verbs, three lifetimes:
//   .bind(x)   — claims a slot in this component and recalls it across rebuilds. That is the hook.
//   .bind()    — claims this node's slots, exactly like `bind_ref=`. No argument, one meaning.
//   .track(x)  — claims nothing: the curve follows `x`, for whoever holds the returned signal.
// Direction is part of the verb: the argument is the source and the returned value is what moves.
// `x.tracked(t)` is the value-side mirror of `t.track(x)` — past participle, same direction.
// `use_` survives for the nineteen hooks with no subject, because there the prefix is load-bearing:
// it says *this line consumes a hook slot*, so inserting a line above it changes identity and
// reordering two of them is a bug. `on` is reserved for events.

// ── NEXT — thirteen hooks become methods, and `Transition::on` becomes `.track`/`.bind` ──────────
Transition::ease(0.25).out_cubic().bind(target);           // use_transition(t, target)
Spring::snappy().track(target);                            // Transition::on(target)
Transition::snappy().bind(raw_value);                      // use_transition(t, raw)
Spring::snappy().animate(0.0);                             // use_spring(0.0)
Transition::ease(0.3).out_cubic().animate(0.0);            // use_animated(0.0, t)
Transition::ease(0.4).out_cubic().playback(0.0, 1.0);      // use_playback(t, 0.0, 1.0)
spring.initial(0.0).gate(hovered, 0.0).gate(pressed, 6.0).bind();   // use_gated_transition(…)
card.viewport_progress();                                  // use_viewport_progress(&card)
card.in_view(0.25);                                        // use_in_view(&card, 0.25)
r.flip(trigger, Spring::snappy());                         // use_flip(r, trigger, spring)
r.follow(want_centre, grab_dy);                            // use_follow(r, wc, grab_dy)
r.layout(Spring::snappy());                                // use_layout(r, spring) — on the delete list
drag_value.value.velocity();                               // use_velocity(drag_value.value)
offset.scroll_info(content_h);                             // use_scroll_info(offset, content_h)
state.variants([("open", || timeline().to(…))]);           // use_variants(state, entries)

// the gated form is the one that closes a contradiction: four arguments, a `Vec` of `(fn, Prop)`
// pairs and a `None` meaning "no base" become a chain of gates, each taking exactly the pair

// ── OPEN — two hooks that claim this node's slot, with no argument to bind to ───────────────────
let drag = drag!("x snap=0,110,220 elastic=0.15 momentum").bind();   // use_drag(spec)
let tracks = tracks.bind();                                          // use_scroll_tracks(init)

// ── OPEN — two hooks that should not exist ─────────────────────────────────────────────────────
// use_layout_id(id, target, handle, _spring) — the `spring` is accepted and ignored, and the engine
//   glides a moved box itself now. Deleted.
// use_format_computed(template) — duplicates the `computed!` macro, the documented spelling. Deleted.

// ── LANDED and staying — nineteen hooks with no subject, grouped by what they actually are ──────
use_signal(0); use_signal_keyed("row", row);   // claim a slot: the prefix is the warning
use_ref(); use_portal(); use_observer(|o| o.threshold(0.5)); use_scroll(0.0);
use_effect(move || …); use_effect_post_layout(|t| …); use_async(move || load()); use_gesture();
use_motion_config(); use_leaving(); use_presence_data::<Card>();   // read an ambient `Ctx` token
use_window_size(); use_frame_clock(); use_clipboard();             // read the app, claim no slot
use_interval(1.0, …); use_interval_toggle(0.5); use_timeout(0.4, …);

// The window/clock/clipboard line is the only place a case for a method could be made — their `Cx`
// methods already exist (`cx.frame_clock()`, `cx.clipboard()`) and none of the three claims a slot.
// Owner's call: they keep `use_`, because a component body does not receive a `Cx` today and
// threading one through every signature costs more than the characters it saves.

// ── OPEN — `on` means a callback fires: the `on:` namespace replaces the `on_*` props ──────────
// 22 properties in the group schema, half of them a `_handled` twin of the other half. One prop
// takes a closure whose return type decides: `()` continues, `Propagation::Handled` stops.
<g on:pointer-down={move |e: &PointerEvent| press(e)} />
<g on:pointer-down={move |e: &PointerEvent| { press(e); Propagation::Handled }} />

// ── OPEN — no parameter the reader cannot name; a builder does not restate its own name ─────────
Binding::allow_repeat()                    // not `allow_repeat(allow: bool)`
GroupElement::clip()                       // not `clip(c: bool)`
GroupElement::scrollable()                 // not `scrollable(s: bool)`
MotionConfig::reduced_motion()             // not `reduced_motion(reduced: bool)`

// ── OPEN — a record argument where the arguments are already a record ───────────────────────────
Notification::new(NotificationSpec { app_name, summary, body, ..default() })

// ── DEFERRED — a test harness that names its target instead of its argument positions ───────────
harness.click("save");
harness.assert_rect("save", ResolvedRect::new(0.0, 0.0, 120.0, 32.0));


// ════════════════════════════════════════════════════════════════════════════════════════════════
// 7 · TEXT
//     roadmap/dsl.md · roadmap/dsl-deferred.md                                 OPEN / DEFERRED
// ════════════════════════════════════════════════════════════════════════════════════════════════

// ── LANDED — split and mask take the same granularity; both are staged pieces of one run ────────
// (verified: the string form compiles on `<text>` itself)
<text split="word">"each word arrives on its own"</text>
<text mask="glyph">"revealed glyph by glyph"</text>

// ── OPEN — the `text:` prefix is the *only* way a text grammar reaches a container, and one prop
//    is asymmetric about it. Verified by compiling both directions:
<col text:text_shadow="0 2 4 #00000066" text:fs={14}>"works"</col>
<text text_shadow={text_shadow!("0 2 4 #00000066")}>"works — the value, not the string"</text>
// and `text:split="word"` fails: `split` has an element prop but no grammar wrapper.

// ── DEFERRED — a font fallback chain, resolved left to right against registered faces ───────────
<text fs={15} font_family="Inter, Commit Mono">"日本語 label"</text>

// ── DEFERRED — transform the glyphs, never the source string or its offsets ─────────────────────
<text fs={13} uppercase>{label}</text>

// ── DEFERRED — baseline alignment: needs text ascent exposed to the solver ──────────────────────
<row items="baseline" gap={8}>
    <text fs={24}>"Heading"</text> <text fs={12}>"caption"</text>
</row>


// ════════════════════════════════════════════════════════════════════════════════════════════════
// 8 · LAYOUT SURFACE — the layout vocabulary still missing
//     roadmap/dsl-deferred.md                                                  DEFERRED
// ════════════════════════════════════════════════════════════════════════════════════════════════

// ── DEFERRED — per-element sticky: each header pins as it reaches the edge ──────────────────────
<ScrollView width="fill" height={400}>
    <for row in rows key={|r| r.id}>
        <g position="sticky">{row.title}</g>
    </for>
</ScrollView>

// ── DEFERRED — per-child flexbox overrides ─────────────────────────────────────────────────────
<row gap={8}>
    <PinRow order={0} />
    <g align_self="end">"footer"</g>
</row>

// ── DEFERRED — percentages in a spacing grammar, resolved against the parent box ────────────────
<col p="5%" gap="2%">

// ── DEFERRED — direction and writing mode ──────────────────────────────────────────────────────
<row gap={8} dir="rtl"> <text fs={13}>"back"</text> <text fs={13}>"title"</text> </row>

// ── DEFERRED — a per-property transition list, in the same prop ─────────────────────────────────
<g w={w.get()} opacity={shown} transition="w 180 ease-out, opacity 300 ease-in-out" />

// ── DEFERRED — four stroke widths in the same grammar, clockwise from the top ───────────────────
<g stroke="1 2 1 2 #ffffff14" />

// ── DEFERRED — `@hover` as the CSS word; `@hovered` stays canonical ─────────────────────────────
<g if @hover { fill="#3b82f6" } if @pressed { fill="#2563eb" } />


// ════════════════════════════════════════════════════════════════════════════════════════════════
// 9 · APP SETUP, INPUT, PLATFORM
//     roadmap/audit.md · roadmap/audit-defensive.md · roadmap/toolkit-system.md   OPEN
// ════════════════════════════════════════════════════════════════════════════════════════════════

// ── OPEN — the host reads the environment once and hands the engine a struct ─────────────────────
AppConfig::new()
    .render_options(RenderOptions::from_env().scale(2.0).dither(false))
    .backend_factory(riode_engine_wgpu::create_backend)
    .window(AppConfig::new().title("Aurora").size(800, 600))         // DEFERRED: multi-window
    .window(AppConfig::new().title("Palette").size(320, 200))
    .run(|| Page(PropsWhen::new()));

// ── OPEN — the controller is the keymap's only writer, and it validates ─────────────────────────
input.bind("Primary+S", "save", move || save());
keymap.bind_chords(parse_sequence("Primary+SS")?, "save", move || save());   // typo = ChordError

// ── OPEN — a name that answers the phase, not the button ───────────────────────────────────────
on:pointer-move={move |e: &PointerEvent| if e.is_drag_phase() { at.set(e.position) }}
on:pointer-leave={move |e: &HoverInfo| edge.set(edge_of(e.position))}

// ── OPEN — the audio tap fills in for a silent backend, no call-site change ────────────────────
let peaks = Peaks::new(Rc::clone(&runtime), 2);
let _tap = peaks.observe();
peaks.level(0);

// ── OPEN — the reduced-motion preference, in place before the first frame ──────────────────────
let glide = if use_reduced_motion() { x } else { Transition::spring(spring).bind(x) };


// ════════════════════════════════════════════════════════════════════════════════════════════════
// 10 · TOOLKIT — data, transport, storage, time
//      roadmap/toolkit.md                                                      OPEN
// ════════════════════════════════════════════════════════════════════════════════════════════════

// ── OPEN — cursor-paged reads: the hook owns the cursor, the append and the done flag ───────────
let feed = use_infinite_query(FeedKey).page(load_page).call();
feed.all_items.get();                      // the flattened `<for>` input
feed.next_page();                          // `has_more` comes from the page's own cursor

// ── OPEN — several queries at once, one status; the tuple is the whole API ──────────────────────
let pane = use_queries((use_query("a").fetch(load), use_query("b").fetch(load)));

// ── OPEN — one attach; `only` and `max_age` are the privacy and age rules ───────────────────────
QueryPersister::attach(use_query_client())
    .store(use_storage(Scope::Cache))
    .only(&Users::All)
    .max_age(Duration::from_secs(86_400))
    .call();

// ── OPEN — the trigger is the policy, and focus and interval join it there ──────────────────────
let unread = use_query("mail.unread").fetch(load).refetch_on_reconnect().call();

// ── OPEN — the fragment is its own field and is never sent ──────────────────────────────────────
let url = Url::parse("http://h/a?b=1#c")?;
url.query;                                 // Some("b=1")
url.fragment;                              // Some("c")

// ── OPEN — no zone rather than a wrong name ────────────────────────────────────────────────────
let zone = TimeZone::system();             // Option<TimeZone>
zone.map(|zone| zone.name());              // None when the zone cannot be named


// ════════════════════════════════════════════════════════════════════════════════════════════════
// 11 · NOT AUTHOR-FACING — listed so nothing is lost
// ════════════════════════════════════════════════════════════════════════════════════════════════

// ── INTERNAL — the extension point stops handing out the tree (roadmap/audit.md C1, the only
//    Critical finding left). Not a DSL change; it is what makes an element author safe.
fn reconcile(&self, ctx: &mut ReconcileCtx) -> NodeId;

// ── INTERNAL — two unrelated types stop sharing a name (roadmap/audit.md M12) ───────────────────
use riode_toolkit_net::OnlineProbe;
use riode_toolkit_network::Connectivity;

// ── INTERNAL — a boundary that caught a panic renders the aftermath and says nothing
//    (roadmap/never-crash.md) ────────────────────────────────────────────────────────────────────
// the incident block is the only narration; a boundary does not restate it
```

---

## What this set is, judged as a whole

| Section | Items | State | The one thing to decide |
| :-- | --: | :-- | :-- |
| 1 · child position | 8 | open | Rust-style `if`/`match`/`for` in child position is the largest surface change in the set — it makes the DSL a Rust dialect rather than a tag language |
| 2 · grammars | 8 + 9 landed | open / landed | holes (`{blur}` inside a literal) are the constraint on everything else in this section |
| 2b · prop values & names | 6 | open | braces mean a block, so a literal is written bare — 150 doc sites teach the opposite |
| 3 · layout & motion | 10 | 1 landed, 9 open | the transaction form is the decision that unblocks five others |
| 4 · element bindings | 3 | 1 landed, 2 open | `drag=` on the box: the last attribute grammar that is still a value |
| 5 · timing values | 6 | open | `.bind()` removes `Ease::Linear` from the codebase; it is the biggest mechanical sweep |
| 6 · hooks & `on` | 13 renamed + 2 bare-bind + 2 deleted + 19 kept | open | `on` must mean a callback fires; everything else in the section follows from it |
| 7 · text | 4 | 2 landed, 2 deferred | font fallback chains are the one with a real user waiting |
| 8 · layout surface | 7 | deferred | sticky is the only one that pays for itself without a rethink |
| 9 · setup, input, platform | 8 | open | `AppConfig` growth: this is where the "no ambient env" rule lands |
| 10 · toolkit | 6 | open | the persistence adapter and `use_queries` are the two that change how apps are written |

**Rule 4 met two proposals head-on, and both are now settled.**

1. `Enter::stagger(index, 0.05, t)` (section 3, as originally written) loses to the grammar:
   `enter="opacity 0 stagger 0.04"`, because the index already exists inside `<for>`. If the element
   form cannot see it, the element form is the bug.
2. The gated transition was the case that decided whether rule 4 is absolute or "a method where there
   is a subject". It is the second: four positional arguments — including a `Vec` of `(fn, Prop)`
   pairs and a `None` that means "no base" — become `.initial(0.0).gate(hovered, 0.0).gate(pressed,
   6.0).bind()`, where each `.gate` takes exactly the pair it replaces.

**One question is left open in section 6**, and it is the only one: bare `.bind()` means `bind_ref=`
("claim this node's slots"), which is the right reading for `spec.bind()` and `tracks.bind()` — but if
that reads as two meanings of one verb rather than one meaning with an obvious ellipsis, those two
hooks keep `use_` and the sweep loses two renames.
