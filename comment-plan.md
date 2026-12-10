# Documentation comments

## p1

- [ ] 🧭 **Select article text or code and start an anchored comment** — Add a selection toolbar positioned at the selection's top-right edge with a clear Comment action. It must work across prose and rendered code without replacing the selected text, stealing the selection before activation, or breaking code copy/select behavior; keyboard users need an equivalent action and Escape dismissal.
  - Why: readers need to attach a note to the precise passage they are discussing, wherever that passage appears in the documentation.
  - Where: `documentation/src/components/AppShell.tsx`, dedicated comments UI and selection-anchor modules under `documentation/src/components/` and `documentation/lib/`, plus rendered article and code surfaces.
  - Gate: browser-level tests cover prose and code selection, toolbar placement, keyboard activation, and creating an anchor without mutating article text.

- [ ] 🧱 **Persist comment threads in IndexedDB and preserve them when anchors fail** — Define a versioned store for comment id, Markdown body, timestamps, page URL, exact selected quote, prefix/suffix context, and a stable structural locator. Save drafts as the user types with debouncing and a visible saved/saving/error state; keep non-empty drafts on navigation or storage failure. Reattach by exact quote plus context, then structural locator, and retain an unresolved comment in the list when its passage has moved or disappeared rather than deleting or hiding it.
  - Why: local comments must survive reloads and content edits, and anchor failure must never become data loss.
  - Where: new comments persistence and anchor modules under `documentation/lib/`, with focused tests and package dependencies only if browser APIs cannot provide the required behavior.
  - Gate: tests cover reload persistence, autosave, schema upgrade, duplicate quote disambiguation, moved/deleted text, storage errors, and an orphan remaining editable and visible.

- [ ] 🧭 **Render anchored highlights and reopen their comment accessibly** — Decorate matched text in prose and code without changing source content or introducing invalid nested interactive markup. Make each highlight keyboard reachable and expose its comment through an accessible label; activating it opens the thread. If overlapping anchors cannot be represented safely, keep all threads in the panel and define deterministic highlight behavior rather than dropping a comment.
  - Why: readers need a visible, discoverable connection between a passage and its saved discussion.
  - Where: article text rendering/rehype integration and `documentation/src/components/CodeBlock.tsx` or its code-panel renderer, coordinated with the anchor matcher.
  - Gate: DOM-level tests verify quote matching and activation for prose and syntax-highlighted code, including repeated and overlapping quotes; the developer verifies highlight appearance and focus affordances.

- [ ] 🧭 **Provide a persistent comments gadget and cross-page comments panel** — Show a compact fixed bottom-right comments button only when comments exist, with a subtle surface, a 24px icon target, and a separate count badge. Activating it opens a right-side overlay listing comments across documentation routes, including orphans; each item shows its page and quote, can be edited in Markdown, and navigates to its page and best available anchor. Include loading/error states, close and Escape behavior, focus management, and responsive sizing that does not obscure the article.
  - Why: comments must remain findable after leaving their page, including when their original location no longer resolves.
  - Where: a comments provider/panel mounted from `documentation/src/components/AppShell.tsx`, shared IndexedDB repository, and existing shadcn/Fluid Functionalism conventions under `documentation/components/ui/`.
  - Gate: tests cover cross-route listing and navigation, orphan navigation fallback, count updates, dialog keyboard/focus behavior, and narrow viewport layout; the developer verifies visual hierarchy and placement.

- [ ] 🧭 **Render comment bodies as safe Markdown and document the local-only contract** — Support standard Markdown in comment display while keeping the editor a plain textarea, safely rendering user-authored content without executable HTML. State that comments are stored in this browser only, are not synchronized or backed up, and provide a deliberate delete action with confirmation where recovery is unavailable.
  - Why: Markdown enables expressive notes, while transparent storage scope and safe rendering prevent misleading or unsafe behavior.
  - Where: comments editor/renderer and user-facing documentation in `documentation/`.
  - Gate: tests cover common Markdown, raw HTML/script input, deletion, and the stated local-only persistence behavior.

## p2

- [ ] 🧭 **Make comment selection and editing comfortable on touch and assistive technology** — Define touch selection behavior where browser selection handles conflict with the toolbar, announce saved state and comment count changes, provide labels and focus return for every control, and ensure the panel remains operable at zoom and reduced-motion settings.
  - Why: selection and floating controls must not make comments exclusive to pointer or sighted users.
  - Where: comments selection, toolbar, editor, gadget, panel, and documentation styles.
  - Gate: interaction tests cover keyboard-only authoring and focus return; the developer checks touch, zoom, reduced motion, and screen-reader announcements.
