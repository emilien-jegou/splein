#pragma once

// riode_item_v1 transport on the plugin side: loads the persistent helper,
// advances item state on surface precommit/commit, and exposes latched
// state for rendering and `riode status`.
//
// The helper owns all protocol objects; this module only shuttles surface
// lifetimes (listeners) and reads snapshots.

#include <hyprland/src/plugins/PluginAPI.hpp>

#include "item-helper/riode_item_helper_api.h"

#include <string>
#include <vector>

namespace ItemHints {

struct ItemInfo {
    // One latched stage: a complete shader module plus the data it reads. Owned copies of the
    // helper's POD slots — the helper is a different translation unit and may be reloaded under a
    // newer generation, so nothing here points into it.
    struct Stage {
        int32_t            stack_index = 0;    // absolute, bottom to top
        uint32_t           backdrop_need = 0;   // 0 none, 1 sharp, 2 frame-blurred
        float              backdrop_sigma = 0.0f; // ReadBlurred sigma, device px
        std::vector<float> geo;                // ElementGeo lanes, struct order
        float              capture_x = 0.0f;   // parent snapshot region, device px
        float              capture_y = 0.0f;
        float              capture_width = 0.0f;
        float              capture_height = 0.0f;
        float              capture_ratio = 1.0f; // snapshot texels per device pixel
        std::string        wgsl;               // the complete module, verbatim
        std::vector<float> uniforms;           // the module's uniform block
    };
    // "none" or "x,y,wxh r1,r2,r3,r4"
    std::string shape;
    // The latched stage stack, as the client sent it (unsorted; the executor sorts by index).
    std::vector<Stage> stages;
};

/// Loads (or adopts) the helper and starts its global. False = protocol
/// unavailable; blur keeps working, hints stay empty.
bool init(HANDLE handle);
/// Detaches callbacks and stops the helper's global. Safe when not inited.
void shutdown(HANDLE handle);
/// True while the helper API is loaded (regardless of items).
bool live();
/// Machine-readable init failure stage: "ok", "adopted", "memfd", "write",
/// "dlopen:<err>", "symbol", "abi", "start".
std::string initState();
/// Debug introspection: bound managers, total items, active items.
void counts(int& managers, int& total, int& active);
/// Debug snapshot of the helper's tables (global/token/managers/items).
std::string debugState();
/// Machine-readable init path (ok/adopted/fresh vs memfd/write/dlopen/symbol/start).
std::string initState();
/// Which helper instance was picked up (adopted-resident vs fresh-blob,
/// plus rejected ABI versions seen along the way).
std::string loadDetail();
/// Attaches snapshot/apply listeners to a surface resource once.
void ensureTracked(struct wl_resource* surface);
/// Parses the shape hint (`x,y,wxh r1,r2,r3,r4`, surface-local logical px). False when the
/// client declared none — the caller falls back to the region's own extents.
bool parseShape(const std::string& shape, float& x, float& y, float& w, float& h, float radii[4]);
/// Clamps radii the way CSS does when neighbouring corners would overlap.
void clampRadii(float radii[4], float w, float h);
/// Latched state for one surface; false when it has no active item.
bool get(struct wl_resource* surface, ItemInfo& infoOut);
/// All currently active items (for status).
std::vector<ItemInfo> activeItems();

} // namespace ItemHints
