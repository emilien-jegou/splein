# draw — the canvas tester

A Freeform-shaped board on the engine as it stands today. It exists to be the surface the canvas work
is judged on: the zoom percentage, the grid, the picker and the shapes all read one `Camera` value, so
when `<plane>` lands this file is the thing that gets shorter, not a rewrite.

```
direnv exec . cargo run -p draw
```

## What is interactive

| Where | What |
| :-- | :-- |
| the board | drag to pan, wheel to zoom at the cursor, shift+wheel to pan |
| a shape | click to select (ring plus four handles), drag to move it in world units |
| empty board | click to deselect |
| the sidebar toggle | collapses the rail; the board takes the width back |
| the centre pill | four tools; the second one toggles the shape picker |
| the picker | a category, or a shape to place it at the middle of the board |
| the zoom bar | `−`, `+` and fit-to-content, at a 1.25 ratio anchored on the viewport centre |

## What it is *not* yet

- **No text tool, no pen, no grouping, no undo.** The four tools in the pill set a held state; only
  the shape tool has a card behind it.
- **The picker's search does not filter.** Filtering would hide half of what the grid can draw, which
  is the opposite of what a tester is for.
- **Only `Basic` has a catalogue.** The other twelve categories are placeable labels.
- **The camera is threaded by hand.** `Camera` is the real `foundation::Camera` (f64 origin, `f32`
  zoom, `zoom_at` taking the camera it replaces so wheel notches compose), but the tree has no
  `<plane>` yet, so the board writes `transform={camera.map(projection)}` itself and derives the dot
  grid and the selection ring from the camera in child segments.
- **Nothing is virtualised.** Every shape is mounted, and the dot grid rebuilds when the camera moves.
  Both are the numbers `roadmap/canvas.md`'s window item exists to fix — a board of five shapes does
  not need a window, and one of five thousand will.

## Where the pieces are

| File | Responsibility |
| :-- | :-- |
| `view.rs` | the window card and every signal the demo owns |
| `toolbar.rs` | traffic lights, the board's name, the centred tool pill, share |
| `sidebar.rs` | the boards rail |
| `board.rs` | the projected world: grid, shapes, pan/zoom input, selection ring |
| `controls.rs` | the zoom bar, fit-to-content, the corner cluster |
| `picker.rs` | the floating shape card: search field, categories, grid |
| `shapes.rs` | the fifteen-mark catalogue, in the picker and on the board |
| `icons.rs` | one 24-unit path per mark, drawn by one glyph leaf |
| `chrome.rs` | the palette, the icon button, the pill, the card shadow |
