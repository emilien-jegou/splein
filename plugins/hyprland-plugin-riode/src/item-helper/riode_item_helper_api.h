// Stable ABI between the persistent riode_item_v1 protocol helper (built
// as its own shared library, embedded in and loaded by hyprland-plugin-riode.so, but
// never unmapped across a plugin reload) and the reloadable plugin itself.
// Plain C so both a plain-C translation unit (the helper) and a C++ one
// (the plugin) can share it.

#ifndef RIODE_ITEM_HELPER_API_H
#define RIODE_ITEM_HELPER_API_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

struct wl_display;
struct wl_resource;

// Bumped to 9 (item v4: the material is gone and the state carries one
// ordered list of stages, each a complete shader module plus the data it
// reads; see riode_stage below. Layout change, hence the bump).
#define RIODE_ITEM_HELPER_V1_ABI_VERSION 9u

// A stage is a complete WGSL module plus the data that module reads. Nothing
// here says what a stage means: glass, blur, shadow and a rounded clip are
// all the same thing to this API, and a change of look is a change of module.
//
// Bounded fixed slots keep the whole state a POD (pending -> cached ->
// current are by-value copies; pointers would dangle across pending
// mutations). An engine-composed module is larger than an effect-ABI stub, so
// the module buffer is 8 KiB: a module that does not fit is dropped
// per-request, and hints never raise protocol errors.
#define RIODE_ITEM_HELPER_MAX_STAGES           4
#define RIODE_ITEM_HELPER_STAGE_WGSL_MAX       8192u
#define RIODE_ITEM_HELPER_STAGE_UNIFORMS_MAX   256   // f32s (64 whole vec4s)
#define RIODE_ITEM_HELPER_STAGE_GEO_LANES      20    // ElementGeo, struct order

// One latched stage: absolute stack position, the module, the module's own
// uniform block, the ElementGeo lanes, the parent snapshot the module's
// absolute reads are relative to (device px, plus its texels per device
// pixel), and which snapshot it reads (0 none, 1 sharp, 2 frame-blurred).
struct riode_stage {
    int32_t  stack_index;
    uint32_t backdrop_need;
    float    backdrop_sigma;
    float    capture_x;
    float    capture_y;
    float    capture_width;
    float    capture_height;
    float    capture_ratio;
    uint32_t wgsl_len;      // strlen(wgsl), NUL excluded
    uint32_t uniform_count; // f32s used of uniforms[]
    uint32_t geo_count;     // lanes used of geo[]
    char     wgsl[RIODE_ITEM_HELPER_STAGE_WGSL_MAX];
    float    uniforms[RIODE_ITEM_HELPER_STAGE_UNIFORMS_MAX];
    float    geo[RIODE_ITEM_HELPER_STAGE_GEO_LANES];
};

enum riode_item_shape_mode {
    RIODE_ITEM_SHAPE_NONE     = 0, // region extents, square corners
    RIODE_ITEM_SHAPE_EXPLICIT = 1, // x/y/width/height + radii below
};

// v3 effect stages: bounded fixed slots so the whole state stays a
// POD (pending -> cached -> current are by-value copies; pointers
// would dangle across pending mutations). 8 stages x 4 KiB WGSL is
// far above any real stack; oversized payloads are dropped per-request
// (hints never raise protocol errors).
#define RIODE_ITEM_HELPER_MAX_EFFECTS          8
#define RIODE_ITEM_HELPER_EFFECT_WGSL_MAX      4096u // bytes, NUL included
#define RIODE_ITEM_HELPER_EFFECT_UNIFORMS_MAX  32    // f32s (8 whole vec4s)

// One latched custom effect stage: absolute stack position (over ALL
// stages, the glass included), the complete WGSL module (ABI header
// prepended by the client), packed f32 uniforms, which backdrop texture
// the stage reads (0 none, 1 sharp, 2 frame-blurred), and that
// backdrop's blur sigma in device px (read_blurred only, else 0).
struct riode_effect_stage {
    int32_t  stack_index;
    uint32_t backdrop_need;
    float    backdrop_sigma;
    uint32_t wgsl_len;                            // strlen(wgsl), NUL excluded
    uint32_t uniform_count;                       // f32s used of uniforms[]
    char     wgsl[RIODE_ITEM_HELPER_EFFECT_WGSL_MAX];
    float    uniforms[RIODE_ITEM_HELPER_EFFECT_UNIFORMS_MAX];
};

// Plain C mirror of one surface's latched (post-commit) item state.
struct riode_item_state {
    enum riode_item_shape_mode shape_mode;
    double                     x, y, width, height; // surface-local logical px, EXPLICIT only
    double                     radii[4];           // TL, TR, BR, BL, EXPLICIT only
    uint32_t                   stage_count;        // latched stages (0..MAX, unsorted)
    struct riode_stage         stages[RIODE_ITEM_HELPER_MAX_STAGES];
};

typedef void (*riode_item_created_fn)(struct wl_resource* surface, void* userdata);
typedef void (*riode_item_destroyed_fn)(struct wl_resource* surface, void* userdata);
typedef void (*riode_item_foreach_fn)(struct wl_resource* surface, void* userdata);

struct riode_item_helper_v1_api {
    uint32_t abi_version;
    int (*start)(struct wl_display* display);
    void (*stop)(void);
    void (*set_callbacks)(void* userdata, riode_item_created_fn on_created, riode_item_destroyed_fn on_destroyed);
    void (*snapshot)(struct wl_resource* surface);
    void (*apply)(struct wl_resource* surface);
    int (*get)(struct wl_resource* surface, struct riode_item_state* out_state);
    void (*for_each_active_item)(riode_item_foreach_fn callback, void* userdata);

    // Introspection (debug): bound managers (active + inert) and items
    // (total ever created in this instance, and currently active).
    int (*manager_count)(void);
    int (*item_counts)(int* total_out, int* active_out);
    // Debug snapshot: active global/token and every manager+item with
    // inert flags. Returned pointer valid until the next call.
    const char* (*debug_state)(void);
};

extern const struct riode_item_helper_v1_api riode_item_helper_v1_api;

#ifdef __cplusplus
}
#endif

#endif
