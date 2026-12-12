# Fonts shipped with the vocabulary

Two faces, both permissively licensed, both compiled into the binary by `include_bytes!`.

| File | Face | Licence | Why it is here |
| :--- | :--- | :--- | :--- |
| `inter-var.ttf` | Inter (variable) | SIL Open Font License 1.1 | The default UI face: `text::DEFAULT_FONT`, and the family a run uses until an app loads its own. |
| `noto-color-emoji.ttf` | Noto Color Emoji 2.051 | SIL Open Font License 1.1 | The colour face: the only thing in this repository that produces an RGBA glyph payload, so it is what makes the colour path testable. |

## Noto Color Emoji, and why a 10 MB file is committed

`noto-color-emoji.ttf` is a **CBDT/CBLC** face: its emoji are PNG pictures in bitmap strikes, not
outlines and not a `COLR` paint graph. That is the representation the engine did not have, and without
a face that produces it, the colour-glyph path could not be driven by a test at all — the honest note
in `command/text/fallback_tests.rs` used to be "no face here maps an emoji".

It is committed rather than fetched so that `cargo test` (and a clean clone) can run those probes
offline, exactly like the Inter face beside it.

**It is not in any fallback chain, and it is not the default family.** An app opts in twice: it
registers the bytes (`riode::text::load_font(riode::text::EMOJI_FONT)`) and names the family on the runs
that want emoji. The reason is cost, not capability — 10 MB inside the binary that references it — and
the second reason is that shaping does not fall back per cluster yet: an emoji inside a Latin run stays
`.notdef` however many faces are registered, so a mixed sentence needs a split run
(`roadmap/architecture-text.md` Phase 4).

Source: `googlefonts/noto-emoji`, version 2.051. The upstream `LICENSE` is the SIL Open Font License
1.1, which permits bundling and redistribution; the copyright notice is `Copyright 2013 Google Inc.`
and travels with the font's own `name` table.
