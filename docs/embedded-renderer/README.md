# Embedded renderer: design record and implementation plan

> **AI RESEARCH — NOT REFERENCE.** Written by an AI agent on 2026-11-25 from
> reading the code plus a long design discussion with the maintainer. The memory
> numbers were modelled, then partially measured on one machine (see
> [measurement.md](measurement.md)); treat them as directional, not as a
> baseline. The code references are real but drift. Re-check both before acting.
> The decisions in [`decisions.md`](decisions.md) are the ones intended to bind;
> everything else is reasoning that led there.

## What this directory is

The record of a decision that spans the whole toolkit: **should a riode UI own
a renderer, run inside someone else's, or submit to a remote one?** The short
answer is "run standalone, or run hosted in a separate process, with a
transport-agnostic runtime contract between the UI and the renderer at all
times" — but the value is in the *why* and in the order of work, not the
slogan.

Read in this order:

| File | Contains |
|---|---|
| [problem.md](problem.md) | The memory question, what is actually per-process, and why RSS misleads |
| [options.md](options.md) | The four candidate execution models and the first-principles cost model |
| [analysis.md](analysis.md) | Where each model wins, corrections to the tempting-but-wrong arguments, and the sandbox comparison |
| [security.md](security.md) | Trust tiers, why embedded has no isolation, WASM's real limits, OS confinement, and the shared renderer's authorization and quota model |
| [estimates.md](estimates.md) | The memory model and illustrative numbers, with confidence levels |
| [decisions.md](decisions.md) | The decisions this project adopts, with the reasoning that binds them |
| [plan.md](plan.md) | Phased implementation, gates, and the measurements that collapse uncertainty |
| [measurement.md](measurement.md) | What phase 1 can measure today, what it cannot, and the answers on GPU bytes and shared-process launch cost |
| [contract.md](contract.md) | The runtime boundary as it exists today, and what it must become |

## The shortest possible summary

1. **Standalone** (app owns its renderer) and **Hosted** (app registers with an
   external renderer over async IPC) are the two shipping modes. Same scene and
   resource contract for both.
2. **Embedded native** and **embedded WASM** are *latent implementations* of the
   same contract, not deployment modes. Neither is built now. Embedded native is
   the low-memory/low-latency end of the spectrum; embedded WASM buys guest
   containment and a language-neutral ABI, but it is not a process boundary:
   third-party code runs as a confined hosted client, with WASM only as optional
   depth (see [security.md](security.md)).
3. **The compositor is not a host.** Shell components load into a dedicated,
   restartable shell host so a widget fault cannot take the session down.
4. **`memfd` is an optimization behind a benchmark gate**, never a dependency of
   the scene representation. Transport is replaceable; representation is not.
5. **Process containment is not security, and in-process WASM is not either.**
   Embedded native runs with the host's ambient authority; embedded WASM
   isolates the guest but not the host. Third-party code is not embedded at all:
   it runs as a confined hosted client process (namespaces, seccomp, Landlock,
   cgroups), like any untrusted app, with WASM inside as optional depth. The
   shared renderer enforces per-client authorization and quotas. See
   [security.md](security.md).
6. **Measure before committing past phase 3.** `R` is measured on one machine and
   transaction sizes are still unknown; together they decide where the effort
   goes.
