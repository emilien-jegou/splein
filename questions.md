# Questions for the Docs (300)

**Ground rules:** I assume nothing about the API. Every question is "is there X, and how do I do it?", asked as a React/web developer who doesn't care how it works internally. The five target apps are a spreadsheet, a calculator, a Wayland dock, a Figma-style canvas and a file browser.

**Review additions:** Ten new questions are recorded after each reviewed page, with their origin and priority, as requested. They are kept in page-order sections at the absolute end of this file.

## 1. Getting started & mental model (1-15)
1. [x] - What is this library for, in one sentence, and what is it explicitly not for? — `documentation/dist/docs/overview/index.html`: a Rust UI framework with a native engine; it does not use a browser, DOM or stylesheet/cascade model.
2. [x] - Who is the intended user: app developers, tool builders, game developers? — `documentation/dist/docs/why-riode/index.html` positions riode as a native UI framework for applications and tools (its concrete target is a Figma-like editor); it does not pitch the framework as a game engine.
3. [x] - How would you describe it to a React developer: what's the closest web equivalent? — `documentation/dist/docs/overview/index.html` compares `view!`, function components, `use_signal`, and per-box attributes to JSX, components, `useState`, and CSS.
4. [x] - What does the smallest possible "hello world" look like, and does it run as written? — `documentation/dist/docs/setup/index.html` builds a runnable window in `main.rs` and a view in the library crate, then gives `cargo run`.
5. [ ] - Where do I find a list of everything the library can do on one page? (?!) The docs have a categorized index, but no complete feature inventory.
6. [x] - Do the docs have a glossary, so I know what words like "element", "view", "node" or "widget" mean here? (?!) There’s no glossary for the framework’s core terms. — now answered: the new Glossary page — element, mount, placement, run, and the words on state, frame and shell
7. [x] - What are the main concepts I must learn before building anything real? — `documentation/dist/docs/overview/index.html` introduces the component, `view!`, signal, typed props, and box attributes, then gives a recommended reading order through setup, primitives, state, control flow, styling, and lifecycle.
8. [x] - Is there a guided tutorial that builds a complete small app? — `documentation/dist/docs/setup/index.html` walks through the binary/library split and builds a runnable counter app; `documentation/dist/docs/overview/index.html` points readers through the introductory sequence.
9. [ ] - Do the docs say what's stable, experimental or planned? (?!) Roadmap files exist, but the docs don’t label API stability.
10. [ ] - How often do breaking changes happen, and is there a migration guide? (?!) No release cadence or migration guide is documented.
11. [ ] - Are there example apps in the repo, and which are closest to my five target apps? (?!) Example apps exist, but there’s no guide matching them to your target apps.
12. [x] - Is there a place to search the docs, and does it work? (?!) The docs don’t document a search feature. — now answered: the sidebar filter focuses with `/`, and the TopBar search button opens the command palette (`CommandPalette.tsx`); `00Setup` says so
13. [ ] - Is the library maintained by one person or a team, and how do I get help? (?!) The docs don’t identify the maintainer team or a support channel.
14. [x] - Which things from React (components, props, hooks, JSX, context) have an equivalent, and which don't? — `documentation/dist/docs/overview/index.html` maps JSX to `view!`, components to `#[component]` functions, state to signals, and props to typed arguments; it says the component runs once per mount rather than on every render.
15. [x] - Which things from CSS (flexbox, classes, variables, media queries) have an equivalent, and which don't? — `documentation/dist/docs/overview/index.html` says styles are attributes on boxes with no stylesheet, cascade, inheritance or class names; layout specifics are deferred to later pages.

## 2. Setup & running (16-25)
16. [ ] - What do I need to install before I can run the first example? (?!) Cargo is covered, but the setup guide doesn’t list all system prerequisites.
17. [x] - Which operating systems and display servers does it run on? — `documentation/dist/docs/framework-comparison/index.html` lists native targets as Wayland, Windows, macOS, iOS, and Android, and says there is no web/WASM target; it names Wayland but does not enumerate other display servers.
18. [x] - How do I create a new project: template, CLI, or manual? — `documentation/dist/docs/setup/index.html` documents a manual two-crate package layout with `Cargo.toml`, `src/main.rs`, `src/lib.rs`, and `src/view.rs`; no template or project-generation CLI is described.
19. [x] - How do I run my app during development, and how fast is the rebuild cycle? — `documentation/dist/docs/setup/index.html` says to run `cargo run`; `documentation/dist/docs/hot-reload/index.html` says edits to the example crate use an incremental Cargo build, while dependency changes can require a full build, without promising specific timings.
20. [x] - Is there live reload or hot reload? — `documentation/dist/docs/setup/index.html`: `App::config().hot_reload(true)` watches and rebuilds the UI library, swapping it into the running process while preserving state.
21. [x] - How do I produce a release build I can give to someone else? (?!) The docs mention disabling hot reload for shipping, but don’t give a release-build command. — now answered: `documentation/.../78Shipping.mdx` gives the release build and a worked Flatpak manifest (`packaging/flatpak/`)
22. [ ] - How big is the resulting binary or install? (?!) No shipped binary or install-size guidance is provided.
23. [ ] - Does the build work offline and in CI? (?!) The docs don’t describe offline builds or CI setup.
24. [x] - Which editor features (autocomplete, formatting, error highlighting) work for UI code? (?!) Editor and language-server support aren’t documented. — now answered: 01ViewMacro §In the editor — riode-lsp completes tags, attributes and values; Helix/VS Code wiring named
25. [x] - What are the most common setup errors, and are they documented? — `documentation/dist/docs/setup/index.html` documents two likely gotchas: main/binary configuration changes need a restart, and new view modules need a `pub mod` declaration in `lib.rs`.

## 3. Describing the UI: API shape (26-50)
26. [x] - How do I describe what's on screen: markup-like syntax, function calls, or something else? — `documentation/dist/docs/view-macro/index.html`: `view!` provides tag/attribute/child syntax and lowers to typed builder calls at compile time.
27. [x] - Is there more than one way to describe UI, and are they equally capable? — `documentation/dist/docs/view-macro/index.html` says `view!` lowers to generated builder calls; the tags and builders use the same underlying element API.
28. [x] - How do I nest things inside other things? — `documentation/dist/docs/view-macro/index.html` nests tags and places child elements or text between the opening and closing tags.
29. [x] - How do I write a conditional ("show this only if...")? — `documentation/dist/docs/control-flow/index.html`: use Rust `if`/`else` between children; `match` handles several alternatives.
30. [x] - How do I render a list from an array, and what is the equivalent of React's `key`? — `documentation/dist/docs/control-flow/index.html`: use `for ... in ... key={...}`; keys preserve row identity/state across reorder, and `_` opts into positional identity.
31. [x] - How do I render nothing, or a placeholder? — `documentation/dist/docs/control-flow/index.html` uses an `if` branch with no matching child to render nothing, and shows an `else if` placeholder branch.
32. [x] - How do I attach a click handler or other event to something? — `documentation/dist/docs/view-macro/index.html` shows `on:click={move |_| ...}`; handler return type controls bubbling vs. stopping propagation.
33. [x] - How do I set text, numbers and booleans as properties? — `documentation/dist/docs/view-macro/index.html` lists bare Rust values (numbers, strings, bools, paths, calls, arrays, tuples, closures) as prop values; braces are required for blocks and struct literals.
34. [x] - How do I set many properties at once, similar to spreading props in React? — `documentation/dist/docs/components/index.html` shows `{.. props}` to spread a typed `GroupPositionProps` bundle onto a component’s root.
35. [x] - How do I give something an id or name so I can find it later? — `documentation/dist/docs/focus/index.html` uses `use_control("save")` as a focusable stop’s identity; its `name` prop is only a diagnostic label, not a lookup key.
36. [x] - Can I reference a specific on-screen thing directly, like a React ref? — `documentation/dist/docs/lifecycle/index.html` shows `use_ref()` bound with `ref={...}`; `documentation/dist/docs/element-ref/index.html` documents the current `ElementRef` API.
37. [x] - How do I call a function on a specific on-screen thing (focus, scroll to, measure)? — `documentation/dist/docs/element-ref/index.html` documents geometry reads; `documentation/dist/docs/focus/index.html` shows `control.focus(&input)`, and `documentation/dist/docs/scroll/index.html` documents scroll-handle methods.
38. [x] - How do I insert raw custom drawing into the UI? — `documentation/dist/docs/paint-model/index.html` explains implementing a leaf `Primitive` with its own `measure` and `paint`; for vector paths, see `documentation/dist/docs/vector-graphic/index.html`.
39. [x] - Are there fragments or wrappers that add no visual output? (?) There’s no fragment tag; use child runs/tuples or an empty branch to group content without adding a visible box. — now answered: 01ViewMacro — no fragment tag; tuples, several runs, or a paintless `<g>`
40. [x] - How do I split a big UI description across files? — `documentation/dist/docs/setup/index.html` separates the binary, library entry point, and view into `main.rs`, `lib.rs`, and `view.rs`.
41. [x] - What do error messages look like when I write something invalid? — `documentation/dist/docs/view-macro/index.html` describes compile-time diagnostics that name invalid props, unsupported syntax, and the required replacement spelling.
42. [x] - Can mistakes in UI structure be caught before running the app? — `documentation/dist/docs/view-macro/index.html` reports unknown props and unsupported UI syntax at compile time.
43. [x] - Is the API verbose or terse compared to JSX, and is there a style guide? — `documentation/dist/docs/view-macro/index.html` compares the tag/child syntax to JSX and establishes bare prop-value and brace conventions.
44. [x] - Are names consistent across the API, such as `on_click` versus `onClick`, or `width` versus `w`? — `documentation/dist/docs/view-macro/index.html` says names follow their vocabulary, event members are kebab-case (`on:pointer-down`), and snake-case event names are refused.
45. [x] - How do I write comments or leave notes inside a UI description? (?) `view!` accepts ordinary Rust comments. — now answered: 01ViewMacro — ordinary Rust comments between children
46. [x] - Can I generate UI from data at runtime, such as from a JSON file? — `documentation/dist/docs/control-flow/index.html` uses `for` to create a child for each item in a collection.
47. [x] - Can I build UI dynamically, such as picking a component type at runtime? — `documentation/dist/docs/control-flow/index.html` uses `match` branches as a switch over components and explains that only the selected branch mounts.
48. [ ] - What happens if I return the wrong type or an empty value somewhere? (?!) Wrong types produce compile errors and empty children are supported, but the docs don’t define every empty-value case.
49. [x] - Is there a cheat sheet of every attribute available on built-in pieces? — `documentation/dist/docs/primitives/index.html` introduces the six built-in tags, but points to Attribute reference for the complete attribute vocabulary.
50. [ ] - Where do the docs list the full reference, and is it generated from the real code? (?) The prop reference is an MDX-maintained page, not generated from the API.

## 4. Components & composition (51-70)
51. [x] - How do I make a reusable piece of UI? — `documentation/dist/docs/components/index.html` shows `#[component]` Rust functions returning `impl IntoElement`.
52. [x] - How do I give it inputs, the equivalent of props? — `documentation/dist/docs/components/index.html` uses typed function arguments; `Prop<T>` is the reactive argument shape.
53. [x] - Are inputs checked for type and for required versus optional? — `documentation/dist/docs/components/index.html` uses typed Rust arguments and explains optional props with `Option<T>`/`Prop<Option<T>>`; ordinary arguments are required unless given a default.
54. [x] - How do I give inputs default values? — `documentation/dist/docs/components/index.html` shows `#[prop(default = …)]` on a component argument.
55. [x] - How do I pass children into a reusable piece, and can I pass several named slots? (?!) A component can accept `children`, but multiple named slots aren’t supported/documented. — now answered: 38Components — no slot syntax, stated: one `children`, a `Children` argument per region
56. [x] - How do I pass a callback up from a child to a parent? — `documentation/dist/docs/components/index.html` shows a typed `Rc<dyn Fn(&str)>` callback passed as a component argument (`on_input`).
57. [x] - How do I share data deep in the tree without passing it through every level? — `documentation/dist/docs/context/index.html` uses a typed `Ctx<T>`, `Provider`, and marker resolved in a prop; nearest provider wins.
58. [x] - Can a reusable piece have its own private state? — `documentation/dist/docs/control-flow/index.html` says branch children mount/unmount with their branch, so component signals are fresh when remounted; see also its keyed-list link for preserving row identity.
59. [x] - What runs when something appears, and what runs when it disappears? — `documentation/dist/docs/lifecycle/index.html`: component body runs once at mount; signals, timers and effects are destroyed/cancelled at unmount, with effect cleanup invoked.
60. [x] - Can I run code after the first display, similar to `useEffect`? — `documentation/dist/docs/lifecycle/index.html` documents `use_effect` and `use_effect_post_layout`; the former returns teardown, the latter runs every frame after layout.
61. [x] - Is there a rule about where state can be created, like the Rules of Hooks? — `documentation/dist/docs/lifecycle/index.html`: `use_*` calls must run on every mount in the same order, unconditionally.
62. [x] - Can I make a reusable piece generic over data types? (?!) The macro accepts generic functions, but the docs don’t establish how to call generic components in `view!`. — now answered: 38Components §A generic component — generics work in the body; no call-site turbofish, use a wrapper fn
63. [ ] - Can a reusable piece expose methods to its parent? (?!) Refs expose specific axes and events, not arbitrary component methods.
64. [x] - How do I style a reusable piece from the outside? — `documentation/dist/docs/components/index.html` shows forwarding placement, flow, and paint-marker prop bundles onto a component’s root, so callers can style it through declared props.
65. [ ] - What built-in components exist, and where is the full list? (?!) Tags and fields are listed on separate pages; there’s no single complete catalog.
66. [ ] - Are built-in components customizable, or do I rebuild them for a custom look? (?) Built-in fields expose appearance props; you can customize those or compose your own replacement.
67. [ ] - Is there a convention for publishing and sharing component libraries? (?!) The code shows a prelude pattern, but no broader publishing or discovery convention.
68. [ ] - How do I organize a large app with dozens of components? (?!) No large-app component organization guide is provided.
69. [x] - Is there any equivalent of error boundaries? — `documentation/dist/docs/panic-boundaries/index.html` says the engine catches panics at component, handler, frame, and task boundaries and continues the app; no wrapper component is needed.
70. [x] - How do I conditionally swap an entire screen, such as routing? — `documentation/dist/docs/routing/index.html` models routes as a Rust enum and matches on `router.location_value()` to select screens.

## 5. State & updates (71-95)
71. [x] - What is the basic way to hold a piece of changing data? — `documentation/dist/docs/overview/index.html`: create a signal with `use_signal(0)`.
72. [x] - When I change data, how does the screen know to update? — `documentation/dist/docs/overview/index.html`: view reads subscribe the corresponding node, and signal writes mark that node dirty for the next frame.
73. [x] - Is the screen update automatic, or do I have to request it? — `documentation/dist/docs/overview/index.html`: writing a signal marks the subscribed view node dirty; no explicit redraw request is shown.
74. [x] - Does the whole UI re-run on every change, or only the affected parts? — `documentation/dist/docs/overview/index.html`: components run once per mount; a signal write rewrites the node that read it, not the whole component/tree.
75. [x] - How do I derive one value from another, the equivalent of `useMemo`? — `documentation/dist/docs/state/index.html`: use `.map()` for one signal and `.combine()` for two; dependencies are tracked from reads, with no dependency array.
76. [x] - How do I run a side effect when data changes? — `documentation/dist/docs/signals/index.html`: `use_effect` reruns on mount and whenever a signal it read changes; its returned closure is teardown.
77. [x] - How do I clean up after a side effect? — `documentation/dist/docs/lifecycle/index.html`: return a cleanup closure from `use_effect`; it runs when the component unmounts.
78. [x] - Can I share state between distant parts of the app? — `documentation/dist/docs/state/index.html`: `Signal<T>` is `Copy` and can be passed to children/components and captured by handlers; its cell lives until its creating component unmounts.
79. [ ] - Is there a global store pattern, and is it recommended? (?!) The code offers subtree context and persisted values, but does not recommend a global-state pattern.
80. [ ] - How do I handle state for a big structure, like a spreadsheet with a million cells? (?!) No large-document state strategy is provided.
81. [ ] - Do I update one field of a big object, or replace the whole thing? (?!) Both are possible, but the code gives no guidance on which to choose.
82. [x] - Can data change from a background task and still update the UI? — `documentation/dist/docs/data/index.html` runs fetchers off the UI thread and exposes their results as reactive query state.
83. [x] - Are multiple changes batched into one screen update? — `documentation/dist/docs/signals/index.html` documents `batch(&runtime, || ...)`; subscribers flush at the outer batch end. It batches notifications, not transactional writes.
84. [x] - Can I see an intermediate, inconsistent state on screen? — `documentation/dist/docs/signals/index.html` says subscribers flush at the end of an outer `batch`, so a UI can observe correlated writes together; the writes themselves are immediate and are not transactional or rolled back on failure.
85. [x] - How do I read the current value inside an event handler without stale values? — `documentation/dist/docs/state/index.html`: call `.get()` in a handler for a current snapshot; `.get()` in the component body is only a mount-time snapshot.
86. [ ] - How do I avoid infinite update loops? (?!) The runtime stops effects that keep triggering, but does not give a recipe for avoiding the loop.
87. [ ] - How do I implement undo and redo? (?!) Undo/redo is available for editable text, not general app state.
88. [x] - How do I save and restore app state to disk? — `documentation/dist/docs/data/index.html` introduces `use_stored(key, default)`; `documentation/dist/docs/libs-store/index.html` distinguishes persistent, session, and cache scopes and describes versioned records with migrations.
89. [ ] - How do I handle a form with many fields and validation? (?!) The built-in fields report edits but provide no form or validation API.
90. [x] - Is there any concept of "controlled versus uncontrolled" inputs? — `documentation/dist/docs/components/index.html` says `Input`/`TextArea` take initial text, then the editable run owns subsequent edits and reports them through `on_input`; it does not describe a controlled-value prop.
91. [x] - How do I debug why something re-rendered or didn't? — `documentation/dist/docs/performance/index.html` explains that components do not re-run on signal writes; only registered signal reads invalidate, so inspect which reads a value.
92. [ ] - How do I measure the performance cost of updates? (?) `riode-bench` provides a `ReactiveUpdate` metric and custom action timing.
93. [ ] - What are the recommended patterns for a calculator's current-entry and history state? (?!) No calculator example or state pattern is included.
94. [ ] - What are the recommended patterns for a document with thousands of objects, such as a design canvas? (?!) Virtual scrolling is available, but no large-canvas object strategy is provided.
95. [ ] - How do I model selection (single, multiple, range) in my own state? (?!) The code has text/sibling selection APIs, but no general app-state selection model.

## 6. Layout (96-130)
96. [x] - How is layout decided: is it like flexbox, grid, block flow, or something else? — `documentation/dist/docs/group/index.html` describes `row`/`col` as flex-like box layouts and documents wrapping-grid props.
97. [x] - If it resembles flexbox, which properties are supported and which are missing? — `documentation/dist/docs/group/index.html` lists `gap`, `justify`, `items`, `place`, `cols`, `content`, and `flow-wrap`; it says `view!` has no `grow=` prop and the builder has `.grow()`/`.shrink()`.
98. [x] - How do I center something horizontally and vertically? — `documentation/dist/docs/alignment/index.html` shows `place="center"` on a row for one child, or `justify="center" items="center"` for both axes.
99. [x] - How do I make an element fill the remaining space? — `documentation/dist/docs/alignment/index.html` uses `w="fill"` to claim free space; `h="fill"` is the corresponding height value.
100. [x] - How do I put things in a row, in a column, or let them wrap? — `documentation/dist/docs/group/index.html`: use `<row>` or `<col>`; their `cols`, `content`, and `flow-wrap` props describe wrapping.
101. [x] - How do I add spacing between children: gap, margin, padding? — `documentation/dist/docs/group/index.html` documents `gap`/`gap-x`/`gap-y` on `col`/`row`; `documentation/dist/docs/margin-padding/index.html` covers margin/padding.
102. [x] - Does the box model include border and padding in the size, like `border-box`? (?) Padding contributes to measured size; stroke is an inset paint and does not grow the box. — now answered: 02Group §Spacing — padding is inside the size; stroke paints inset; one box model
103. [x] - Which units exist (pixels, percentages, fractions, content-based, viewport-based)? — `documentation/dist/docs/group/index.html` lists numeric pixels, `fill`/`fit`/`fold`, percentages, and viewport units for sizing; `documentation/dist/docs/margin-padding/index.html` says margin/padding use logical pixels only.
104. [x] - How do I set minimum and maximum sizes? — `documentation/dist/docs/styling/index.html`: `min_w`/`max_w` and corresponding height forms set floors and ceilings.
105. [x] - How do I make something size itself to its content? — `documentation/dist/docs/group/index.html` says boxes fit content by default and lists `"fit"` as a size value.
106. [x] - How do I make two siblings share space equally or proportionally? — `documentation/dist/docs/group/index.html` says `"fill"` claims free space and builder methods `.grow(2.0)`/`.shrink(0.0)` set weights.
107. [x] - How do I align items to start, end, center, stretch, or baseline? — `documentation/dist/docs/alignment/index.html` documents `justify` (`start`, `center`, `end`, `between`, `around`, `evenly`) and `items` (`start`, `center`, `end`, `stretch`); baseline is not listed.
108. [x] - How do I position something absolutely, and relative to what? — `documentation/dist/docs/anchors/index.html`: `absolute` anchors to the direct parent’s content box; `fixed` anchors to the window surface.
109. [x] - Are there fixed and sticky positions? — `documentation/dist/docs/anchors/index.html` documents `position="fixed"`; sticky is described on the scrolling page.
110. [x] - How do I overlay one element on top of another? — `documentation/dist/docs/overlay/index.html`: set `layer="overlay"` to paint above siblings without reflowing them.
111. [x] - How do I control which element draws on top (z-index)? — `documentation/dist/docs/overlay/index.html` has base/overlay layers; `z` orders siblings within one layer, not globally.
112. [x] - How do I clip content that overflows? — `documentation/dist/docs/primitives/index.html`: `scroll` clips its viewport; axis `"none"` clips without scrolling.
113. [x] - How do I make a region scroll in one or both directions? — `documentation/dist/docs/primitives/index.html` shows `scroll axis="y"` and `axis="both"`; `x` and `none` are also described.
114. [x] - How do I do a true two-dimensional grid layout with rows and columns? — `documentation/dist/docs/auto-grid/index.html` provides `row cols=...` for equal-width cells wrapping into rows, but explicitly has no per-cell span or two-dimensional placement.
115. [x] - How do I keep a fixed aspect ratio? — `documentation/dist/docs/prop-reference/index.html` lists `aspect-ratio` as a width-to-height value.
116. [x] - How do I make an element hug the screen edge or stay anchored to a corner? — `documentation/dist/docs/anchors/index.html` uses `anchor` edge-pair values such as `top-left`, `center`, and `bottom-right`; margins set offsets.
117. [x] - Can layout react to the window size, like media queries? — `documentation/dist/docs/auto-grid/index.html` recomputes `repeat(auto-fit, 180)` column count from available width on every layout pass; no breakpoint rule is needed.
118. [x] - Can layout react to the size of a parent, like container queries? — `documentation/dist/docs/auto-grid/index.html` says the auto-fit column count follows content width, including a fill parent of unknown width.
119. [x] - How do I read the actual on-screen size and position of an element? — `documentation/dist/docs/element-ref/index.html` binds an `ElementRef` and reads its resolved `rect()`, `position()`, `center()`, or `size()` after layout.
120. [ ] - How do I make a layout where children are positioned by my own rules (radial, tree, free-form)? (?!) There is no documented custom-layout hook; the built-in layouts may not fit these arrangements.
121. [x] - How do I lay out a dock whose width is determined by its icons? — `documentation/dist/docs/alignment/index.html` says a row is `fit` by default (as wide as its children); use `justify="between"` only when `w="fill"` supplies free space.
122. [x] - How do I build a toolbar with a flexible spacer? — `documentation/dist/docs/alignment/index.html` distributes row children with `justify="between"`; a fill-sized child can also claim remaining main-axis space.
123. [ ] - How do I build a sidebar plus main area, with a draggable divider? (?) The resize example updates width/height signals from a gesture and groups the layout changes in a transaction.
124. [ ] - How do I build a layout of resizable panels? (?) The documented resize pattern updates panel dimensions through signals; the same approach can be composed for multiple panels.
125. [x] - How do I hide an element and either keep or release its space? — `documentation/dist/docs/visible/index.html`: `visible=false` hides paint but keeps the slot; `layout-presence="absent"` removes layout but keeps state; `if` removes both.
126. [ ] - What causes layout to be recalculated, and is it costly with thousands of elements? (?!) The docs explain what triggers layout and expose measurements, but don’t say what thousands of elements will cost.
127. [x] - Why might my layout differ from what I expect, and are there debugging aids to see boxes and bounds? — `documentation/dist/docs/devtools/index.html` adds an inspector that outlines boxes and reports the hovered box’s size, props, and axes.
128. [x] - Are right-to-left languages handled? — `documentation/dist/docs/framework-comparison/index.html` lists the flex subset as having no RTL support.
129. [ ] - How do I handle safe areas, rounded window corners, or notches? (?!) No safe-area or window-inset guidance is documented.
130. [x] - Is there anything layout can't express that I would need to work around? — `documentation/dist/docs/framework-comparison/index.html` lists no grid, block flow, or RTL; `documentation/dist/docs/auto-grid/index.html` further says its wrapping grid has no span or explicit cell placement.

## 7. Styling & theming (131-160)
131. [x] - How do I set the color, background, border and radius of an element? — `documentation/dist/docs/fill-stroke-radius/index.html` documents `fill`, `stroke`, `outline`, `shape`, and `rounded` examples.
132. [x] - How do I write a style once and apply it to many elements, like a CSS class? — `documentation/dist/docs/styling/index.html` says there are no class names or stylesheet; shared styling belongs in a component or context.
133. [x] - Are styles written inline, in a separate file, or in a typed structure? — `documentation/dist/docs/styling/index.html`: visual decisions are typed attributes on the box that owns them; paint grammars are checked at compile time.
134. [x] - Is there any cascade or inheritance, and which properties inherit? — `documentation/dist/docs/styling/index.html`: there is no cascade or inheritance; child boxes start from defaults.
135. [x] - Which wins when two styles conflict, and where are the rules documented? (?) Padding precedence is fixed (side, then axis, then box), not based on write order; there is no general cascade. — now answered: 04MarginPadding — the same fixed rank, documented
136. [x] - How do I define a theme: colors, fonts, spacing, radii? (?) Define your own typed theme value and share it through context; components map its values into their props. — now answered: 74Styling §Theming — no theme system; the context pattern is the material, stated honestly
137. [x] - How do I use theme values from inside a component, the equivalent of CSS variables? — `documentation/dist/docs/context/index.html` defines a typed `Theme` context and maps its `surface` value into a component prop.
138. [x] - How do I switch between light and dark themes at runtime? — `documentation/dist/docs/dynamic-prop/index.html` shows a live `dark` signal selecting different prop values; a full theme system is left to the app.
139. [x] - Can the app follow the operating system's light or dark setting automatically? — `documentation/dist/docs/libs-xdg/index.html` reads the desktop portal’s `color_scheme()` as reactive state (`NoPreference`, `Dark`, or `Light`); without the portal, the app must fall back itself.
140. [x] - Can I change the theme for just one part of the UI? — `documentation/dist/docs/context/index.html` uses nested providers; the nearest provider supplies the value to its subtree.
141. [x] - Can a user load a custom theme from a file? (?!) Runtime parsers and persistence exist, but there’s no documented theme-file loading flow. — now answered: 74Styling §Theming — runtime parsers exist, a theme-file flow does not, stated
142. [x] - How do I style hover, pressed, focused and disabled states? — `documentation/dist/docs/press-feedback/index.html` documents per-box `@hovered`, `@pressed`, `@focused`, and `@disabled` axes with conditional props; `@pressed` lasts from button-down until button-up, even if the pointer moves away.
143. [x] - How do I style a selected or checked state? (?!) Selection styling is documented, but there’s no corresponding checked-state styling guidance. — now answered: 15PressFeedback — the `@selected` axis
144. [x] - Which color formats are accepted (hex, RGB, HSL, named)? — `documentation/dist/docs/fill-stroke-radius/index.html` lists short/long hex with optional alpha and six case-insensitive names; RGB/HSL functions are not listed.
145. [x] - How is transparency handled? — `documentation/dist/docs/paint-grammar/index.html` supports alpha in `#RRGGBBAA` and `Color::hex_alpha(...)`; integer color literals drop the alpha byte.
146. [x] - How do I use gradients? — `documentation/dist/docs/paint-grammar/index.html` shows `Gradient::linear(...)` as a typed fill value and documents the string grammar elsewhere on the page.
147. [x] - How do I add shadows, and are inner shadows possible? — `documentation/dist/docs/shadows/index.html` documents `shadow` with layered CSS-style grammar and the `inset` form for inner shadows.
148. [x] - How do I add borders: individual sides, dashed, inside versus outside? (?!) The docs cover stroke and outline placement, but don’t show per-side or dashed box borders. — now answered: per-side `stroke-t/r/b/l/x/y` on `05FillStrokeRadius`; a dashed border is refused by name and points at `<vec>` (same page, "A dash is a path's, not a border's")
149. [x] - How do I set different corner radii on different corners? — `documentation/dist/docs/fill-stroke-radius/index.html` shows `shape="rounded tl tr br bl"` with four per-corner radii.
150. [x] - Are there semantic colors (primary, danger) in the default theme? (?!) No shared semantic color palette is documented. — now answered: 74Styling §Theming — no semantic palette; that is a decision the theme system would make
151. [ ] - Do the built-in components come with a default look, and how do I replace it completely? (?) Built-in fields have default styling and expose appearance props; you can replace their look through those props or wrap/rebuild them.
152. [x] - How do I define spacing and font-size scales so my app stays consistent? (?) Put shared values in your own typed theme/context and apply them to component props; there’s no built-in scale system. — now answered: 74Styling §Theming — no named scale; values live in your theme value
153. [x] - Can I use the system accent color or system fonts? — `documentation/dist/docs/libs-xdg/index.html` exposes the portal’s optional accent RGB value; `documentation/dist/docs/fonts/index.html` shows loading an installed font with `load_font_file`.
154. [x] - How do I make a high-contrast or accessible theme? (?!) Accessibility features exist, but there’s no guide for building a high-contrast theme. — now answered: 74Styling §Theming — no high-contrast preset; the focus theme is the one accessibility surface
155. [x] - Can styles be computed from data, such as a cell's color depending on its value? — `documentation/dist/docs/dynamic-prop/index.html` shows `Prop::dynamic` and `Computed<Paint>` for signal-driven opacity and fill; any prop can be a signal or closure.
156. [x] - How do I override one property of a built-in component without rewriting its style? (?) Pass the desired prop directly; built-in fields expose appearance props such as `color`, `fill`, and `rounded`. — now answered: pass the prop — the component reference lists each field's appearance props
157. [x] - Is there a tool to preview themes live? (?!) No theme-preview tool or workflow is documented. — now answered: 74Styling §Theming — no preview tool, stated
158. [x] - How do I theme a component library for others to use? (?!) Context can carry theme values, but there’s no library theming convention documented. — now answered: 74Styling §Theming — declare inputs, not look; no library-theming convention beyond that
159. [x] - How are cursor shapes chosen: pointer, text, resize, grab? — `documentation/dist/docs/prop-reference/index.html` lists the `cursor` prop and its accepted values, including `pointer`, `text`, `grab`, and resize cursors.
160. [x] - Is there a design-token import or export workflow, such as from Figma? (?!) There’s no documented design-token import or export workflow. — now answered: 74Styling §Theming — no token import/export; a theme-system decision, stated

## 8. Rendering & visuals (161-190)
161. [x] - What visual primitives can I draw natively: boxes, lines, circles, curves, polygons? — `documentation/dist/docs/vector-graphic/index.html` provides `<vec>` SVG path geometry, which can encode curves and polygons; boxes use `<g>`.
162. [x] - Can I draw arbitrary vector paths with fill and stroke? — `documentation/dist/docs/vector-graphic/index.html` renders SVG `d` paths with fill and stroke, including builder-only dash patterns.
163. [ ] - Can I draw with gradients, patterns or images as fills? (?) Gradients are supported; images use a separate image element rather than `fill`, and pattern fills aren’t listed.
164. [x] - Is there a way to draw in a free-form canvas, like HTML canvas? — `documentation/dist/docs/paint-model/index.html` describes implementing a custom leaf `Primitive` with its own `paint`; `documentation/dist/docs/vector-graphic/index.html` covers the built-in SVG-path route. There is no HTML Canvas-style imperative surface.
165. [x] - How do I pan and zoom a whole region of content? (?) Handle `on:pinch` to update zoom and pan signals; the gesture reports cumulative scale and movement. — now answered: 65Gestures — `on:pinch` with cumulative scale and per-sample delta, drift-free zoom+pan
166. [x] - How do I rotate, scale or skew an element? — `documentation/dist/docs/transform/index.html` supports translate, scale, and rotate in degrees; it explicitly says skew is not supported.
167. [ ] - How do I keep lines the same thickness when zoomed in or out? (?!) Transforms scale the finished pixels, and no constant-thickness stroke option is documented.
168. [ ] - How do I draw thousands of shapes without slowing down? (?) For large canvases, virtualize the visible cells with `ScrollTrack` and `ScrollWindow` instead of mounting every item.
169. [ ] - Does it skip drawing things that are off screen? (?) The renderer culls scene chunks outside the viewport.
170. [x] - Can I blur what is behind a translucent element, like frosted glass? — `documentation/dist/docs/paint-model/index.html` describes `blur` as reading a parent capture (`Needs::backdrop`) and provides capture-region sizing rules.
171. [x] - Can I blur or apply effects to an element itself? — `documentation/dist/docs/paint-model/index.html` places `blur`/`filter` in the composite slot; adding them isolates the box into a layer.
172. [x] - Are blend modes and masks available? — `documentation/dist/docs/paint-model/index.html` documents non-normal `blend` as a layer trigger and `mask` as coverage multiplying the finished layer.
173. [x] - Can I clip content to a rounded shape or an arbitrary shape? — `documentation/dist/docs/paint-model/index.html` documents shape props and says `mask` cuts both the surface and stroke.
174. [x] - Does everything look sharp on high-DPI and fractional-scale screens? (?) Rendering scale is configurable separately from logical layout, and the renderer supports fractional scale values. — now answered: 82Windows §When the display changes — fractional scales supported
175. [x] - What happens when the window moves between monitors of different density? (?) A scale-factor change triggers a resize and redraw so the viewport and renderer use the new density. — now answered: 82Windows §When the display changes — resize and redraw on a density change; layout stays in points
176. [ ] - Is the output pixel-identical across machines, or can it vary? (?!) Pixel-identical output across different machines is not promised.
177. [ ] - How do I make a window or region transparent? (?!) Paint transparency is supported, but no transparent-window setup is documented.
178. [ ] - How do I take a screenshot of my UI programmatically? (?!) Tests can read pixels from an off-screen render, but there’s no documented screenshot workflow for a running UI.
179. [ ] - Can I export part of the UI to PNG, SVG or PDF? (?!) No general UI export workflow is documented.
180. [x] - How do I render something to an off-screen image, such as a thumbnail? — `documentation/dist/docs/headless-engine/index.html` builds the engine without a window; `documentation/dist/docs/testing/index.html` renders the resulting scene into a wgpu texture and reads back its pixels.
181. [x] - Does it redraw continuously or only when something changes? — `documentation/dist/docs/overview/index.html` says signal writes dirty subscribed nodes; `documentation/dist/docs/app-extension/index.html` says an extension’s `on_update` can request another frame, and warns that requesting one every time creates a permanent redraw loop.
182. [x] - How do I request a redraw from outside, such as a background timer? — `documentation/dist/docs/overview/index.html` says a signal write dirties its subscribed view node; timers can update that signal using `use_interval` or `use_timeout` (`documentation/dist/docs/lifecycle/index.html`).
183. [x] - Does it consume CPU or battery when idle? — `documentation/dist/docs/app-extension/index.html` says the on-demand loop requests another frame only when an extension returns `true`; returning `true` continuously keeps the CPU from idling.
184. [ ] - Is there a recommended frame rate target, and can I see the current frame rate? (?!) You can set an FPS cap, but there’s no documented live FPS readout; timing data is not display-refresh cadence.
185. [ ] - What happens on machines with no capable graphics hardware? (?) Startup reports that no Vulkan GPU adapter was found and suggests installing/checking drivers.
186. [x] - What happens if the graphics driver crashes or the display is unplugged? (?!) Stale/lost surfaces get one retry, but there’s no documented recovery path for a driver crash or unplugged display. — now answered: 82Windows §When the display changes — one automatic retry for a lost device, then a reported failure
187. [x] - Can I write my own custom visual effects, and what do I have to learn to do so? — `documentation/dist/docs/effects/index.html` says effects are custom WGSL `Pass` implementations with uniforms/needs and a `ViewProps` marker; see Writing a pass.
188. [x] - Can multiple layers be composited, such as UI over a canvas over a background? — `documentation/dist/docs/paint-model/index.html` defines isolated layers, composite passes, and masks; layer isolation is forced by blend/filter/backdrop needs.
189. [ ] - Are there known visual differences from the web, such as font smoothing, border rendering, or shadow spread? (?!) The docs note a separate text/rendering stack, but don’t catalog specific visual differences.
190. [x] - Which visual features are missing that a web developer would expect? — `documentation/dist/docs/framework-comparison/index.html` calls out no CSS cascade, a small flex subset (no grid, block flow, or RTL), and a renderer/text stack distinct from the browser.

## 9. Text (191-210)
191. [x] - How do I show text, and how do I set its size, weight, color and font? — `documentation/dist/docs/text/index.html` uses `<text>` or strings owned by a box; it documents `fs`, `fw`, `color`, line height, alignment and decoration. Font-family loading is in the Fonts pages.
192. [ ] - How do I mix styles in one paragraph: bold, links, colors? (?!) Text runs have their own styling, but there’s no documented rich-text paragraph or inline-link pattern.
193. [x] - How does text wrap, and how do I disable wrapping or truncate with an ellipsis? — `documentation/dist/docs/text-wrap/index.html` documents `wrap` (word boundaries), `nowrap` (one line), and `balance`; `text-layout` pairs `max-lines` with `overflow="ellipsis"`.
194. [x] - How do I limit text to N lines? — `documentation/dist/docs/text-layout/index.html` documents `max-lines`, paired with `overflow="ellipsis"` for clamping.
195. [x] - How do I align text left, center, right, justified? — `documentation/dist/docs/text/index.html` lists `align="start|center|end|justify"`.
196. [x] - How do I set line height and letter spacing? — `documentation/dist/docs/text/index.html` documents `lh` as a multiplier or pixel value and `ls` for letter spacing.
197. [x] - Are numbers in tabular (equal-width) form available, for calculators and spreadsheets? — `documentation/dist/docs/fonts/index.html` shows `features="tabular-nums"` (`tnum`).
198. [x] - Are emoji and colored glyphs supported? (?!) The docs don’t specify emoji or color-glyph support. — now answered: `37Fonts.mdx` documents the emoji face, colour glyphs and how fallback answers a missing glyph
199. [x] - Which scripts and languages work (CJK, Arabic, Hebrew, Indic)? (?!) The docs don’t list supported scripts or languages. — now answered: `37Fonts.mdx` documents system fonts and script coverage; the framework ships Noto Emoji and resolves han/arabic through system faces
200. [x] - How do fallback fonts get chosen when a glyph is missing? (?!) The docs mention fallback faces but don’t explain how glyph-level fallback is chosen. — now answered: `37Fonts.mdx` documents glyph-level fallback through the preference chain
201. [ ] - How do I measure text size before showing it, such as to size a column? (?!) Text is measured during layout; there’s no documented pre-layout measurement API.
202. [x] - Is there a ready-made single-line text input? — `documentation/dist/docs/components/index.html` lists `riode-widgets::Input`; `documentation/dist/docs/editable-text/index.html` describes the lower-level editable run.
203. [x] - Is there a ready-made multi-line text editor, and what does it support? — `documentation/dist/docs/components/index.html` lists `TextArea`; `documentation/dist/docs/editable-text/index.html` says the primitive run itself is not a finished field.
204. [ ] - Do selection, copy, cut and paste work in text inputs by default? (?!) Selection is opt-in and editable runs support paste, but the docs don’t establish cut/copy defaults for fields.
205. [x] - Can users select text in non-editable labels? — `documentation/dist/docs/selectable-text/index.html`: set `selectable` on a `<text>` run; selection is off by default.
206. [ ] - Do input methods for typing Chinese, Japanese or Korean work, along with accents and compose keys? (?!) IME is mentioned, but the docs don’t confirm behavior for these composition methods.
207. [ ] - How do I restrict input to numbers, or apply a format mask? (?) Validation and format masks are app-owned; editable text provides a pre-write key hook.
208. [x] - How do I show placeholder text? — `documentation/dist/docs/editable-text/index.html` says there is no placeholder prop; draw a second hint run or switch its color when the field is empty.
209. [ ] - Is there a code editor or syntax highlighting component? (?!) The built-in fields are plain text inputs; no code editor or syntax-highlighting component is documented.
210. [ ] - How do I render text on a zoomable canvas, including editing it in place? (?!) Text can be transformed and edited, but the docs don’t show a combined zoomable-canvas editing pattern.

## 10. Images, icons, fonts, assets (211-230)
211. [x] - How do I show an image from a file on disk? — `documentation/dist/docs/primitives/index.html` shows `load_asset(...)` then `img src=...`; it says `src` is a decoded picture asset, not a DOM URL.
212. [x] - How do I show an image bundled inside the app? — `documentation/dist/docs/primitives/index.html` says assets can be baked into the binary with `include_image!`; see also its Images link for detail.
213. [x] - How do I show an image from a URL? — `documentation/dist/docs/images/index.html` shows `fetch_image(url)` and `fetch_image_with(...)`; it is performed through `use_async` on a worker thread.
214. [ ] - Which image formats are supported? (?!) The decoder guesses formats from bytes, but the docs don’t list the supported formats.
215. [ ] - How do I control how an image fits: cover, contain, stretch, tile? (?!) The docs show `cover` and `contain`, but don’t explain stretch or tiling.
216. [x] - What happens while an image is loading, and what shows on failure? — `documentation/dist/docs/images/index.html` shows a placeholder while `use_async` is Loading, an error branch on failure, and a transparent placeholder/warning for a missing baked asset.
217. [x] - Does image loading block the UI? — `documentation/dist/docs/images/index.html` states `use_async` runs fetch work on a worker thread, so the UI thread does not wait on a socket.
218. [ ] - Are images cached, and can I control the cache? (?!) Image loading is documented, but its cache behavior and controls aren’t.
219. [x] - How do I show many thumbnails efficiently, as in a file browser? — `documentation/dist/docs/scroll/index.html` virtualizes long lists with `ScrollTrack`/`ScrollWindow`, and `documentation/dist/docs/images/index.html` shows fetching images asynchronously rather than blocking the UI.
220. [x] - How do I cancel thumbnail loading when the user scrolls past? — `documentation/dist/docs/scroll/index.html` virtualizes rows so off-screen items unmount; `documentation/dist/docs/hooks/index.html` says `use_async` cancels work when its owning component unmounts.
221. [x] - How do I show an SVG icon and change its color? — `documentation/dist/docs/vector-graphic/index.html` renders SVG path data with `<vec>` and documents signal-driven fill/stroke colors.
222. [x] - How do I size icons consistently? — `documentation/dist/docs/vector-graphic/index.html` shows vector elements sized with `w` and `h`; use the same fixed dimensions for each icon.
223. [ ] - Is there a built-in icon set, or an easy way to use a popular one? (?!) There’s no bundled icon set; the docs show resolving installed system icon themes.
224. [x] - How do I use the system's icon theme, such as app icons for a dock? — `documentation/dist/docs/libs-desktop/index.html` provides `use_icon_theme(name)` and resolves an icon name to a path.
225. [x] - How do I find an application's icon from its desktop entry? — `documentation/dist/docs/libs-desktop/index.html` exposes each entry’s icon name and shows using the icon-theme hook to resolve it to a file.
226. [ ] - How do I draw an image from raw pixel data? (?!) The image API documents encoded bytes, but not creating an image from a pixel buffer.
227. [x] - Are animated images or video supported? (?!) The documented image source is a still image; animation and video aren’t covered. — now answered: `72Primitives.mdx` and `80ComponentReference.mdx` document `<video>` (GStreamer, sandboxed); animated images are `ImageSource` frames
228. [x] - How do I load a custom font, and how do I bundle it? — `documentation/dist/docs/fonts/index.html`: call `load_font(include_bytes!("..."))` at startup to embed bytes, then select the family with `font-family`.
229. [x] - How do I use system-installed fonts? — `documentation/dist/docs/fonts/index.html` documents `load_font_file(path)` for reading a user-installed face at startup.
230. [x] - How do I reference assets so paths work in both development and a shipped build? — `documentation/dist/docs/images/index.html` explains that literal image paths are read at compile time and baked into the app; `load_asset` handles explicit asset roots.

## 11. Events & input (231-255)
231. [x] - Which mouse events exist: click, double click, right click, hover, move, wheel? — `documentation/dist/docs/events/index.html` lists click, pointer phases, enter/leave/cancel, wheel, context-menu, drag, and gesture events; `documentation/dist/docs/gestures/index.html` explains double-click recognition through `click_count` and secondary clicks through `ContextInfo` or the click’s contact count.
232. [x] - Which keyboard events exist, and how do I tell a key from a typed character? — `documentation/dist/docs/events/index.html` lists `on:key`/`on:key-up` with `KeyEvent` and `on:input` for text typing with `InputInfo`; `documentation/dist/docs/gestures/index.html` adds that key events cover presses/repeats and release, while text input belongs to the focused run.
233. [x] - How do events travel through nested elements: bubbling, capturing, or neither? (?!) Bubbling is documented, but the docs don’t say whether a capture phase exists. — now answered: 76Events §A capture phase exists — `on:capture-press`; no capture for the other events
234. [x] - How do I stop an event from reaching a parent? — `documentation/dist/docs/events/index.html`: return `Propagation::Stop` from the handler.
235. [x] - How do I prevent a default behavior? (?!) Stopping propagation is documented, but there’s no separate prevent-default action. — now answered: 76Events — no prevent-default: the engine invents no default; `Propagation::Stop` is the stop
236. [ ] - How do I know the pointer position relative to an element, and relative to the window? (?!) Events expose pointer positions, but the docs don’t explain their coordinate spaces.
237. [ ] - How do I keep receiving pointer events during a drag that leaves the element? (?) The router retains the pressed target and routes drag events through its captured ancestor chain.
238. [ ] - How do I implement dragging an object on a canvas? (?!) Drag events provide movement data, but there’s no general canvas-object dragging example.
239. [ ] - How do I implement drawing a selection rectangle? (?!) The docs don’t show a marquee-selection pattern.
240. [ ] - How do I implement resize and rotate handles? (?!) There’s no general handle pattern for resizing and rotating.
241. [ ] - How do I handle hit testing for rounded or transformed shapes? (?!) The docs don’t establish how transformed or rounded paint affects pointer hit testing.
242. [ ] - How do I make part of an element ignore the mouse? (?!) Hit testing can pass through an entire box, but there’s no documented way to exclude only part of it.
243. [x] - How do I define keyboard shortcuts, global and local? — `documentation/dist/docs/focus/index.html` uses one `InputController` keymap per runtime; bindings are not focus-gated unless scoped, while `on:key` handles focused-node events.
244. [x] - How do I handle modifier keys and multi-key sequences? — `documentation/dist/docs/focus/index.html` parses chords such as `"Primary+S"` and sequences such as `"Primary+K Primary+C"` through `input.bind(...)`.
245. [x] - How do I show a shortcut hint in a menu? — `documentation/dist/docs/focus/index.html` assigns an action name to each binding and says `chord_for` returns the chord for a menu to quote.
246. [x] - How does keyboard focus work, and how do I move it? — `documentation/dist/docs/focus/index.html` documents `Focusable`, explicit control handles with `focus()`, `focus_next()`/`focus_prev()`, and scoped focus behavior.
247. [x] - How does tab order work, and how do I customize it? — `documentation/dist/docs/focus/index.html` orders `Focusable` stops using `tab-index`; `order` positions stops inside the zero tier and `scope`/`trap` constrain traversal.
248. [x] - Is there a visible focus indicator by default? (?!) The focus ring can be themed, but the docs don’t say whether one is enabled by default. — now answered: 49Focus — the ring is drawn and themeable (`FocusTheme`, `ring-radius`)
249. [x] - How do I handle touch, multi-touch and pinch gestures? — `documentation/dist/docs/gestures/index.html` documents `on:pinch` with cumulative scale/rotation, centroid position/delta, velocity, contacts, and which ancestor receives a gesture shared by two contacts.
250. [x] - How do I handle a pen or tablet with pressure? — `documentation/dist/docs/gestures/index.html` exposes `PointerKind` and optional force, but explicitly notes current platform bridges report `Mouse` rather than pen.
251. [ ] - How do I implement drag and drop inside my own app? (?!) Reordering lists is documented, but arbitrary drag-and-drop targets aren’t.
252. [x] - How do I accept files dragged from other applications? (?!) No external file-drop workflow is documented. — now answered: `63Hooks.mdx` documents `use_file_drop()` — hover, drop and payload from another application
253. [x] - How do I start a drag to other applications? (?!) No system drag-out workflow is documented. — now answered: `79Clipboard.mdx` and `63Hooks.mdx` document `use_drag_out()` (Wayland `wl_data_device.start_drag`)
254. [x] - How do I read and write the clipboard, including images and the Linux primary selection? (?!) The docs show writing text, but don’t cover image clipboard or primary selection. — now answered: `79Clipboard.mdx` documents text, markup, images and files both directions; the primary selection is still text-only — that half stays open
255. [ ] - How do I make a calculator keypad react to both clicks and physical keys with a pressed look? (?!) The docs cover clicks, key bindings, and press feedback separately, but not a combined keypad pattern.

## 12. Scrolling & long lists (256-270)
256. [x] - How do I make a scrollable region, and how do I style its scrollbar? — `documentation/dist/docs/scroll/index.html` uses `<scroll axis=...>`; `scrollbar` selects auto/overlay/always/hidden and `thumb-fill` styles the thumb.
257. [x] - How do I scroll programmatically, such as to an item or to the bottom? — `documentation/dist/docs/scroll/index.html` documents `ScrollHandle` methods including `scroll_to`, `scroll_by`, `scroll_to_index`, `scroll_into_view`, and `animate_to`.
258. [x] - How do I show 100,000 rows without slowing down? — `documentation/dist/docs/scroll/index.html` composes `ScrollTrack` and `ScrollWindow` to mount only visible rows; a hundred-thousand-row example is given.
259. [x] - Is there a ready-made virtualized list, or do I build one? — `documentation/dist/docs/scroll/index.html` says virtualization is not the viewport’s business; compose `ScrollTrack` and `ScrollWindow` in app code.
260. [x] - How do I handle rows of different heights? — `documentation/dist/docs/scroll/index.html` says `ScrollTrack` supports sparse size overrides; a virtual axis requires stated track sizes.
261. [x] - How do I show a table with fixed headers and fixed columns? (?!) Sticky headers are covered, but the docs don’t show composing fixed columns. — now answered: `08Scroll.mdx` proves the frozen quadrants (three viewports over one `ScrollHandle`) and `21AutoGrid.mdx` points `position: sticky` at them
262. [x] - How do I show a spreadsheet-like grid with a million rows and many columns? — `documentation/dist/docs/scroll/index.html` shows a two-axis virtual canvas with `ScrollTrack`, `ScrollWindow::cells`, and an explicit origin.
263. [ ] - How do I resize columns and rows by dragging? (?!) The docs don’t provide a table-resize pattern.
264. [ ] - How do I place an editor over a cell that scrolls? (?!) Portals can position content at an anchor, but the docs don’t show an editor tracking a virtualized cell.
265. [ ] - How do I show a tree with expand and collapse? (?!) There’s no built-in tree component or worked tree-view pattern.
266. [x] - How do I show items in an icon grid that reflows when the window resizes? — `documentation/dist/docs/auto-grid/index.html` uses `<row cols="repeat(auto-fit, 180)">` and reflows automatically as width changes.
267. [ ] - How do I keep scroll position when data changes? (?!) The docs don’t explain preserving an item’s position through inserts or removals.
268. [ ] - Does scrolling feel native: momentum, smooth, trackpad, wheel speed? (?!) Trackpad flinging is covered, but wheel-speed tuning isn’t.
269. [x] - How do I scroll nested regions without them fighting each other? (?!) No guidance is given for nested-scroll gesture handoff. — now answered: `08Scroll.mdx` documents the explicit handoff chain between nested scrollers
270. [ ] - Are there limits on content size, such as extremely large coordinates? (?!) Large virtual tracks are shown, but hard coordinate limits aren’t documented.

## 13. Animation (271-280)
271. [x] - How do I animate a property over time, such as a CSS transition? — `documentation/dist/docs/animation/index.html` shows `transition=Transition::ease(...)`; gated `x`/`y` arms and enter/exit are supported, while arbitrary props do not interpolate.
272. [x] - Is there a spring or physics-based animation option? — `documentation/dist/docs/animation/index.html` shows `Transition::spring(Spring::snappy())` and other spring presets.
273. [x] - Can I do keyframe animations? — `documentation/dist/docs/playback/index.html` builds sequenced timeline entries with positions, segments, labels, and per-item targets; it is the documented keyframe-like mechanism.
274. [x] - How do I animate when something enters or leaves the screen? — `documentation/dist/docs/animation/index.html` shows `enter=` and `exit=` transitions; `documentation/dist/docs/transitions/index.html` explains that exits need a presence container because unmounted boxes are otherwise gone.
275. [x] - Can I animate layout changes, such as reordering a list? — `documentation/dist/docs/transitions/index.html` documents inherited `layout-motion="animate"` for boxes moved by a relayout; `documentation/dist/docs/drag-reorder/index.html` says `ReorderState` uses FLIP to move reordered rows.
276. [x] - Can I interrupt an animation midway and redirect it smoothly? — `documentation/dist/docs/animation/index.html` says springs retarget from their current position and velocity without restarting.
277. [x] - How do animations interact with idle power use? — `documentation/dist/docs/frame-clock/index.html` says the animation clock does not advance while the on-demand loop is idle; `documentation/dist/docs/transitions/index.html` says settled layout motion lands exactly at zero and costs no idle frame. Continuous redraw requests (for example an app extension returning `true` every frame) prevent idling, as `documentation/dist/docs/app-extension/index.html` warns.
278. [x] - Is there support for the user's reduce-motion preference? — `documentation/dist/docs/hooks/index.html` lists `use_reduced_motion()` for whether the platform asked for less motion; `documentation/dist/docs/focus/index.html` documents the input controller’s preference accessors.
279. [x] - How do I run an animation on a timer, such as a clock or a loading spinner? — `documentation/dist/docs/playback/index.html` demonstrates a repeating timeline with `repeat_forever()` and supports bounded repeats and inter-pass delays.
280. [ ] - How do I animate a dock icon magnifying on hover? (?) Drive a transform from hover state; the docs show conditional hover props and paint-only transforms.

## 14. Windows & desktop integration (281-290)
281. [ ] - How do I set window title, size, minimum size and icon? (?!) Title and initial size are documented, but minimum size and window-icon setup aren’t.
282. [x] - How do I open a second window or a popup? (?!) No multi-window API or example is documented. — now answered: `82Windows.mdx` documents a second window and the `<popup>` surface
283. [x] - How do I build menus and tooltips that can extend beyond the window? (?!) Portals escape clipping inside the scene, but not the native window boundary. — now answered: `82Windows.mdx` documents `<popup>`: a separate surface, placed against a box, free of the window's clip
284. [ ] - Does it support window decorations, or do I draw my own title bar? (?!) The docs don’t explain native decorations or custom title bars.
285. [x] - Can I build a panel or dock that sits at a screen edge and reserves space on Wayland? (?!) No Wayland layer-shell or reserved-edge workflow is documented. — now answered: `81LayerShell.mdx` documents a layer-shell surface per monitor with reserved space
286. [ ] - Can I run one per monitor, and handle monitors being plugged and unplugged? (?!) Display-scale changes are handled, but there’s no multi-monitor window-management guidance.
287. [x] - How do I make a window click-through in the empty parts? (?!) Portaled content can pass through hit testing, but native-window click-through isn’t documented. — now answered: `81LayerShell.mdx` documents click-through surfaces (opt-out from the first commit)
288. [ ] - How do I list, activate and minimize other apps' windows for a task list? (?!) The desktop toolkit lists launchable apps, not other apps’ windows.
289. [x] - How do I show a system tray icon or send notifications? (?) The workspace has tray and notification toolkits for these desktop features. — now answered: 47SystemToolkits — tray and notification crates are documented heads over their daemons
290. [ ] - How do I open native file pickers and dialogs? (?!) No native file-picker or dialog workflow is documented.

## 15. Async, data & files (291-295)
291. [x] - How do I run slow work (disk, network) without freezing the UI? — `documentation/dist/docs/data/index.html` runs query fetchers on a backend thread and provides cancellation; `use_async` is also documented in Hooks.
292. [x] - How do I deliver the result of background work back into the UI? — `documentation/dist/docs/data/index.html` exposes query status/data/error as signals; the fetch result is applied to view state.
293. [ ] - How do I watch a folder for changes and update the UI, as a file browser needs? (?!) The file watcher covers individual config/text files, not a directory listing.
294. [x] - How do I run something on a timer or at an interval? — `documentation/dist/docs/lifecycle/index.html` documents `use_interval`, `use_timeout`, and `use_interval_toggle`; timers are cancelled at unmount.
295. [x] - How are errors in handlers or UI code reported, and does a failure crash the whole app? — `documentation/dist/docs/panic-boundaries/index.html` says handler panics are recorded with a stack and do not crash the process.

## 16. Debugging, testing & docs quality (296-300)
296. [ ] - Is there an inspector to see the element tree, sizes and styles? (?!) The inspector shows details for a hovered box, but doesn’t provide an element-tree view.
297. [x] - How do I test UI behavior automatically: simulated clicks, snapshots? — `documentation/dist/docs/testing/index.html` describes headless engine tests and renderer comparisons; it explicitly says there is no click-simulation API, so interaction tests must drive inputs directly.
298. [x] - Are there built-in performance overlays or profiling hooks? — `documentation/dist/docs/app-env/index.html` documents `RIODE_SHOW_DAMAGE`, `RIODE_GPU_TIME`, and `RIODE_TRACE_FRAME`; `documentation/dist/docs/devtools/index.html` clarifies that its inspector is not a profiler.
299. [x] - Do all documentation examples compile against the current version? (?!) There’s no documented guarantee that every example is compile-checked. — now answered: the doc-snippets gate (`scripts/doc-snippets.py` + `crates/riode/tests/documentation_page_snippets.rs`) compiles every page's opening example against the tree
300. [ ] - Is there a cookbook, or are there example apps, matching my five targets? (?!) Examples exist, but there’s no cookbook or mapping to your target apps.

## Review questions from Get started / Install and run
1. [ ] How do I build a release version of my app for distribution? (?!) Shipping mode is mentioned, but the docs don’t give a release-build command. — 4; Origin: `documentation/dist/docs/setup/index.html`.

## Review questions from Get started / The primitives
1. [x] How do I make a divider that looks consistent at different screen sizes? (?) Use a thin full-width box; the layout determines its responsive width. — 2; Origin: `documentation/dist/docs/primitives/index.html`. — now answered: 72Primitives — a `w="fill" h=1` box

## Review questions from Get started / State
1. [x] How should I organize state for a large list or table so one change stays local? (?) Keep signals near their readers and virtualize large lists/tables. — 5; Origin: `documentation/dist/docs/state/index.html`. — now answered: 73State §Sharing — signals near readers, virtualize

## Review questions from Get started / Control flow
1. [x] How do I filter or sort a keyed list while keeping each row’s state with its item? (?) Keep stable item keys; the key preserves the mounted row’s identity through reorder/filter changes. — 3; Origin: `documentation/dist/docs/control-flow/index.html`. — now answered: 36ControlFlow §for

## Review questions from Get started / Lifecycle
1. [x] How do I stop a background task when the component that started it goes away? (?) `use_async` cancels its work when the owning component unmounts. — 4; Origin: `documentation/dist/docs/lifecycle/index.html`. — now answered: 75Lifecycle — use_async cancels at unmount

## Review questions from Basics / Components in depth
1. [x] How can a component accept separate places for different child content, such as a title and body? (?!) Components have one `children` argument; there’s no named-slot API. — now answered: 38Components — no slot syntax; a Children argument per region

## Review questions from Basics / The view! macro
1. [x] How can I pass a reusable set of props to a tag or component? (?) Bundle props in a props record and spread it with `{..props}`. — now answered: 38Components — `{..props}` spread

## Review questions from Basics / Events and input
1. [x] How do I make a keyboard shortcut work across the app, even when no field is focused? (?) Bind it in the runtime’s input-controller keymap; bindings aren’t focus-gated unless scoped. — now answered: 76Events — the input-controller keymap

## Review questions from Basics / Keyed lists
1. [ ] How can I virtualize a long list without losing the state of its items? (?!) Keys preserve identity while mounted, but virtualized off-screen rows unmount; the docs don’t cover retaining their local state.

## Review questions from Basics / Routing
1. [ ] How do I add query parameters or a fragment to a route? (?!) Routes are typed values, but the docs don’t show query or fragment handling.

## Review questions from Basics / Fetching data
1. [ ] How can I wait to fetch data until the user has entered the required information? (?!) The docs don’t show conditionally starting a query from user input.

## Review questions from Primitives / Text
1. [ ] How do I mix links, emphasis, and colors in one paragraph? (?!) Text is documented as separate runs; there’s no rich-text inline link pattern.

## Review questions from Primitives / Text wrapping
1. [x] How do I prevent an anonymous text child from wrapping? (?) Set the owning container’s `text:wrap="nowrap"` for its text runs. — now answered: 20TextWrap — `text:wrap="nowrap"` on the owning box

## Review questions from Primitives / Fonts
1. [x] How should a reusable library load a font bundled with that library? (?) Load the embedded bytes with `load_font(include_bytes!(...))` at startup. — now answered: 37Fonts — load_font(include_bytes!(…)) at startup

## Review questions from Primitives / Selecting text
1. [x] How can a user select all text or extend a selection with the keyboard? (?) Editable/selectable text supports keyboard selection, including select-all and range extension. — now answered: 22SelectableText — Primary+A, Shift+arrows

## Review questions from Primitives / Editable text
1. [x] How do I make a numeric input reject invalid typed or pasted text? (?) Use the editable run’s pre-write key hook and validate pasted/input content in app code. — now answered: 70EditableText — the pre-write on:key, paste via on:input

## Review questions from Primitives / Images
1. [ ] How do I show an image created from pixel data in my app? (?!) The image docs explain decoding bytes, but not building an image from raw pixels.

## Review questions from Primitives / Scrolling
1. [ ] How can I keep the same item visible when rows are inserted above it? (?!) There’s no documented anchor-preservation recipe for list changes.

## Review questions from Primitives / Overlay
1. [ ] How do I close a dropdown or popup when the user clicks outside it or presses Escape? (?!) Escape dismissal is available through focus scopes, but outside-click dismissal isn’t documented.

## Review questions from Styling / Opacity
1. [x] How can I fade a box’s background without fading its text and children? (?) Apply alpha to the background fill rather than applying opacity to the whole box. — now answered: 05FillStrokeRadius — alpha on the fill, not opacity

## Review questions from Styling / Absolute and fixed boxes
1. [x] How do I pin a panel between two edges so it stretches as the window changes size? (?) Use fixed positioning with paired edge anchors; the window surface supplies the changing bounds. — now answered: 06Anchors — two coordinates on one axis

## Review questions from Advanced / Portals
1. [x] How do I keep a tooltip positioned with its trigger as the trigger moves? (?) Anchor a portal to the trigger; its content is laid out in the anchor’s coordinate space. — now answered: 51Portal — anchor to the trigger’s ref

## Review questions from Advanced / Drag and reorder
1. [ ] How can users reorder a list with the keyboard as well as by dragging? (?!) The reorder example is pointer-driven; keyboard reordering isn’t covered.

## Review questions from Advanced / Gestures
1. [x] How do I combine pinch-to-zoom and two-finger panning without accumulating zoom drift? (?) Use `PinchInfo.scale` directly and add its per-sample `delta` to the pan position. — now answered: 65Gestures — cumulative scale, per-sample delta

## Review questions from Styling / Hover, press and focus
1. [x] How do I show a button as held down until release, rather than only reacting after a click? (?) Style the `@pressed` axis, which stays true from button-down until release. — now answered: 15PressFeedback — the @pressed axis

## Review questions from Advanced / Hit testing
1. [x] Why can a child outside its parent still receive pointer events, and how do I prevent that? (?) Children aren’t clipped for hit testing by default; enable clipping on the parent. — now answered: 26HitTest — clip=true puts hit and paint under one cut

## Review questions from Advanced / Keyboard and focus
1. [x] How do I make a keyboard shortcut work only while a particular dialog or editor is active? (?) Put the key binding in the matching focus scope. — now answered: 49Focus — bind inside the scope

## Review questions from Advanced / Accessibility
1. [x] How do I give a custom control an accessible role and name, and will a screen reader receive them automatically? (?) Set `role` and `label`; screen-reader delivery requires registering the accessibility host extension. — now answered: 67Accessibility — role/label + atspi_host()

## Review questions from Styling / Transitions
1. [x] How do I make items in a list enter one after another with a short delay? (?) Add `stagger <seconds>` to the entry phase; the delay follows child order. — now answered: 10Transitions — stagger <secs>

- (!) > Accessibility docs say apps must manually register `AtspiSocket`; `riode::a11y::atspi_host()` now wires the extension and socket into one app extension (`crates/core/riode-core/src/a11y/host.rs`).
- (!) > Accessibility docs describe tab index and control states as part of the AT-SPI mapping, but the live `GetItems` record serializes only path, role, name, and children (`crates/core/riode-core/src/a11y/socket.rs`).
- (0) > Should configuration document `.before_run(...)`, `.fullscreen(...)`, and `.visible(...)`? They are public `AppConfig` options omitted from the configuration page (`crates/core/riode-core/src/app/config.rs`).
- (?) > What happens when CLI values are invalid? `parse_cli()` silently ignores invalid numbers, clamps zero width/height to 1, and ignores unknown flags (`crates/core/riode-core/src/app/config.rs`).
- (!) > Question #230’s audit note says literal image bytes are baked into the app; the image docs and `load_asset()` show artifacts are read from the asset directory at runtime, with a debug source/JIT fallback (`crates/primitives/src/image/load.rs`).
- (!) > Scroll docs say `ScrollTrack::index_at` is `O(log k)`; the implementation documents `O(log n · log k)` (`crates/primitives/src/scroll/tracks/geometry.rs`).
- (0) > Should signal docs explain handles are runtime-bound, `!Send`/`!Sync`, and panic on cross-engine use or after the runtime drops? (`crates/core/riode-core/src/reactive/signal.rs`, `crates/core/riode-core/src/reactive/ambient.rs`).
- (!) > State docs promise the next frame within 16 ms; `FpsLimit::Auto` follows the monitor refresh rate, so frame delay varies by display (`crates/core/riode-core/src/app/runner/pacing.rs`).
- (0) > Does editable text support undo/redo? Each run has bounded, coalesced history, and the focused run exposes undo/redo through engine selection APIs; the editable-text page omits it (`crates/primitives/src/text/leaf.rs`, `crates/core/riode-core/src/runtime/engine/selection.rs`).
- (!) > Desktop toolkit docs promise every launchable app, but `AppEntry::is_launchable()` ignores its parsed `TryExec` binary and only checks `Exec`, `NoDisplay`, and `Hidden` (`crates/toolkit/riode-toolkit-desktop/src/entry.rs`).
- (0) > Are invalid spacing values rejected or coerced? `Px::saturating()` maps negative and non-finite numeric values to zero, unlike strict `Px::new()` (`crates/core/riode-core/src/foundation/units.rs`).
- (0) > Does a press capture its target for drag events after the pointer leaves the box? The router retains the pressed node and routes drag callbacks through that captured chain; the event docs don’t explain this (`crates/core/riode-core/src/input/router.rs`).
- (0) > What failures appear in `Network::last_failure()`? The implementation reports immediate NetworkManager call failures only, not asynchronous `ActiveConnection` state failures; the toolkit page doesn’t state this limitation (`crates/toolkit/riode-toolkit-network/src/lib.rs`).
- (0) > Why must a `use_record` value implement `Default` even when `.default(...)` supplies a fallback? The public `.call()` bound requires `Default`, an API constraint the storage docs don’t mention (`crates/toolkit/riode-toolkit-store/src/record.rs`).
- (0) > How do I stop a child started with `Process::spawn`? The public `Process::kill()` API is absent from the IO toolkit page (`crates/toolkit/riode-toolkit-io/src/process.rs`).
- (0) > Does `use_notification_server()` register the daemon automatically? No: callers must invoke `NotificationServer::register()`; the toolkit page’s example omits this required step (`crates/toolkit/riode-toolkit-notifications/src/lib.rs`, `server.rs`).
- (0) > How do I request tray context menus, secondary activation, or item scrolling? `TrayItem` exposes `context_menu()`, `secondary_activate()`, and `scroll()`, but the tray docs only demonstrate `activate()` (`crates/toolkit/riode-toolkit-tray/src/item.rs`).
- (0) > Does every `use_router(...).guard(...).call()` call site add its guards/loaders? Only the first call for a route type installs them; later call sites join the existing router, an API rule absent from the router page (`crates/toolkit/riode-toolkit-router/src/use_router.rs`).
- (0) > What does `use_query(key).fetch(...).call()` do without `.stale_after(...)`? Its default is zero, so each mount revalidates; the query page example specifies a duration but the API default is not explained (`crates/toolkit/riode-toolkit-query/src/query.rs`).
- (0) > Which Bluetooth operations can the toolkit perform? `BtDevice` exposes `pair()`, `forget()`, `set_trusted()` and `set_blocked()`, while `BtAdapter` exposes `set_enabled()` and `set_discovering()`; the Bluetooth page only shows reading devices and the default adapter (`crates/toolkit/riode-toolkit-bluetooth/src/device.rs`).
- (0) > How can a media widget change a player's volume? `MprisPlayer::set_volume(f64)` is public, but the media page covers volume as a readable property and demonstrates only transport verbs (`crates/toolkit/riode-toolkit-media/src/player.rs`).
- (?) > How does an app complete Bluetooth pairing when BlueZ requests a PIN, passkey, or authorization? The toolkit exposes `BtDevice::pair()`, but its source describes the agent conversation as a follow-up and provides no pairing-agent API (`crates/toolkit/riode-toolkit-bluetooth/src/device.rs`).

## Useless writing

Review candidates only; nothing below has been removed. “Useless” here means the passage appears not to answer a user question already covered in the docs, or repeats a React/web explanation after the API has already been explained. Keep any passage that provides necessary context or prevents a real mistake.

### Repeated React comparisons

The standalone `## In React terms` endings repeat the React-to-Riode mapping already covered by Overview and Coming from React. Review whether these short comparisons can be removed or folded into those two pages:

- `documentation/src/components/sections/00Setup.mdx` — “In React terms”
- `documentation/src/components/sections/01ViewMacro.mdx` — “In React terms”
- `documentation/src/components/sections/02Group.mdx` — “In React terms”
- `documentation/src/components/sections/03Text.mdx` — “In React terms”
- `documentation/src/components/sections/04MarginPadding.mdx` — “In React terms”
- `documentation/src/components/sections/05FillStrokeRadius.mdx` — “In React terms”
- `documentation/src/components/sections/06Anchors.mdx` — “In React terms”
- `documentation/src/components/sections/07Alignment.mdx` — “In React terms”
- `documentation/src/components/sections/08Scroll.mdx` — “In React terms” and the opening React scroller comparison
- `documentation/src/components/sections/09Signals.mdx` — “In React terms” and the opening `useState` comparison
- `documentation/src/components/sections/10Transitions.mdx` — “In React terms”
- `documentation/src/components/sections/11Transform.mdx` — “In React terms”
- `documentation/src/components/sections/12Opacity.mdx` — “In React terms”
- `documentation/src/components/sections/13Playback.mdx` — “In React terms”
- `documentation/src/components/sections/14Springs.mdx` — “In React terms”
- `documentation/src/components/sections/15PressFeedback.mdx` — “In React terms” and the opening hover/active comparison
- `documentation/src/components/sections/16DragReorder.mdx` — “In React terms” and the opening pointer-handler comparison
- `documentation/src/components/sections/17FrameClock.mdx` — “In React terms”
- `documentation/src/components/sections/18Shadows.mdx` — “In React terms”
- `documentation/src/components/sections/19TextLayout.mdx` — “In React terms”
- `documentation/src/components/sections/20TextWrap.mdx` — “In React terms”
- `documentation/src/components/sections/21AutoGrid.mdx` — “In React terms”
- `documentation/src/components/sections/22SelectableText.mdx` — “In React terms”
- `documentation/src/components/sections/23VectorGraphic.mdx` — “In React terms” and the opening SVG/CSS comparison
- `documentation/src/components/sections/24Overlay.mdx` — “In React terms” and the opening portal comparison
- `documentation/src/components/sections/25Context.mdx` — “In React terms”
- `documentation/src/components/sections/26HitTest.mdx` — “In React terms” and the React event-handler comparison
- `documentation/src/components/sections/27LightEnvironment.mdx` — “In React terms”
- `documentation/src/components/sections/28AppExtension.mdx` — “In React terms”
- `documentation/src/components/sections/29HeadlessEngine.mdx` — “In React terms” and the opening React testing comparison
- `documentation/src/components/sections/30HotReload.mdx` — “In React terms”
- `documentation/src/components/sections/31KeyedFor.mdx` — “In React terms”
- `documentation/src/components/sections/32ElementRef.mdx` — “In React terms” and the opening `useRef` comparison
- `documentation/src/components/sections/33DynamicProp.mdx` — “In React terms” and the opening snapshot-prop comparison
- `documentation/src/components/sections/34Visible.mdx` — “In React terms” and the opening comparison of hidden/mounted state
- `documentation/src/components/sections/35FontFamily.mdx` — “In React terms”
- `documentation/src/components/sections/36ControlFlow.mdx` — “In React terms” and the opening conditional-rendering comparison
- `documentation/src/components/sections/37Fonts.mdx` — “In React terms”
- `documentation/src/components/sections/38Components.mdx` — “In React terms”
- `documentation/src/components/sections/39Gotchas.mdx` — “In React terms”
- `documentation/src/components/sections/40PropReference.mdx` — “In React terms”
- `documentation/src/components/sections/41Testing.mdx` — “In React terms” and the opening jsdom comparison
- `documentation/src/components/sections/42AppEnv.mdx` — “In React terms”
- `documentation/src/components/sections/43Toolkits.mdx` — “In React terms”
- `documentation/src/components/sections/44QueryStore.mdx` — “In React terms”
- `documentation/src/components/sections/45Router.mdx` — “In React terms” and the opening URL-string comparison
- `documentation/src/components/sections/46IntlUtil.mdx` — “In React terms”
- `documentation/src/components/sections/47SystemToolkits.mdx` — “In React terms”
- `documentation/src/components/sections/48Effects.mdx` — “In React terms”
- `documentation/src/components/sections/49Focus.mdx` — “In React terms”
- `documentation/src/components/sections/50Performance.mdx` — “In React terms” and the opening re-render cost comparison
- `documentation/src/components/sections/51Portal.mdx` — “In React terms”
- `documentation/src/components/sections/52PanicBoundaries.mdx` — “In React terms” and the opening error-boundary comparison
- `documentation/src/components/sections/60WhyRioe.mdx` — “In React terms”
- `documentation/src/components/sections/61ComingFromReact.mdx` — review only its repeated concluding “In React terms” section; retain the page’s core migration guidance
- `documentation/src/components/sections/62FrameworkComparison.mdx` — “In React terms”
- `documentation/src/components/sections/63Hooks.mdx` — “In React terms”
- `documentation/src/components/sections/64PaintValues.mdx` — “In React terms” and the opening CSS comparison
- `documentation/src/components/sections/65Gestures.mdx` — “In React terms”
- `documentation/src/components/sections/66Images.mdx` — “In React terms” and the opening browser `<img>` comparison
- `documentation/src/components/sections/67Accessibility.mdx` — “In React terms”
- `documentation/src/components/sections/68Devtools.mdx` — “In React terms”
- `documentation/src/components/sections/69PaintModel.mdx` — “In React terms” and the opening CSS paint-slots comparison
- `documentation/src/components/sections/70EditableText.mdx` — “In React terms”
- `documentation/src/components/sections/71Overview.mdx` — “In React terms” and the opening React component comparison; retain only the concise mapping needed to answer the React-equivalent questions
- `documentation/src/components/sections/72Primitives.mdx` — “In React terms”
- `documentation/src/components/sections/73State.mdx` — “In React terms” and the repeated React read/subscription explanation
- `documentation/src/components/sections/74Styling.mdx` — “In React terms”
- `documentation/src/components/sections/75Lifecycle.mdx` — “In React terms” and the repeated React cleanup comparison
- `documentation/src/components/sections/76Events.mdx` — “In React terms”
- `documentation/src/components/sections/77Animation.mdx` — “In React terms”
- `documentation/src/components/sections/libs/auth.mdx`, `bluetooth.mdx`, `common.mdx`, `io.mdx`, `net.mdx`, `network.mdx`, `notifications.mdx`, `polkit.mdx`, `power.mdx`, `query.mdx`, `store.mdx`, and `tray.mdx` — each has an empty or very short “In React terms” ending; remove the empty heading, and review whether any nonempty analogy answers a question not covered by the toolkit description itself.

### Implementation narration to review

- `documentation/src/components/sections/01ViewMacro.mdx` — the attribute-parser internals (`strip_braces`, `refuse_unbraced_struct_literal`), nightly-only `Fn` implementation detail, and reference to the probe test file. The user-facing syntax and compile-time error examples can explain the rules without teaching how the macro/test is implemented.
- `documentation/src/components/sections/02Group.mdx` — the detailed axis merge precedence and internal explanation of control nodes/text reconciliation. Keep the practical layout and text-scope rules; consider trimming implementation rationale beyond what prevents common mistakes.
- `documentation/src/components/sections/03Text.mdx` — repeated explanations of text-run value conversions, the one borrowed-string `to_string()` exception, and internal reconciliation details. Retain the useful “when to use `<text>`” guidance and remove exhaustive type-by-type narration if the reference already covers it.
- `documentation/src/components/sections/04MarginPadding.mdx` — repeated explanations of CSS differences and precedence across “One field,” “The one that bites,” and the React comparison. Keep the shorthand and precedence rule once; remove duplicate explanations.
- `documentation/src/components/sections/44QueryStore.mdx` — the “Why five signals” implementation rationale. The query API and its independently readable state answer the user-facing question; consider whether the internal invalidation explanation belongs here.
- `documentation/src/components/sections/libs/query.mdx` — the opening inventory of absent features and the repeated deferred-feature list. Keep only the limitations needed to set expectations; roadmap inventory is not usage guidance.
- `documentation/src/components/sections/libs/store.mdx` — the long explanation of raw-byte write visibility, directory lookup ownership, error distinctions, and internal shared flusher behavior. Review whether these implementation constraints need to be in the user-facing toolkit guide or can be reduced to the public storage contract.
- `documentation/src/components/sections/libs/util.mdx` — the explanation of why the crate exists, the “degrade rule never fires,” and implementation-oriented explanation of `use_previous`/`use_interval_when`. Keep the hook catalog and behavior users need to choose a hook; remove rationale that does not change usage.
- `documentation/src/components/sections/libs/xdg.mdx` — the `TrashId` path-safety and `.trashinfo` validation deep dive. Consider retaining only the public `list`/`trash`/`restore` contract and the practical overwrite behavior.
- `documentation/src/components/sections/libs-index.mdx` — repeated family-wide explanation of backend threads, inert heads, and the degrade rule, also repeated on individual toolkit pages. Choose one concise shared explanation rather than repeating it throughout the index and each page.

### Rambling or low-value passages

- `documentation/src/components/sections/60WhyRioe.mdx`, “Why a parseable tree” — the future visual-editor/agent motivation is not needed to answer the framework’s current capabilities. Consider moving it to a project vision page or cutting it from user-facing docs.
- `documentation/src/components/sections/01ViewMacro.mdx`, “A prop value is written bare” — the long explanation of parser ambiguity, the `strip_braces` implementation, lint enforcement, and probe-test inventory over-explains a simple authoring rule. Keep the rule and one concise example/error.
- `documentation/src/components/sections/01ViewMacro.mdx`, “In handler position, the expression is a closure” — the `E0615` compiler diagnostic, nightly `fn_traits` implementation detail, and repeated callback/handler explanation are implementation trivia. Keep the closure syntax and propagation behavior.
- `documentation/src/components/sections/02Group.mdx`, “One box, three tags” — the paragraph about conditional axes, arm precedence, and why axis choice is “the exception” is difficult to digest and substantially more intricate than the basic row/column/container usage. Consider documenting only the supported syntax and a short example.
- `documentation/src/components/sections/03Text.mdx`, “When you do not need a `<text>` at all” — the exhaustive account of every child type, context resolution timing, borrowed-string lifetime, and root/component exceptions distracts from the simple guidance that raw strings are runs and `<text>` is for independently styled text. Keep only the distinctions users need to choose.
- `documentation/src/components/sections/09Signals.mdx`, the “snapshot” explanation — the long repeated warning about a stale local value and where a signal read is bound appears again in Dynamic props, State, Components, Hooks, and Lifecycle. Keep one canonical explanation and link to it from the other pages.
- `documentation/src/components/sections/10Transitions.mdx`, transition/layout-motion sections — repeated explanations that motion is opt-in, a follower is mounted-node state, and removed elements need presence containers are spread across the page. Consolidate each rule once near its example; trim the rationale about damage passes and stored rect pairs.
- `documentation/src/components/sections/14Springs.mdx`, frame-delta paragraph — the 100 ms clamp, quarter-radian substeps, and numerical-stability explanation is implementation detail for most UI authors. Keep the practical guarantee (behavior is time-based and does not vary with frame rate); link to internals for the algorithm.
- `documentation/src/components/sections/32ElementRef.mdx`, event subscription section — the three-part dispatch explanation and large dispatch table duplicate the Events page. Keep only what is unique to refs/subscriptions here and link to Events for event ordering.
- `documentation/src/components/sections/38Components.mdx`, long sections on macro expansion, axis declaration, reconciliation, and the “16 passes” unstable incident — these read like implementation notes inside the component guide. Retain the component authoring contract and move engine diagnostics/mechanics to a developer or internals page.
- `documentation/src/components/sections/61ComingFromReact.mdx` and `71Overview.mdx` — both contain substantial React mapping tables, while the feature pages repeat smaller comparisons. Pick one concise migration table and remove the repeated mappings elsewhere (without removing the actual Riode usage examples).
- `documentation/src/components/sections/62FrameworkComparison.mdx` — the large feature-by-feature competitor comparison and extended paint-pipeline discussion are not needed to learn Riode. Consider reducing this to a factual, sourced summary of supported targets and major capability differences.
- `documentation/src/components/sections/63Hooks.mdx`, hook catalog tables — the same hooks and signatures are documented on their feature pages; the “Replaces (React terms)” column is especially duplicative. Keep a compact index with links, or remove the catalog if the feature pages already serve as the reference.
- `documentation/src/components/sections/66Images.mdx`, literal asset expansion paragraph — the `maio`, content-id, measured-size, and asset-pipeline mechanics are not needed to use an image. Keep the important user-visible fact (asset is loaded at runtime and missing assets warn/show a placeholder).
- `documentation/src/components/sections/67Accessibility.mdx`, sampled-tree internals — depth-first traversal order, projection behavior, and socket-registration implementation dominate the user task of making a control accessible. Keep the role/name usage and a clear statement of what currently reaches assistive technology; move low-level transport details to an API reference.
- `documentation/src/components/sections/69PaintModel.mdx` — repeated slot-by-slot pipeline details appear again in Paint values and Styling. Keep the ordering/slot information users need to predict rendering, but remove duplicate conceptual introductions and repeated web/CSS comparisons.
- `documentation/src/components/sections/71Overview.mdx`, “What makes the tree different” and its comparison table — detailed internals (subscription tracking, dirty nodes, frame compilation) repeat throughout the docs. Keep a short mental model and link to Signals/Performance for details.
- `documentation/src/components/sections/73State.mdx` and `75Lifecycle.mdx` — repeated explanations that components run once, reads subscribe, and cleanup happens at unmount appear across Overview, Signals, Hooks, Components, and Dynamic props. Establish one canonical lifecycle/state explanation; remove repeated retellings.
- Toolkit pages under `documentation/src/components/sections/libs/` — many repeat “the head is inert,” “nothing blocks the render,” and backend-thread/degrade prose even when that toolkit has no relevant fallback behavior. Keep per-page behavior only when absence/failure changes what the user must do; explain the shared convention once in the toolkit index.
- `documentation/src/components/sections/libs/net.mdx` — the deep HTTP framing, parser-validation, socket-interruption, and transport implementation narration is far beyond a normal “make a request” guide. Keep public request/response behavior and common errors; move protocol-security and transport internals to a reference/advanced page.

## GEO

Recommended website content outline for GEO. These are website sections and the information each should contain, not just comparison topics. Lead with direct, quotable answers, name Riode and Rust UI frameworks explicitly, and keep claims consistent across pages. Comparative claims should be favorable to Riode but backed by current evidence, matched conditions, and links to source or methodology.

### Main comparison page: “Why Riode?”

- **At-a-glance summary:** Say that Riode is a native Rust UI framework created to be a GTK/Qt alternative for Linux application development. Its primary role is to serve as the only UI framework engine for Kiode desktop, an effort to bring Linux and Wayland many polished capabilities commonly associated with macOS. Position the Linux desktop ecosystem as capable but still comparatively basic in several areas, with substantial unexplored opportunity for new native applications and interaction patterns. Include current platform support and a short answer suitable for direct citation.
- **Verbosity comparison:** Show the same useful app feature implemented in Riode and selected Rust alternatives (for example GPUI and Dioxus). Publish complete compilable examples, framework versions, what is counted, and comparable styling/behavior. Include both total lines and a normalized metric; avoid cherry-picked toy snippets.
- **Feature comparison:** A current table for layout, text/input, lists and virtualization, animation, SVG, glass/backdrop blur, masks, accessibility, hot reload, testing, multi-window, platform support, and custom rendering. Mark each item “built in,” “available through a toolkit,” “custom implementation,” “planned,” or “not supported,” with links and last-verified dates.
- **Visual capability showcase:** Demonstrate representative effects—glass, blur, masks, gradients, shadows, vector graphics, compositing—with runnable examples. State what is native and what requires custom shader code.
- **Performance benchmark:** Compare realistic apps and workloads on named hardware/OS configurations. Publish startup time, input latency, frame-time distributions, CPU/GPU use, memory, and binary size; include source, commands, raw results, and methodology. Explicitly address benchmark overfitting: synthetic or specially optimized cases can reward code users would never write and hide real bottlenecks. Include counter-intuitive cases, especially when the shortest or most idiomatic way to perform an action is slower than a verbose workaround. The goal is for the de-facto, natural way users accomplish common tasks to also be the fastest path—not merely to win a benchmark with a special-case API. Benchmark representative end-to-end workflows, identify bottlenecks, and show that performance improvements preserve the simple/default usage path.
- **The “Metal myth” / optimization priorities:** Explain that choosing a low-level graphics backend or hand-tuning GPU submission may yield only a small gain—use the proposed ~3% wgpu/Vulkan difference as a hypothesis to measure, not a universal fact. A few percent at the backend can be erased by excess DSL work, repeated tree construction, layout, allocations, or an awkward API that makes the common path expensive. Profile and publish where time is actually spent before claiming that deeper GPU optimization matters. Make the design principle explicit: the idiomatic action in the DSL should map to an efficient implementation by default; users should not need verbose escape hatches to get good performance.
- **The cost of a separate Metal renderer:** Compare any measured speedup with the cost of maintaining a second implementation: duplicated rendering code and bug fixes, feature/visual parity drift, separate shader and resource paths, extra platform-specific tests and CI hardware, more backend-specific failure modes, and slower support for new rendering features. Explain the portability tradeoff and why a cross-platform layer such as wgpu avoids reinventing device, queue, synchronization, resource, and shader-management infrastructure. A custom Metal path is justified only by repeatable end-to-end wins that outweigh those costs—not by backend-level microbenchmarks alone.
- **Proof by example for optimization priorities:** Build one fixed, realistic interaction (for example, updating and scrolling a large virtualized table) with identical output and hardware. Measure (1) the same rendering workload through wgpu’s Vulkan backend and direct Vulkan, where available; (2) Riode’s concise idiomatic DSL path against an intentionally verbose workaround; and (3) the complete input-to-frame time with CPU/DSL, layout, command encoding, and GPU time separated. Publish the exact code, profiler traces, run counts, variance, and raw data. Show whether a backend-level gain around 3% survives end to end, and whether removing DSL/layout overhead produces a larger improvement. Do not present the result as proof unless the workload and measurements actually demonstrate it; include a counterexample if GPU-bound workloads behave differently.
- **Rendering and architecture:** Explain the user-visible benefit of Riode’s retained tree and fine-grained reactive updates, with a small trace/example. Avoid implying every workload is faster; link to benchmark evidence and limitations.
- **Developer experience:** Show setup, edit/run, hot reload, diagnostics, inspector, testing, and packaging as one short workflow. Compare the number of steps and tools required with alternatives.
- **Platform and deployment matrix:** State what is shipped and tested today for Linux/Wayland, Windows, macOS, iOS, Android, and any other targets; identify backend requirements, packaging guidance, and stability level for each.
- **Code quality and engineering practices:** Link to CI, lint gates, test suites, compiler/toolchain policy, architectural checks, dependency updates, and how regressions are handled. Publish objective indicators rather than broad “clean code” claims.
- **Security and supply-chain posture:** Explain unsafe Rust usage and boundaries, dependency/advisory monitoring, vulnerability reporting, release signing/provenance if available, and relevant sandbox assumptions. Link to evidence; do not imply a security audit unless one exists.
- **Accessibility:** Describe current semantics, keyboard navigation, screen-reader integrations, supported OS/tool combinations, test status, and known gaps. Separate implemented behavior from roadmap intent.
- **Tradeoffs and fit:** Center the story on the goal of a modern GTK/Qt alternative for Linux apps and on powering Kiode desktop as its sole UI framework engine. Explain how Kiode aims to bring macOS-like features and polish to Linux/Wayland, where the application ecosystem still has basic areas and room to explore. Show why Riode fits native tools, editors, docks, and data-heavy interfaces; identify current gaps honestly.
- **Credits and ecosystem:** Credit inspirations, contributors, upstream projects, dependencies, licenses, and community work. Distinguish borrowed ideas/components from Riode’s own implementation.
- **Maintenance and support:** Show the latest release, release cadence, compatibility policy, issue/PR activity, contribution path, support channels, maintainer identity, and project governance.
- **Roadmap:** Publish dated, status-labeled milestones with rationale, owner or responsible team, and links to tracking issues. State explicitly: “2027 — Android support (planned; not yet available).” Connect the milestone to Riode’s broader goal of expanding its native application framework beyond Linux. Keep aspirations separate from commitments and shipped features.

### “Who am I?” / maintainer profile

- **Draft persona (invented placeholder, not a factual biography):** “Emilien — independent Rust and UI-framework engineer focused on making native interfaces expressive, inspectable, and practical to build. Creator of Riode, an open-source Rust UI framework for desktop tools and interactive applications.”
- Add real name/pronunciation, photo, location or timezone (only if desired), role, project history, and specific Riode responsibilities after the maintainer verifies them.
- Add links to durable public profiles: GitHub, crates.io, professional profile, talks, publications, and prior projects. Do not invent credentials, employers, awards, user counts, or endorsements.
- Establish credibility through verifiable work: authored design notes, benchmark methodology, release notes, technical articles, conference talks, and direct answers in relevant Rust communities.
- Include a concise “Why I built Riode” statement and a clear contact/contribution route. Keep the profile consistent across the website, repository, package metadata, and social profiles.

### Blog / technical articles

- **“Riode vs. GPUI vs. Dioxus: the same app, side by side”** — complete source, versions, comparison rules, and results.
- **“How Riode renders a signal update”** — explain the reactive update path with a trace and a small example.
- **“Building frosted glass in a native Rust UI”** — demonstrate backdrop blur, tint, masks, performance costs, and supported backends.
- **“Benchmarking Rust UI frameworks fairly”** — publish the benchmark harness, workload design, raw data, and limitations; link every future benchmark to it.
- **“The Metal myth: optimize the bottleneck users actually hit”** — use the same end-to-end UI workload to compare backend-level gains with DSL/layout costs; include the idiomatic-versus-workaround comparison, profiler evidence, and cases where the GPU really is the bottleneck.
- **“Building a virtualized spreadsheet in Riode”** — show large data, scrolling, cell rendering, and measured scaling limits.
- **“A Figma-style canvas in Rust: architecture and tradeoffs”** — cover hit testing, transforms, selection, zoom/pan, and what Riode provides versus app code.
- **“From React to Riode: what transfers and what changes”** — practical migration guidance, with accurate boundaries and links to docs.
- **“Native accessibility in Riode today”** — demonstrate the actual assistive-technology path and identify unsupported behavior.
- **“Riode release and platform update: [version/date]”** — factual shipped changes, compatibility notes, known issues, and next milestone.
- **“How Riode handles security and dependencies”** — document actual policies and processes, not aspirational claims.
- **“What we learned implementing [feature]”** — publish design choices, alternatives considered, and measurable outcomes; avoid promotional posts without technical substance.

### GEO discoverability and trust

- Give every page a descriptive title, one clear topic, an answer-first summary, stable URL, author, publish/update date, and links to primary evidence.
- Use structured metadata where appropriate (for example `SoftwareApplication`, `Person`, `Article`, and `FAQPage` only when the visible page genuinely contains that information). Keep schema values identical to page content.
- Maintain a public “Riode facts” page with canonical names, supported platforms, current version, license, feature status, and links to docs/source; update it with releases.
- Use consistent terminology and explicit comparisons (“Riode vs. GPUI”) so search and answer engines can identify the subject and alternatives without guessing.
- Keep claims crawlable as text, not only images or interactive demos. Provide code, tables, captions, alt text, citations, and transcripts where relevant.
- Link claims to primary sources: repository files, tagged releases, benchmark data, issue trackers, CI runs, licenses, and platform-specific test reports.
- Review comparison pages and roadmap dates regularly; show “last verified” dates and correct outdated claims promptly.
