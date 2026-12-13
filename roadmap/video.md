# video.md — what a clip still owes now that the picture works

The picture landed 2026-12-22 and left this file: `SceneImage` writes a frame in place, `ImageSource`
premultiplies a decoder's straight alpha in one place, `riode-media` holds the decoder contract
(`Decoder`, `Poll`, `install_decoder`) with no media library in it, `riode-media-gst` is the shipped
backend, `use_video` is the player with the drop-late clock, and `<video src={player} />` draws it
through the image leaf. What is left is sound, and the decisions the picture half made for it:

- **The player is a `Ticker`, not an extension.** `advance(dt)` shows the frame whose timestamp is due,
  holds an early one, drops a late one, and answers `is_active` from cells only — so a paused clip
  leaves `has_active_motion` false and the loop idles. An audio clock changes *what* `advance` compares
  against, not how the pump works.
- **`src={player}` is one texture for the life of the handle.** A backend that snapshotted frames
  would upload one texture per frame and look identical in a still; the probe reads the drawn command
  kind, not the handle's bytes.
- **The seam is `poll`, and it never blocks.** Whatever produces frames next — a sink thread, a
  subprocess, a hardware decoder — answers the same five questions.

## p1

- [ ] 🧱 **An audio output, and the audio clock as the master** — nothing in the tree plays a sound,
  so a clip is silent. The backend owns the sink (`autoaudiosink`, in the same pipeline beside the
  `appsink` that carries video frames), and once there is one, the playhead must follow the audio
  clock: video is presented against the sink's running time, and drift is corrected by dropping or
  holding a frame, which is what `advance` already knows how to do.
  - Why: a silent player is not a player, and a video clock with an audio track beside it drifts
    audibly within a minute on any machine that is not idle.
  - Where: `crates/engines/riode-media-gst/src/pipeline.rs` (the sink, and a clock query),
    `crates/core/riode-media/src/playback.rs` (`advance` reading a supplied clock rather than `dt`).
  - Gate: a fixture with a tone plays, `position()` tracks the sink's time within a frame, and muting
    the sink falls back to the frame clock with no seek.
  - Needs: a decision on the seam — a `clock()` method on `Decoder`, or the player asking for a
    `Duration` per tick. The first is one method; the second keeps the trait smaller and matches how
    `advance` already reads `dt`.

## Deferred

- [!] **Hardware decode (dmabuf import)** — deferred: `write_texture` per frame is enough at 1080p30,
  and the dmabuf path is a second texture story (external memory, per-API extensions, a `wgpu`
  feature). A `SceneImage` is *a texture the scene draws*, not *bytes it copied*, so nothing here
  precludes one.
- [!] **Subtitles, PiP, capture** — deferred: each is a feature with its own vocabulary, and a caption
  is already expressible as a `<text>` the app places.
- [!] **Rate control (`rate()`)** — deferred until audio exists: a rate that does not change the
  audio clock is a picture that runs ahead of its own sound.
