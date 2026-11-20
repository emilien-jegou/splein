# Frame tracing

Set `RIODE_TRACE_FRAME=1` before starting an app to emit one correlated trace
across the engine and WGPU renderer. Events are written to stderr with the
stable prefix:

```text
riode-trace frame=<engine-frame-index> stage=<stage> ...
```

For example:

```sh
RIODE_TRACE_FRAME=1 cargo run -p scroll-demo 2>/tmp/riode-frame-trace.log
```

The trace follows the frame through `frame.begin`, `tick`, `input`, `react`,
`layout`, `post_layout`, `scroll.resolve`, `damage`, `compile`, `bounds`,
`frame.report`, `present.begin`, `raster.begin`, scroll-shift, per-chunk and
per-op raster events, and `present.end`. Virtualized lists emit `virtual.window` with the offset,
visible row range, current window, and requested window. Compilation emits
context decisions and chunk bounds; `owner` links those chunks to their node
identity, while the context event includes its keyed element label.
Ticker lifecycle events include `ticker.attach`, `ticker.sweep`, and
`ticker.sweep_drop`. They report the concrete ticker type, mount epoch, reload
owner generation/component, and whether a reload commit removed the ticker.
`virtual.tracker` reports tracker ticks, making it possible to compare
registration and sweep events with continued window tracking.

Use the same `frame=` value to follow one frame across stages. The trace is
intentionally detailed and can be large; leave it disabled during normal
operation.
