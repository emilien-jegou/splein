# media-sandbox.md — confining the codec, and what the packaging already buys

A codec is the largest hostile-input parser an application ships: GStreamer's plugin set has a
continuous CVE stream, and every one of them is reachable from *a file the user opened*. So the
question is not whether to contain the decoder, it is what the cheapest honest containment is.

**Reviewed 2026-12-22, by reading the tree and the packaging target — not measured.** Nothing below
was timed, profiled or attacked; the numbers a decision would need (frame-copy cost across a process
boundary, the actual syscall set a decoder needs) are the first item's job.

## What is true today

- `riode-media-gst` decodes **in process**. A codec bug is a bug in the UI process: it can read the
  window's pixels, the clipboard mirror, anything the app holds in memory, and it can reach every
  file and socket the app holds open.
- The packaging target is **Flatpak**, and that already buys a great deal: the app runs under
  bubblewrap with its own filesystem view, a filtered set of sockets and devices, and seccomp. A
  codec exploit inside it gains the *app's* sandbox, not the user's session. That is the difference
  between a Flatpak and a `.deb`, and it costs no code.
- What Flatpak does **not** buy: `org.freedesktop.Platform.codecs-extra` runs in the same process as
  everything else. Containment at the app boundary still leaves the decoder reading the app's memory
  and using the permissions the app was granted — including, for a video player, `home:ro` and the
  file it legitimately opened.

## The three candidate answers

| Option | Contains what | Cost | Verdict |
| :--- | :--- | :--- | :--- |
| **Flatpak only** | the codec escapes into a confined app rather than a user session | none — it is the packaging | **the floor, not the answer.** Already true; keep it and say so rather than double-paying |
| **A decoder subprocess + `rustix` for landlock/seccomp** | the codec cannot read the UI process's memory, and cannot open the network or the home directory | a second binary, a frame channel, and ~50 lines of policy | **the answer.** The only option that contains an exploit at all |
| **Nono** (5.3k LoC, active) | the same, at a higher level of abstraction | a third-party crate *inside the trust boundary* | deferred — see below |

`rustix` is the right layer rather than Nono for one reason: the policy this needs is tiny and
specific (no network, read exactly the one file, write nowhere, no `exec` after start), it is stable,
and it is already an indirect dependency of the tree. A general policy engine buys flexibility this
does not want, and adds supply-chain surface to the one component being hardened. Nono is worth
re-reading if the policy ever grows past a page.

## The shape the first item takes

The seam is already the right one: `Decoder::poll` hands back a frame and never blocks, so *where the
bytes come from* is invisible to the player. A subprocess is therefore a second implementation of the
same trait — `riode-media-gst` keeps the in-process one, and a child-process backend is a sibling.

One number decides whether it is affordable: a 1080p RGBA frame is 8 MB, and 30 fps is 240 MB/s. A
pipe cannot carry that; a shared mapping can. So the child allocates a `memfd` per ring slot, hands
the descriptor over once with `SCM_RIGHTS`, and writes frames into it — no copy on the parent's side,
which is why this is a viable design and a `read()`-based one is not.

What stays in the parent: the playhead, the `SceneImage`, the ticker — everything in `playback.rs`.
What moves out: the pipeline, the caps, the decode. A child that dies takes the clip with it and
nothing else.

## p1

- [ ] 🔒 **The codec runs in its own process** — a decoder child (a small binary beside the app, or
  the same binary re-executed with a flag), frames over a `memfd` ring with the descriptor passed
  once by `SCM_RIGHTS`, control over a socketpair (`seek`, `close`, `flush`).
  - Why: this is the only measure that contains a codec CVE. Flatpak confines the app, not the codec,
    and the codec is the part that parses hostile bytes.
  - Where: a new backend beside `crates/engines/riode-media-gst` (`riode-media-child`, say) and its
    small binary; `crates/core/riode-media/src/decoder.rs` needs no change — that is the point.
  - Gate: a probe kills the child mid-playback and the box keeps its last frame and reports `error()`;
    a `strace -f` of the parent shows the decoder opening the file and the parent never doing so.
  - Needs: the frame-channel measurement first — bytes copied and microseconds per frame at 1080p,
    parent and child on one machine. If the `memfd` ring is not enough at 4K, this is where the
    dmabuf story (deferred in `video.md`) comes back.

- [ ] 🔒 **The child starts confined: landlock for files, seccomp for syscalls** — via `rustix`, in the
  child, before the pipeline is built: `landlock` grants read on the one path it was handed and
  nothing else, `seccomp` allows the syscall set a decoder needs and denies the rest, and no socket
  family but the parent's.
  - Why: a subprocess with the app's full permissions is worse than no subprocess — it moves the
    problem and adds an IPC surface.
  - Where: the child's `main`, before `GstDecoder::open`; the allow-list is a table with a comment per
    entry, because a decoder that suddenly cannot `mmap` is a black screen.
  - Gate: the child cannot `open("/etc/passwd")`, cannot `socket(AF_INET)`, and a clip still plays —
    three probes, and the third is the one that keeps the policy honest.

## Deferred

- [!] **Nono as the policy layer** — deferred: the policy is a page of `landlock` plus a syscall
  table, and a young third-party crate inside the trust boundary is the one place to be conservative.
  Reopen if the policy outgrows a page or the child needs a set of capabilities this cannot express.
- [!] **Seccomp for the parent process** — deferred: the UI process needs the GPU, the display, the
  session bus and the clipboard, so its allow-list is the whole application's capability surface. That
  is a packaging decision (Flatpak's), not a per-app one, and duplicating it here would rot.
