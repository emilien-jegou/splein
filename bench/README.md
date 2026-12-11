# Benchmark workloads

Target-specific benchmark applications and workload controls live here, not
under `examples/`. Keep ordinary examples free of recorder dependencies and
benchmark environment switches.

Each workload package is a workspace member and owns the minimal UI/data
preparation it measures. Do not copy an example wholesale: expose only the
content and state transitions needed for the measurement. Put workload scenarios,
capture profiles, and reports beside their target (for example
`bench/scroll_demo/defs.ron`); `bench/benchmark.ron` imports those definitions
and holds suite-wide policies. The target package and runnable binary are
resolved from Cargo metadata, not duplicated in a target registry.
Generic recording, persistence, and analysis stay in `crates/bench/riode-bench`.

Scroll workload windows request a fixed size and disable user resizing. A
dedicated resize-ramp scenario is the intentional exception. Recorded surface
geometry is still authoritative because a compositor can override client hints.

The intended controlled runner uses a dedicated Weston session without QEMU.
Prefer Weston directly on the benchmark machine for measurements; a nested
Weston under Hyprland is useful for development and fixed-window experiments,
but adds a parent compositor. Pin the Weston version, output mode/scale, GPU
renderer, and driver on the cloud runner, and verify that WGPU did not fall
back to llvmpipe before accepting a run.

On Hyprland, keep the benchmark window floating and disable rounding so the
compositor does not tile/resize it. The memory benchmark window title starts
with `Forcefloat` for this rule:

```lua
hl.window_rule({ match = { title = "^Forcefloat.*" }, float = true, rounding = 0 })
```

Current workload in `scroll_demo/`:

- deterministic virtual-list frame and scrolling scenarios;
- non-virtual `ScrollView` size scaling;
- a viewport resize ramp from 640×480 to 1280×960.

`startup/` also provides steady-state process-memory scenarios: an empty page,
16px and 32px lorem ipsum pages, and a page mixing 12px, 16px, 24px, and 32px
text in the same view. Each uses 120 warmup frames, 600 sampled frames, and
five repetitions. The recorder reports per-run RSS baseline, mean, peak, and
end values; compare these summaries with:

```sh
cargo run -p riode-bench -- run startup.scenario.memory_empty
cargo run -p riode-bench -- run startup.scenario.memory_lorem_16
cargo run -p riode-bench -- run startup.scenario.memory_lorem_32
cargo run -p riode-bench -- run startup.scenario.memory_lorem_mixed
cargo run -p riode-bench -- show startup
```

Run a named scenario and inspect it through the shared report projection:

```sh
cargo run -p riode-bench -- scenarios
cargo run -p riode-bench -- run scroll.scenario.resize_ramp
cargo run -p riode-bench -- show scroll.report.resize_ramp
```

`record` remains an alias for `run` for compatibility. The default catalog
scenarios use three repetitions; the resize workload takes about 30 seconds of
sample time plus startup and warmup. Compositor behavior may constrain or
coalesce requested intermediate sizes, so inspect the recorded backend facts
before comparing runs.
