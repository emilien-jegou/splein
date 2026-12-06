# hardening.md — the boundary: bytes and fields that arrive from outside the process

> `[ ]` open · `[!]` deferred · `[?]` unverified — see `.agents/roadmap-process.md`

The highest-priority effort in the tree. Every item here is a place where data from the network,
DBus/IPC, a file, a subprocess or the environment crosses into the process, and the rule is the same
every time: treat it as untrusted, bound what it can cost, and fail gracefully at the seam.

**Re-verified against the tree (2026-12-06).** Three findings are already repaired in code — the PAM
retry cap, the `consumed` response-mode argument, the caller-chosen PAM directory — and only one of
those three was gated, so they survive here as a gate, a type, and an assertion that proves nothing.
Every `Where:` below is the line as it stands now; the earlier citations had drifted by up to twenty
lines, and two described code that no longer exists. **No item closes without a regression gate.**

This feature is four files: `hardening-lifecycle.md` (who owns the thread, the collector and the pump)
and `hardening-state.md` (state machines and numbers that must not lie) hold the in-process half, and
`lint-guidelines.md` holds the general shapes a rule refuses — no package names in them. No critical
is open: the store pair closed 2026-12-06 (one queue, one drain report) and the wire pair on
2026-12-09 (`header.rs` and `body.rs` — a header that cannot hold a CRLF, and a body that has no `Ok`
arm to fall into when its framing is incomplete).

## The rule every repair follows

`never-crash.md`'s preference order is this file's too, applied to untrusted input and resources:
**make the bad state unrepresentable** first, then make the old spelling a *compile error*, then
degrade at the boundary — and only then guard. A gated `if` deep in a tree is the last resort, not
the fix: it is one more place that must stay right, and it is the shape that let these findings
exist. So an item below names a type, a plumbing change, or a **deleted second source of truth**.
Where a check remains at the boundary it is a backstop for a caller that built the value some other
way, and the item says which caller that is.

Four repairs are classes rather than instances, and they are worth more than the rest of the list
put together:

| Class | The one addition | What it makes unwritable |
| :-- | :-- | :-- |
| a duration or a spring parameter can be NaN | `riode_grammar::Finite` — a newtype whose only doors are `TryFrom<&str>` and `new(f32) -> Option`, held by every timed, eased, spring and axis value | `stagger`, `ease`, `timed`, `spring`, and every grammar written after them |
| an untrusted peer sets the size of our memory | `common::bounded` — the *type that reads*, so `BufRead::lines()` and `read_to_string` stop appearing in a daemon crate's signatures | the five bounded-read items here and in `hardening-lifecycle.md` |
| a thread or a connection per command | `common::executor` — the only door to `thread::spawn` outside a test | the three spawn-per-command items, plus `network`'s three unwritten ones |
| a resource with no owner | `common::Subscription` — `Drop` releases, so no call site can forget | the eight lifecycle items, plus the twelve hooks that drop their `PumpId` today |

`riode-lint` is the enforcement half, and it is one table row each: once a class is closed, the rule
that refuses the old spelling is what stops the next instance. `no-thread-spawn` in the toolkit
daemons, `unbounded-line-read` outside `common::bounded`, `raw-float-parse` outside
`riode-grammar::text`. A defect that comes back is a missing rule, not a missing review — the rules
themselves, with their sites and their fixtures, are `roadmap/lint-guidelines.md`.

## The path

The findings are not that many fixes. They are about a dozen defects spelled in several places, so
the order carries more of the work than the effort does.

| Primitive | Home | File | Closes |
| :-- | :-- | :-- | :-- |
| `bounded` — `ReadLimits`, `read_capped_line`, `read_capped_to_string`, `push_capped` | `riode-toolkit-common` | here | 5 dimensions: bytes per record, records retained, bytes per file |
| `Subscription` — a guard owning a `PumpId` and a `Cancel`, released on last drop | `riode-toolkit-common` | lifecycle | 8 |
| executor — hoist `net`'s `Pool` into `common`, add an `executor_of(&Runtime)` slot | `riode-toolkit-common` | lifecycle | 3 |
| checked arithmetic — a non-wrapping `Counter`, saturating `Instant`/`i64`/`i128` | `riode-toolkit-common` | state | 4 |
| one single-flight state owned by the cache entry | `riode-toolkit-query` | state | 4 |

Three more type-level additions are the repair of a specific item rather than a primitive:
`riode-toolkit-net`'s remaining parse-only wire types (`Authority`, `RequestTarget`, `HttpDate` —
`HeaderName`, `HeaderValue` and `Framing` landed with the criticals), `riode-grammar`'s `Finite`, and
the PAM `Prompt` token a reply must consume.

Four constraints decide the commit boundaries:

- **`Limits` stays the client's, not the transport's.** The closed wire rewrite left it a parameter
  of `Transport::exchange` rather than a field of each backend: `HttpClient` is the one place a limit
  is configured, and a copy on the transport would be the second source of truth this file exists to
  delete. `body::decode` takes the cap as an argument, so no backend can apply its own.
- **The two polkit doors land together.** "The authority hears a cookie only after a real PAM
  success" is defended from two independent directions today; closing one leaves the other.
- **`Entry`/`Slot` is one surgery** (`hardening-state.md`): the collision-safe key, the entry-owned
  flight, the gate subscription and the read-only handle are one struct.
- **Two prerequisites live in `audit-defensive.md`**: D5 (`ApplyTicket`, one run-ownership token)
  for the mutation reset and the shared flight, D6 (one queue owner) for the two store criticals.
  Land them there first, or move them here.

Rough waves: all four criticals landed (store 2026-12-06, wire 2026-12-09); the rest of this file's
items, one boundary per commit; then `hardening-lifecycle.md`, primitives first and then the eight
`Gone`/removal paths; then `hardening-state.md`, the largest set and the only one that never touches
an external interface.

## High — the wire: untrusted bytes and fields

- [ ] 🧱 **One bounded reader, as a type.** Three fragments exist and none is reusable: `net`'s private `read_capped` (TCP-specific), `net`'s `Limits` (three fields, crate-local), `io`'s private `push_capped` (count only). `common::bounded` is where they collapse: `ReadLimits { max_record, max_total, max_records }`, and readers that *produce* the value — `read_capped_line`, `read_capped_to_string`, `push_capped`. Not a predicate called after the fact: nothing outside this module may hold a `String` that came from a peer, and the `riode-lint` row on `BufRead::lines()` is what makes that stick.
  - Where: `crates/toolkit/riode-toolkit-common/src/` (new `bounded.rs`), consumers `net/src/transport.rs:139`, `io/src/socket/mod.rs:25`
  - Gate: `tests/plumbing.rs::a_record_over_the_limit_is_cut_and_reported`

- [ ] 🔒 **Routing input is a parsed type, not a `String`.** The `rsplit_once(':')` fallback stores arbitrary authority text as the host; `user:pass@host` and `host:8080abc` are caught incidentally by the bracket check, but `user@host`, `host#frag` and any control byte are not, and `resolve` re-enters `parse` on a server-supplied `Location`. `Authority` and `RequestTarget` become parse-only types that the transport takes, so a `String` that reached `Url` without going through the grammar cannot reach a socket; `#`, `@`, `?`, whitespace and CTL have no representation in the authority.
  - Where: `crates/toolkit/riode-toolkit-net/src/url.rs:34-45,54-64,107`
  - Gate: `tests/client.rs::an_authority_with_user_info_is_rejected`, `an_authority_with_a_fragment_is_rejected`, `an_authority_with_a_control_byte_is_rejected`

- [ ] 🐛 **A `Retry-After` date cannot name an impossible day, because a date is a type.** `parse_http_date` checks a month token and parses `day`/`hour`/`minute`/`second` with no bounds, `days_from_civil` always succeeds, and trailing fields are ignored — so a malformed header imposes an arbitrary delay. `HttpDate` with `TryFrom<&str>` owns the whole IMF-fixdate grammar (field bounds, a round-trip against the month, exhausted fields) and is the only thing `Retry-After` can hold; the inverse renderer that the tests already have moves next to it.
  - Where: `crates/toolkit/riode-toolkit-net/src/middleware.rs:110-126,143`
  - Gate: `middleware_tests.rs::an_impossible_day_of_month_is_rejected`, `a_clock_field_out_of_range_is_rejected`, `a_trailing_field_is_rejected`

- [ ] 🔒 **A socket cannot read an oversized record, because the reader is the boundary.** Both readers use `BufRead::lines()`; `MAX_RECEIVED_LINES` bounds how many records are kept, never how big one is, so a newline-free stream forces unbounded allocation in a handler thread. The socket's reader becomes `bounded`'s record reader, so the handler is handed `Record` values and has no `String` to grow; a peer that overruns is closed, and the `unbounded-line-read` lint row keeps the next reader from bypassing it.
  - Where: `crates/toolkit/riode-toolkit-io/src/socket/server.rs:169`, `socket/mod.rs:153`, and the same read in `crates/toolkit/riode-toolkit-auth/src/greetd.rs:77` (found by `unbounded-read` once it existed — the review had missed it)
  - Gate: `tests/sockets.rs::an_oversized_record_is_dropped_and_the_peer_closed`

- [ ] 🔒 **Child-process output cannot accumulate without limit, because the pipe is a bounded feed.** The readers use unbounded `lines()`, and pumping pushes into a `Signal<Vec<String>>` that is never capped — one unterminated record or a chatty child grows both the bridge and the retained state. The same record reader on the pipes, and one bounded `Vec` type (from `bounded::push_capped`) as the *type of the signal*, so the history cannot be uncapped by construction.
  - Where: `crates/toolkit/riode-toolkit-io/src/process.rs:77,158`
  - Gate: `tests/process.rs::an_unterminated_record_is_bounded`, `stdout_history_is_capped`

- [ ] 🔒 **A file read cannot materialise an unbounded file, because the read goes through the bounded path.** `FileView::read` and the config watcher `read_to_string` the entire caller-selected file and queue the whole text; neither checks metadata, and a burst of edits queues superseded copies until the host pumps. `read_capped_to_string` (metadata pre-check, then `take(max + 1)`) is the only door, and the watcher records the mtime it last *emitted* so a second tick replaces rather than appends.
  - Where: `crates/toolkit/riode-toolkit-io/src/file_view.rs:64`, `config.rs:75,153`
  - Gate: `tests/files.rs::an_oversized_file_reports_an_error_not_memory`, `a_superseded_config_edit_queues_once`

- [ ] 🔒 **A notification model cannot grow without a bound, because both collections are the same bounded type.** `incoming` is capped at 128; `tracked` is appended per fresh id and only emptied by a client-initiated close, so a local peer retains strings, actions and arbitrary hints forever. Both become the one bounded collection from `bounded`, so the second cannot be forgotten, and the payload fields are truncated at the wire decoder rather than at each accessor.
  - Where: `crates/toolkit/riode-toolkit-notifications/src/server.rs:77,84-86`, `daemon.rs:88-98`
  - Gate: `server.rs::tracked_is_bounded_and_evicts_oldest`, `daemon.rs::an_oversized_payload_is_truncated`

- [ ] 🔒 **A menu tree cannot exhaust the stack, because the recursion is required to carry a budget.** `parse_layout` descends every child array with no depth or node limit, copies each node into a new tree, and the result is recursed again by `find`/`visible_items` during rendering. A `Budget { depth, nodes, properties, string }` is a `&mut` parameter of the descent, so no recursive call exists without accounting, and the walkers take the same shape — a peer picks the *content*, never the cost.
  - Where: `crates/toolkit/riode-toolkit-tray/src/menu_wire.rs:7-14,61`, `menu.rs:260-265`
  - Gate: `tests/menu.rs::a_layout_deeper_than_the_limit_is_rejected`, `a_layout_wider_than_the_node_limit_is_rejected`

- [ ] 🔒 **A trash entry cannot name a path outside the trash, because the caller never holds one.** `restore` takes `original_path` and `file_name` off a public, `Deserialize`-able struct and renames from the trash root to that path — a forged or deserialised entry traverses, or restores to any absolute path it likes, then deletes the matching record. An opaque `TrashId` issued by `list()`/`trash()`, a `restore(&TrashId)` that re-reads its own `.trashinfo` for the target, private fields, and a rewritten entry whose `file_name` must be one normal component.
  - Where: `crates/toolkit/riode-toolkit-xdg/src/trash.rs:15-22,104,114`
  - Gate: `trash_tests.rs::restore_rejects_a_traversing_file_name`, `restore_refuses_a_relative_original_path`

- [ ] 🔒 **A PAM module cannot make the helper allocate what it asks for, because the reply block is one owned type.** The `calloc` multiplication is already safe (`calloc` fails rather than overflows, and `NULL` becomes `PAM_CONV_ERR`), but `msg_count` itself has no ceiling and the walk is bounded only by what the module claims. One `Replies` value owning count *and* memory, with a `MAX_PAM_MESSAGES` ceiling checked at construction, so the arithmetic and the bound exist once rather than in the callback.
  - Where: `crates/toolkit/riode-toolkit-auth/src/pam_child.rs:208,214,219`
  - Gate: `pam_child.rs::a_refused_message_count_is_not_allocated` (a pure `accepts(count)` predicate — the callback needs libpam-owned pointers)

- [ ] 🔒 **A PAM frame cannot be unbounded, because both ends speak through one codec.** `read_event` is `read_line` into an unbounded `String`, so a broken helper grows the shell-side pump buffer; `write_event` writes whatever it serialised, and does it with an `expect` that is also a standing no-panic violation. A `Frames<S>` codec holding `MAX_FRAME`, with `read`/`write` as its only operations, and the `expect` gone with the raw call — the parent and the helper both already funnel through these two functions, so the cap applies symmetrically with no call-site change.
  - Where: `crates/toolkit/riode-toolkit-auth/src/wire.rs:51,64,55`
  - Gate: `wire.rs::an_oversize_frame_is_a_protocol_error`, `a_frame_at_the_limit_round_trips`

- [ ] 🔒 **A compressed picture cannot be decoded into a gigabyte, because the decode is reached only through a checked header.** `fetch_image_with` passes `Limits::default()` and hands the whole body to `load_from_memory`, which decodes at header dimensions before `into_rgba8` allocates four bytes per pixel — a few-KB PNG at 40000² is 6.4 GB. `ImageLimits { transfer, max_pixels, max_dimension }` is a parameter of the fetch, the dimensions are read from the header first, and the `DynamicImage` is produced only after they pass, so there is no `load_from_memory(bytes)` call site left; `Cancel::never()` becomes the caller's token.
  - Where: `crates/core/riode-image-assets/src/remote.rs:36,49-51`
  - Gate: `remote_tests.rs::a_body_over_the_byte_cap_is_refused`, `a_picture_over_the_pixel_cap_is_refused_before_decoding`

- [ ] 🔒 **A view cannot forge an authority answer, because the transitions are not public.** `on_pam_message`, `on_pam_result` and `on_authority_events` are `pub`, so `use_polkit(..).flow().on_pam_result(PamResult::Success)` succeeds with no PAM behind it. All three have zero external callers: `pub(crate)`, with the public surface left at `submit`/`cancel`/`select_identity`. The cookie path then has exactly one producer — the flow's own success transition — and `AuthoritySink` replaces the bare `Sender` in any remaining position so it cannot be re-plumbed.
  - Where: `crates/toolkit/riode-toolkit-polkit/src/flow.rs:219,252,265`
  - Gate: `flow_tests.rs::the_authority_heard_a_cookie_only_after_pam_success` (visibility is the compile-time half; `flow_tests.rs:115` pins the one legitimate emission)

- [ ] 🔒 **A caller cannot answer an authority challenge directly, because the helper is not reachable.** `authentication_response` takes an arbitrary cookie and subject, sends `AuthenticationAgentResponse2`, and is re-exported from the crate root — so any dependent crate answers a challenge without the flow's success gate. `pub(crate)` and the `pub use` deleted; the compile error is the guarantee, and the instrumentation that is missing on this external call comes with it.
  - Where: `crates/toolkit/riode-toolkit-polkit/src/agent.rs:132`, `lib.rs:7,121`
  - Gate: `agent.rs::an_authority_response_names_only_a_flow_verified_cookie`

- [ ] 🐛 **An unsolicited PAM reply cannot be written, because answering consumes the prompt it answers.** `respond(&str)` dropped the `consumed` argument and no-ops unless a prompt is awaited — the defect is gone, but the guard is a `Signal<bool>` read at the top of the call, which is exactly the shape that can drift. `respond` takes the outstanding prompt *by value* (a `Prompt` token produced when a message arrives and consumed by the reply), so there is no call to make when nothing asked, and the gate becomes the type. The test is still owed either way.
  - Where: `crates/toolkit/riode-toolkit-auth/src/pam.rs:154-157,186-190`, `polkit/src/flow.rs:309-312`
  - Gate: `pam.rs::an_unsolicited_response_never_reaches_the_child` (stub script, no pump past the message, then assert the next reply is the one that lands)

- [ ] 🧱 **A PAM conversation names an installed stack, not a directory.** No public entry point takes a directory any more (`spawn_child` is `pub(super)`), so the critical finding is closed — but the prescribed shape is a closed set, and a `&str` is still threaded `spawn_child` → argv → `Service.config_dir`. `enum PamStack { Polkit }` with `service()`/`dir()`, taken by `start`, so an arbitrary path has no spelling; fix the rustdoc at `auth/src/lib.rs:27`, which still documents the removed parameter.
  - Where: `crates/toolkit/riode-toolkit-auth/src/pam.rs:16,98`, `pam_fork.rs:59,76`, `lib.rs:27`
  - Gate: `pam.rs::a_conversation_names_an_installed_stack`

- [ ] 🐛 **The retry cap's sibling test asserts nothing.** The cap itself landed and `failures_stop_restarting_the_session_at_the_cap` really pins it — but the neighbouring test's proof that a failed password restarts the session is `assert!(flow.pam.active().get() || true)`, true unconditionally, so the restart half would pass with the restart deleted. A gate that cannot fail is worse than no gate: it is the review evidence for a fix that is not there.
  - Where: `crates/toolkit/riode-toolkit-polkit/src/flow_tests.rs:84`
  - Gate: `flow_tests.rs::a_failure_restarts_a_real_session` — assert activity without the `||`, plus `the_cap_is_not_reachable_after_a_begin`
