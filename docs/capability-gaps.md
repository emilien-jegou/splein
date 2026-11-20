# What riode can't build yet — capability gaps (plain language)

> **AI RESEARCH — NOT REFERENCE.** Written by an AI agent on 2026-11-20 from
> reading the code (revised same day to answer: "can we build the missing
> pieces ON the library, or do they need engine work?"). Not reference
> documentation; details age and must be re-checked against actual behavior.
> Technical specifics live in `bugs.md` and code comments, not here.

## The question this document answers

Prediction lists of missing features conflate two very different things:

- a **feature** the engine ships (a slider on a menu shelf), and
- a **seam** the library exposes that lets an app build that feature itself.

riode is deliberately built around open seams (any app can define a
custom-drawn element; the paint surface is generic; reactive state flows
through). The right question is therefore not "does riode have a video
player?" but "can the app that wants video get there with riode as a
library?". Judged per target app, with three verdicts:

- **Shippable today** — the seams suffice; work is app-side effort.
- **Buildable with workarounds** — doable this way, but with pinned
  trade-offs (performance, fidelity, or rough edges an honest plan must name).
- **Blocked** — no seam exists; no amount of app code substitutes. Engine
  work required. These few are the true "missing" list.

## Scope rule for this document

Verdicts rest **only on riode's public library API** (engine crates: the
`Primitive` extension contract, the paint surface, the reactive runtime,
public hooks and traits). Examples and fixtures are *usage demonstrations of
uncertain provenance*: they certify that a seam was wired once, at demo
quality, on a machine with one configuration — they are not engine
capability and are not counted as support for any verdict below. Parked apps
in the workspace count as usage evidence only, never capability.

| Target app | Verdict | What the app builds itself | What the engine must add |
|---|---|---|---|
| Video player | **Shippable today** (perf caveats) | decode, playback state, all controls | true per-frame texture update seam, audio clock |
| Music player | **Buildable with workarounds** | audio engine, playlists, seek | rich text (lyrics), paths (waveform) |
| File manager | **Shippable today** | selection model, menus, thumbnails | editing keys in the key contract (rename), item drag-reorder conventions |
| Markdown editor | **Buildable with workarounds** | caret/selection editing, undo, all rendering | editing keys; inline rich text for real preview |
| Spreadsheet | **Shippable today** | 2D windowing, navigation, selection, paste | editing keys; tabular numerals |
| Drawing tool (figma-like) | **Blocked as a vector editor** | pan/zoom, UI chrome, panels, raster art | vector path primitives (fills/strokes on paths) |

## The seams that make this possible (what older sections misreported)

- **Custom-drawn elements are first-class and complete.** An app-defined
  element participates in the same engine phases a built-in does — size
  negotiation, reactive updates, painting, selection, input. Per-frame work
  is publicly reachable: the ticker trait and its registration on the
  reactive runtime are public, as is the app-extension hook that runs each
  frame with engine access.
- **Custom elements can paint anything the engine paints**: fills, strokes,
  shadows, blur, glass, images, and shaped text are all available on the
  paint surface, under explicit transform and clip control. What is *not*
  on the surface is freeform geometry (see Blocked below) — only rectangles.
- **Raw pixel buffers are an accepted feed.** The image type is a plain
  RGBA8 buffer with a constructor for runtime-built pixels — decodable in
  app code and paintable through the image draw seam. (This is the breaker
  verdict: video is app-owed code riding an engine seam, not an engine
  feature.)
- **Typed characters already flow into the engine**, resolved through the
  system keyboard layout. (An earlier pass stated characters never arrive —
  that was wrong; the nuance is that a handful of *editing* keys never
  arrive, below.) Keys only reach the engine when something is focused — a
  press-to-focus model exists today; what's missing is programmatic focus
  and focus traversal.
- **Pixels are feedable as raw buffers**, and a custom element can repaint
  on its own clock — that is precisely the video path, and it works with
  the trade-off that each frame is treated as a brand-new image (whole
  texture upload; cache pressure scales with resolution).

## The workaround ledger (pinned trade-offs)

- **Video at high resolution**: every frame re-uploads as a new texture and
  the image cache is a small fixed budget — fine for windowed playback,
  wasteful at 1080p60 (hundreds of megabytes per second of uploads). A
  per-frame update seam is an engine-level upgrade, not a blocker. Note:
  the raw-buffer feed supports this path per the seam above, but the
  wiring has only been demo-certified (see scope rule); first real
  playback performance belongs to a human-run benchmark, not this note.
- **Audio does not exist in the engine**, and this does not block: the app
  brings an audio crate, owns the clock, and syncs the visuals to it.
- **Editing without editing keys**: typed letters arrive; Backspace, Enter,
  and Tab do not — they are dropped at the boundary. Minimal workarounds
  exist (e.g. reusing navigation keys) and they are unacceptable for real
  use; this is a tiny engine fix, listed in bugs.md, and the sharpest
  sharp edge on the buildable tier.
- **Rich text**: text blocks carry one uniform style. Separate blocks can be
  styled differently (headings, captions, rows) but a bold word, an inline
  link, or mixed-color lyrics inside one flowing paragraph cannot be
  expressed. Workaround for previews: render paragraph-per-element; ceiling
  on fidelity until spans exist.
- **Vector art via app-side rasterization**: an app that absolutely needs
  freeform visuals can rasterize on its own (drawing crate outside the
  engine) and blit through the image seam — this is how a canvas tool could
  limp along pre-paths, at the cost of re-rasterizing on zoom and losing
  per-shape damage. Judged "blocked" for a vector editor because the
  blit-everything shape has no path to acceptable interactivity and wastes
  the engine's retained strengths.
- **Menus/popups/tooltips**: fully hand-rollable today on engine seams
  (absolute placement, depth ordering, outside-click geometry from the
  public box-sampling hooks, pointer enter/leave). Workaround tier because
  anchoring, dismissal, and focus capture deserve shared machinery rather
  than an app re-implementing a popup system per app.

## The true "missing" list (no seam = no substitute)

1. **Editing keys in the input contract** (Backspace, Delete, Enter, Tab) —
   fix is small; without it no real text editing app-side.
2. **Inline rich text runs** — one styled flowing paragraph with mixed
   emphasis/links. Blocks markdown preview fidelity, lyrics, hypertext.
3. **Freeform vector geometry** — paths/polygons with dash/join/cap control
   on strokes. Blocks the drawing-tool archetype outright.
4. **Input methods (IME) end to end** — composition text never enters the
   picture; non-Latin keyboards are out until the platform layer carries
   composition state. (Typed Latin characters are fine, see seams.)
5. **Accessibility** — no semantic roles/labels anywhere; screen-reader
   support cannot be retro-fitted app-side because there is no tree
   vocabulary to write.
6. **Per-frame texture update** — technically workaround-able (new texture
   per frame), but the workaround caps video quality/app economics; named a
   seam-upgrade rather than a hard blocker.

Everything else in the earlier gap inventory — widgets, sliders, toggles,
menus, drag-and-drop, background work, file loading, decoding, focus
traversal, multi-window, two-way grid virtualization — is app-side work on
top of existing, public, exercised-or-near seams. Large, and worth phasing,
but not blocked.

## Suggested effort order (one thing at a time)

1. Fix the small broken things found during this review (`bugs.md`) — the
   key contract first: it converts "typing half-works" into "editing
   possible".
2. DSL composition (handlers/refs on custom components) so widget-building
   isn't paid twice.
3. A minimal widget set + shared popup machinery (menus/tooltips/dialogs).
4. Text entry proper (focus API + caret + selection editing in an input
   element) — the highest-leverage single capability.
5. Runtime file/image loading and the background-work pattern.
6. Audio in-repo (an app still could today, but a first-class clock beats N
   bespoke ones), then the texture-update seam.
7. Vector paths, then the canvas-tool archetype opens.
8. Rich text spans, tabular numerals, two-way virtualization, IME.
