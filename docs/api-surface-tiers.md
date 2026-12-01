# API surface tiers

This document names the intended import paths without removing compatibility
re-exports. It is a migration guide, not a promise that every current public
module is equally stable.

## Application authoring

Applications should depend on the `riode` facade. Prefer:

- `riode::prelude` for the common authoring vocabulary;
- `riode::App::config()` for application setup;
- `riode::dsl` for element composition and providers;
- `riode::foundation` for shared values such as `Color`, `Key`, `Sizing`,
  geometry, and image-fit choices;
- `riode::image`, `riode::text`, and `riode::group` for built-in element
  domains; scroll widgets are available from `riode::prelude` or
  `riode_elements::scroll`.

These are the supported, discoverable application paths. The facade may
re-export domain-owned items to keep application code cohesive.

## Library integration

Crate consumers integrating a single domain should use its owning crate:

| Domain | Canonical surface |
| --- | --- |
| Runtime, scene, layout, and shared values | `riode_core::prelude`, `riode_core::dsl`, `riode_core::foundation`, `riode_core::scene` |
| Built-in elements | `riode_elements::{group, image, scroll, svg, text}` and the element-specific module APIs |
| Input/focus behavior | `riode_input` |
| GPU backend | `riode_engine_wgpu` |
| Maio-backed image artifact loading | `riode_image_assets::{load_asset, ImageProcessor}` |

Element and input crates do not re-export broad core namespaces. Import runtime
types through `riode_core` or the application facade rather than relying on
transitive element/input paths.
Domain-specific contracts remain re-exported where they belong in element
APIs, such as group child segments and text caret/font types.

## Stability and implementation paths

- **Authoring vocabulary:** `riode::prelude`, facade domain modules, and core
  foundation values are the preferred user-facing paths.
- **Engine contracts:** scene payloads, layout contracts, invalidation, pass,
  layer, mask, and snapshot types are public for backend and integration
  authors. Their owning modules are canonical; foundation-root re-exports are
  retained for compatibility.
- **Runtime implementation:** `internal`, `hot_reload`, and low-level runtime
  modules expose implementation or extension contracts. They are not general
  application-authoring APIs; generated macros may rely on hidden portions.
  The facade's `__elements` and `__primitives` re-exports are hidden generated
  code contracts, not application APIs.

Before removing other compatibility re-exports, search workspace and
downstream consumers, provide a migration path where practical, and add a
compile probe at the affected public boundary.

The in-workspace/examples search found no direct use of the broad
`riode_elements` or `riode_input` re-exported core namespaces. Macro output is
rewritten to the resolved facade or core crate path, and the element/input
crates no longer depend on self-aliases or broad core re-exports for expansion.
