# video.md — what a clip still owes now that it plays

The picture landed 2026-12-22 and left this file: `SceneImage` writes a frame in place, `ImageSource`
premultiplies a decoder's straight alpha in one place, `riode-media` holds the decoder contract
(`Decoder`, `Poll`, `install_decoder`) with no media library in it, `riode-media-gst` is the shipped
backend, `use_video` is the player with the drop-late clock, and `<video src={player} />` draws it
through the image leaf. The sound followed: `autoaudiosink` beside the `appsink`, the sink's position
is `Decoder::clock()` and therefore the master the playhead is presented against, `Sound` on the
handle for gain and mute, and one graph per intake — `playbin` for a file, because it builds a branch
only for streams the container has, and a hand-wired graph for a container in memory, because
`playbin`'s `source` property is read-only. The decisions that still constrain the rest:

- **The player is a `Ticker`, not an extension.** `advance(dt)` shows the frame whose timestamp is due,
  holds an early one, drops a late one, and answers `is_active` from cells only — so a paused clip
  leaves `has_active_motion` false and the loop idles. An audio clock changed *what* `advance` compares
  against, not how the pump works: `dt` counts only when no sound is flowing.
- **`src={player}` is one texture for the life of the handle.** A backend that snapshotted frames
  would upload one texture per frame and look identical in a still; the probe reads the drawn command
  kind, not the handle's bytes.
- **The seam is `poll`, and it never blocks.** Whatever produces frames next — a sink thread, a
  subprocess, a hardware decoder — answers the same six questions, and the three audio ones
  (`set_playing`, `set_sound`, `clock`) all default to "no sink of my own", so a backend that has no
  sound is a backend that did not implement them.

## p2

- [ ] 🧭 **Rate control (`rate()`)** — a speed that changes the sound as well as the picture. `playbin`
  has a `rate` property and GStreamer resamples the audio to match, so the work is upstream of the
  clock: at a rate other than 1 the sink's position advances at the clip's pace already, but the
  player's fallback clock (`base + elapsed`) does not, so a *muted* clip at 2x would play at 1x.
  - Why: it was deferred "until audio exists", on the argument that a rate which does not change the
    audio clock is a picture running ahead of its own sound. Sound exists, so the argument is now a
    design question rather than a blocker.
  - Where: `Decoder` (a `rate` door, defaulting to nothing), `crates/engines/riode-media-gst/src/thread.rs`
    (the property on the pipeline), `crates/core/riode-media/src/playback.rs` (scaling the fallback
    clock by the same rate).
  - Gate: a clip at 2x reports a position that advances twice as fast as wall time, with sound present
    *and* muted, and a clip at 1x is unchanged.

## Deferred

- [!] **Hardware decode (dmabuf import)** — deferred: `write_texture` per frame is enough at 1080p30,
  and the dmabuf path is a second texture story (external memory, per-API extensions, a `wgpu`
  feature). A `SceneImage` is *a texture the scene draws*, not *bytes it copied*, so nothing here
  precludes one.
- [!] **Subtitles, PiP, capture** — deferred: each is a feature with its own vocabulary, and a caption
  is already expressible as a `<text>` the app places.
- [!] **Sound for a container in memory** — deferred: `playbin` will not take a source element
  (`source` is read-only), and a hand-wired graph with an audio branch stalls preroll on a clip that
  has no sound, because a sink with no stream on it never prerolls. Reopening needs pad-added linking:
  build the audio branch only when `decodebin` announces an audio pad, which is playbin's own trick.
