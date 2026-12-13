# video.md — a clip in a box: the four gaps, and the one that is ours

**Read against the tree on 2026-12-21.** `<video>` is filed in `missing-features.md` at **High** because
the owner asked for it, not because the row was already true: the row said *"no decoder dependency"*,
which is the smallest of four gaps and the only one that is somebody else's code. The other three are
engine-side, and one of them is not even video's — it is the same missing primitive **animated images**
needs, which is why this file is p1 for two High rows at once.

## What exists, and why each piece is not enough

| Fact | Evidence | Consequence for a clip |
| :-- | :-- | :-- |
| An image is CPU bytes behind an `Arc`: `ImageSource { width, height, data: Arc<Vec<u8>> }`, premultiplied RGBA8 sRGB | `core/riode-core/src/scene/image.rs:10` | the *content* is the identity — there is nowhere to say "this box, new pixels" |
| A texture is cached by that `Arc`'s pointer: `let key = Arc::as_ptr(&image.data) as usize` | `engines/riode-engine-wgpu/src/image.rs:104` | a new frame is a **new key**: a new texture, a full CPU mip chain (`upload`, `:191`), and the previous key still resident until the LRU reaches it (64 textures, 32 MB, `:26,:28`) |
| A miss is a full upload with `mip_count` levels box-filtered on the CPU | `engines/riode-engine-wgpu/src/image.rs:191` | 30 fps × a 1080p frame = 30 textures and 30 mip chains a second |
| The scene command carries no UVs: `DrawImage { rect, image, tint, cut }` | `core/riode-core/src/scene/context.rs:89` | fine for video (a full frame is one quad); a note for anything that wants a sub-rect |
| The loop paces on the display interval: `pace()` turns `redraw_pending` into `request_redraw` + `ControlFlow::WaitUntil` | `core/riode-core/src/app/runner/slot.rs:207` | a 24 fps clip repaints at 60 Hz unless something says "not yet" |
| `AppExtension::on_update(engine) -> bool` is the per-frame hook; `on_idle` is the surface that keeps waking | `core/riode-core/src/app/extension.rs:49,67`, `app/runner/lifecycle.rs:124` | there *is* a place for a player to live, and it is an extension, not the tree |
| Damage is a capped rect list | `core/riode-core/src/render/hint.rs:31` | a video only repaints its own box, which is the reason this is affordable at all |
| No decoder, no audio output | no `gstreamer`/`ffmpeg` in the workspace; `riode-toolkit-media` is MPRIS *reporting* (`lib.rs`), `riode-toolkit-sound` reads PipeWire's volume graph (`head.rs`, `peaks.rs`) | both halves are new, and neither belongs in core |

## The four gaps, ordered by who owns them

1. **A mutable image identity — ours, and first.** A handle that names *a texture in the scene* rather
   than *bytes*: `SceneImage` (an opaque id) whose pixels are replaced in place. The renderer keeps one
   texture, one bind group and one sampler for the life of the handle, takes `queue.write_texture` on a
   dirty frame, and builds the mip chain **once** — or not at all when the quad is drawn at its own size,
   which for video it always is. The cache is keyed by the handle, not by a pointer, so a stream of
   frames cannot churn 64 slots.
   - It is the same primitive as **animated images**: a GIF is a handle with a frame list, a video is a
     handle with a decoder attached. Landing it once closes both rows' first half.
   - The contract to keep narrow: create, write, drop. No partial updates, no formats other than
     premultiplied RGBA8 at first, no dmabuf, no texture array.
   - Gate: a probe that writes 8 frames into one handle and asserts **one** upload per frame and **one**
     texture retained (`GpuMemoryReport::texture_objects` stays at 1), plus the frame drawn is the last
     one written.

2. **A decoder seam — a component's, not core's.** A trait, not a dependency: frames out with a
   presentation timestamp, an audio stream out beside them, seek/pause/rate in, errors reported. Core
   never learns a container format. `riode-media-gst` is the shipped implementation, and the argument is
   the one that decides it: **the target is Flatpak**, and `org.freedesktop.Platform` already carries the
   GStreamer runtime plus `org.freedesktop.Platform.codecs-extra` — so a decoder that would be a build
   dependency everywhere else is *the platform's own* here. `ffmpeg-next` is the alternative and it costs
   a bundled libav in the sandbox (and an LGPL question at link time).

3. **An audio output — the same crate.** Nothing in the tree plays a sound: `riode-toolkit-sound` is a
   PipeWire *monitor*. The backend owns it (GStreamer's `autoaudiosink`, or `cpal` if the seam is ever
   built without GStreamer). It stays out of core for the same reason as the decoder, and the video
   element stays usable muted on a machine with no sound server.

4. **A presentation clock — ours, small.** The player decides *when* a frame is due from the stream's own
   timestamps, and `on_update` answers `false` until then; `on_idle` holds the loop awake while a clip is
   playing so the sleep does not go unbounded. Policy, stated once: a late frame is dropped, never shown
   late; audio is the master clock when there is audio; a paused clip asks for nothing and the window
   idles like any other. Without this a 24 fps clip costs 60 repaints a second forever, which is also a
   battery defect, not only a waste.

## The DSL

The element is a **leaf**, like `<image>`: its output is pixels, not children. Playback is a handle,
because "play" is not a property of a box — the same split `<scroll>`/`ScrollHandle` uses.

```rust
view! {
    <video src="clip.mp4" fit="cover" w=640 h=360 />
}
```

```rust
let clip = use_video();
view! {
    <col gap=8>
        <video src="clip.mp4" handle={clip.clone()} w=640 h=360 autoplay loop muted />
        <row gap=8 items="center">
            <Button on:click={let c = clip.clone(); move |_| c.toggle()}>
                {move || if clip.playing().get() { "Pause" } else { "Play" }}
            </Button>
            <Slider value={clip.position()} on:input={move |p| clip.seek(p)} />
        </row>
    </col>
}
```

- Props on the tag: `src` (a path or a `VideoSource`, exactly as `<image>` takes `ImageSource`), `fit`
  (the image vocabulary — `ImageFit` already exists and is the right word), and nothing about playback.
- `use_video()` returns a `VideoHandle`: `play`, `pause`, `toggle`, `seek`, `rate`, plus `playing()`,
  `position()` and `duration()` as signals. It is inert (and reports why) on a machine whose backend
  refused the file.
- **Not props:** `controls`. A control bar is a component made of the row above, and putting it in the
  leaf would be the one place this DSL grows a widget vocabulary.
- **Not in scope:** subtitles (a `.vtt` parser plus a shaped overlay is a web-video idea; a caption is a
  `<text>` an app places), hardware decode via dmabuf, PiP, and capture.

## Phases

- [x] 🧭 **A mutable image identity (`SceneImage`)** — done 2026-12-22. `SceneImage` is an id, a
      generation and one frame slot behind an `Arc`; `write` replaces the frame whole (a buffer that does
      not match its dimensions is refused, and the previous frame stays), `frame()` is the snapshot a
      backend with no scene-image path draws, and `SceneCommand::DrawSceneImage` is the arm beside
      `DrawImage`. In the wgpu engine the texture, its bind group and its sampler are keyed by the
      handle id (`image/scene.rs`) and every later frame is one `write_texture` with **no mip chain** —
      the CPU box filter was a large part of the cost.
  - One thing the first pass got wrong and the probe caught: a frame must invalidate the **chunk**
    that draws it. A cached chunk replays finished ops, so a chunk that never missed drew frame zero
    forever; the handle's generation therefore enters `hash_commands`. What the miss saves is the
    expensive half — the texture and its bind group survive.
  - Gates: `engines/…/tests/scene_image_frames.rs` (8 frames, `texture_objects` stays at 1, the last
    frame is the one on screen, and a frame already uploaded costs 0) and `image/scene_tests.rs`
    (one texture across frames, a size change replaces it, an unwritten handle draws nothing). The
    counter that makes the second claim measurable is new: `RendererCounters::images_uploaded`.
  - Named: `SceneImage` was chosen over `ImageHandle` — it names what it is (a place in the scene, not
    bytes), and `ImageHandle` would suggest the bytes still travel with it.
  - **The DSL half closed 2026-12-22** with `ImageData`: `<image src=…>` takes a still *or* a live
    handle under one prop, the leaf draws a still as `DrawImage` (keyed by pixels, free to repeat) and
    a handle as `DrawSceneImage` (keyed by id, one texture for its life), and an unwritten handle no
    longer pins a zero size. `live_image_probe` reads the command *kind* back through the real engine,
    because a leaf that quietly snapshotted a handle would upload a texture every frame and look
    identical in a still.
  - The same primitive closed **animated images** (`missing-features.md`, High): a frame list decodes
    to `Animation`, `use_animation` owns a player, and the player is a `Ticker`, so `<image src={sticker} />`
    is the whole DSL surface. `animated_image_probe` proves the frame that reaches the screen, not the
    frame that reached the handle — the chunk that draws a handle only misses when the build dirties it,
    which is what the player's counter signal is for.

- [ ] 🧱 **A decoder seam and one backend** — a trait in a component crate (`riode-media`), the
      GStreamer implementation beside it (`riode-media-gst`), audio in the same seam.
  - Why: the codec is the platform's under Flatpak, and a trait is what keeps it out of core.
  - Where: two new crates under `crates/toolkit/`, no core dependency.
  - Gate: a probe that decodes a 2-second fixture from disk and counts frames, timestamps monotonic, and
    a seek landing inside one frame.
  - Needs: a decision on the crate boundary — one crate with a `gst` feature, or two crates. Two is the
    project's habit (a backend is its own crate: `riode-platform-wayland`).

- [ ] ⌛ **The presentation clock** — a drop-late policy, `on_update` answering from the stream's
      timestamps, `on_idle` holding the loop awake only while playing.
  - Why: without it every clip in every app is a 60 Hz idle repaint.
  - Where: the player extension in the video crate; the loop needs no change (`Pace` already exists).
  - Gate: a 24 fps fixture over a 60 Hz loop requests ~24 repaints a second; a paused clip requests none.

- [!] **Hardware decode (dmabuf import)** — deferred with the reason that matters: `write_texture` per
  frame is enough at 1080p30 and the dmabuf path is a second texture story (external memory, per-API
  extensions, a `wgpu` feature). The `SceneImage` contract above is written so it does not preclude one:
  a handle is *a texture the scene draws*, not *bytes the scene copied*.
- [!] **Subtitles, PiP, capture** — deferred: each is a feature with its own vocabulary, and a caption is
  already expressible.

## Open question for the owner

The `use_video()` hook versus a `bind-ref` handle. `ScrollHandle` is handed over with `handle={x.clone()}`
on each viewport that reads it, which is the pattern above; `bind_ref` exists too and is the other door.
One of the two is the house style for "a leaf that the app drives", and `<video>` should not be where the
answer is decided.
