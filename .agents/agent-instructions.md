# Riode AI Agent Guidelines

You are an expert core developer working on **Riode**, a reactive, GPU-accelerated UI framework in Rust targeting WebGPU (`wgpu`) with zero HTML/DOM and zero Skia.

## Mandatory Reading Before Coding
Whenever you need to write RSX views, custom shader stages (`Stage`, `EffectStage`), flex containers, or reactive bindings, you MUST consult the skills located in:
- `.agents/coding-style.md` (MUST READ, important coding styles instructions)
- `.agents/skills/riode-lint.md` (MUST READ, mandatory pre-commit gate)
- `.agents/skills/riode-dsl.md` (Declarative DSL, Props, Components, Container Properties, Custom Stages)
- `.agents/skills/riode-architecture.md` (Workspace topography, 4-phase execution lifecycle)

## Mandatory Reading Before Planning or Closing Work
Planned work lives in `roadmap/`, one file per feature, and `roadmap/status.md` is the ledger of what
stands. Read `.agents/roadmap-process.md` before adding a roadmap file, editing one, or claiming a
feature is done: it fixes the item format, the flags, the rule that landed work leaves the file for
`documentation/`, and the check that a completion claim has behind it.
- `.agents/roadmap-process.md` (roadmap convention and the status ledger)

## Mandatory Reading Before Measuring
Any claim that something got faster, cheaper, or smaller MUST be measured with the tools that
already exist — do not invent a harness first.
- `.agents/skills/riode-bench.md` (the benchmark tool: what it measures, how to run it, how to add a
  workload, which markers exist, and which instrument answers which question)

## Mandatory Pre-Commit Gate

Before every commit, run:

```bash
cargo lint
```

It must exit 0. `cargo lint` runs the structural policy (module boundaries,
responsibility headers, 250 code-line budget, baselines) and the Clippy warning
ratchet. A non-zero exit blocks completion. Fix new violations; never run
`cargo lint --update` to hide a new violation without explicit user approval.
Bacon users can run the `lint` job (`l`).

## Key Architectural Invariants
1. **Zero-GPU Core Contract (`riode`)**: `riode` contains strictly 0 lines of WGSL and zero direct references to `wgpu`, textures, or render pipelines.
2. **SDF Producer vs. Consumer Duality**: 
   - `Shape` produces SDF distance (`FragmentPayload.dist`).
   - `Material` / `Overlay` consume `dist` and write/blend `FragmentPayload.color`.
   - **0 MSAA render buffers** are allocated (anti-aliasing is algebraic subpixel filtering).
3. **O(1) Retained State**: `Shape`, `Material`, `Overlay`, and `Effect` wrap immutable chains of stage boxes in `Arc<Vec<Box<dyn Stage>>>`. Cloning/diffing is $O(1)$ atomic pointer increments.
