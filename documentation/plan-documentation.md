# plan-documentation.md — closing the gap between the site and the design

Scope: `documentation/` only. Every item below is a defect against the Paper
design file or an obvious functional gap in it. Ordered by user impact.

## 1. Search (currently a dead pill)

The design shows a search pill (`Search` + `Ctrl K` keycap) with no behavior.
The site needs it working:

- `Ctrl K` / `Cmd K` focuses the search input (keyboard-initiated: opening the
  field itself gets **no animation** — 100+ times/day tier).
- Typing filters all sidebar topics (title + blurb) and opens a results
  dropdown under the pill.
- Results: 14px rows, design palette, active row gets `#EBEAE60F`, keyboard
  navigation (up/down/enter/escape), click navigates via Next `<Link>`.
- Dropdown animation (occasional tier, purpose: spatial consistency):
  `opacity 0 → 1`, `scale 0.97 → 1`, `transform-origin` top center,
  150ms `--ease-out`. Reduced motion: opacity only.
- Empty query → dropdown closes. No results → single muted "No results" row.
- Selection resets input on navigation.

## 2. Collapsible groups (chevron does nothing usable today)

- Chevron rotates (`-rotate-90` collapsed → `0` open, 150ms `--ease-out`).
- Group body collapses: the accordion exception — animate
  `grid-template-rows: 1fr → 0fr` on a wrapper + `overflow: hidden`, plus
  `opacity`. Height animation is sanctioned here; transforms cannot express
  "collapse to measured height".
- Collapse state is not animated with keyframes (rapidly retargetable) —
  grid-rows transition retargets cleanly on interrupt.
- Reduced motion: content swaps instantly, chevron still rotates (color/rotate
  is comprehension, kept gentle).

## 3. Missing borders (design fidelity)

- Content card: `[box-shadow:#333335_0px_0px_0px_1px_inset]` on every page's
  main card (home, libs, docs) — verify present on all three shells.
- Sidebar footer: `border-t border-t-[#28282A]` — present; keep.
- Search dropdown + results hover rows: `#333335` inset keycap treatment.

## 4. Border swap on scroll (Paper behavior)

The topbar row is translucent (`#101011D1` + `backdrop-blur`). When content
scrolls under it, a bottom edge must appear; when at the top, no border.

- Implementation: `IntersectionObserver` on a 1px sentinel placed right after
  the topbar; scrolled = sentinel out of view.
- Swap animated 150ms `--ease` on `border-color` and `background-color` only
  (comprehension feedback, near-imperceptible tier).
- This is the Apple "scroll edge effect, not hard divider" rule: the border
  exists only where content actually overlaps the chrome.
- Reduced motion: swap instant (border-color transitions are comprehension —
  keep, but they're already gentle; drop nothing).

## 5. Icons

- All icons render from the local inline set (`app/components/icons.tsx`,
  stroke multiplier `1.4` on base `1.5`, `currentColor`).
- Verify each usage site actually mounts an icon: search pill, group headers,
  chevrons, breadcrumb, topbar keycap, prev/next arrows.
- Add the design's missing external-link affordance on the sidebar footer
  "Site source" row (arrow-out icon, `#57575A`, `ml-auto`).

## 6. Hover states

Rows the design leaves hoverable (`rounded-lg` hit areas):

- Sidebar group headers, topic rows, footer rows → `bg-[#EBEAE60F]`,
  `background-color` 100ms `ease` (tens-per-day tier: near-imperceptible).
- Topbar keycap + wordmark pill → same treatment.
- Breadcrumb row → text brightens `#878684 → #B3B2AF`.
- All hover motion gated: `@media (hover: hover) and (pointer: fine)` where it
  involves any movement; color-only hovers may stay ungated.
- `transition-property` named explicitly (never `all`).

## 7. Animation tokens (prerequisite for everything above)

In `globals.css`:

```css
--ease-out: cubic-bezier(0.23, 1, 0.32, 1);
--ease-in-out: cubic-bezier(0.77, 0, 0.175, 1);
--ease-drawer: cubic-bezier(0.32, 0.72, 0, 1);
```

Durations: hovers 100–150ms, dropdown 150–200ms, group collapse 150–200ms.
Nothing over 300ms. `prefers-reduced-motion` variants ship with each item.
Tool: plain CSS transitions — no motion library needed for any item here.

## Non-goals

- No command-palette overlay (the inline filter is the design's shape).
- No page-transition animations (navigation is keyboard-adjacent and frequent).
- No screenshots/visual verification — repo rule; the user checks pixels.

## Order of work

1. tokens (§7) → 2. icons audit (§5) → 3. collapse (§2) → 4. search (§1) →
5. scroll border swap (§4) → 6. hovers (§6) → 7. borders check (§3) →
8. build + verify output HTML.
