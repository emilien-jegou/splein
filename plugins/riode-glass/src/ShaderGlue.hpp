#pragma once

// Custom effect stages (v3 wire): the embedded WGSL→GLSL glue plus the
// per-module GL program cache.
//
// The glue cdylib (plugins/riode-shader-glue, pure Rust/naga, never
// linked into this plugin) rides inside riode-glass.so as a blob, is
// written to a memfd and dlopen'd with RTLD_NODELETE — the exact
// item-helper pattern, so a plugin reload cannot orphan it.
//
// programFor() turns one complete wire module (client-prepended effect
// ABI + the stage's apply + the glue's fs_main entry) into a linked
// CShader, reflectively bound:
//   unit 0 = previous stage image (input), unit 1 = backdrop,
//   unit 2 = sharp parent snapshot, buffer slot 0 = CustomUniforms.
// Failures (transpile, compile, link, unrecognized bindings) are
// CACHED per module hash and logged once — no-fallback: an unsupported
// stage renders no effect, loudly.

#include <hyprland/src/plugins/PluginAPI.hpp>
#include <hyprland/src/render/Shader.hpp>

#include <cstdint>
#include <string>

namespace ShaderGlue {

/// Post-link binding layout of one stage program (naga glsl-out names).
///
/// A stage is the client's own composed module, so the layout it declares is the engine's: the
/// geometry group (ortho + ElementGeo), the texture group (content, backdrop, one sampler) and,
/// when the module has one, its own uniform block. Nothing here interprets a module — it binds
/// what the module declares.
struct StageBindings {
    int locContent = -1;   // _group_1_binding_0_fs -> texture unit 0
    int locBackdrop = -1;  // _group_1_binding_1_fs -> texture unit 1
    int locSampler = -1;   // the module's sampler uniform -> unit 0
    int blockOrtho = -1;   // the ortho block        -> binding point 0
    int blockGeo = -1;     // ElementGeo             -> binding point 1
    int blockStage = -1;   // the module's own block -> binding point 2
    // false when the module failed (cached; logged once per hash).
    bool valid = false;
};

/// One linked stage program with its cached layout.
struct StageProgram {
    SP<CShader>  shader; // null = failed
    StageBindings bindingsValue{};
};

/// Loads the embedded glue (idempotent). False = custom stages render
/// nothing; `initState()` explains why. On false the plugin
/// notification has already been posted.
bool init(HANDLE handle);
/// Machine-readable load state: "ok", "fresh", "adopted", "memfd",
/// "write", "dlopen:<err>", "symbol", "abi", "no-glue".
std::string initState();
/// Human detail: path taken + rejected ABI versions + blob size.
std::string loadDetail();

/// Cached program for one complete wire module (both success and
/// failure stick to its hash).
StageProgram programFor(const std::string& wgsl);

/// Status counters (hyprctl riode status JSON).
uint64_t stagePrograms(); // linked since load
uint64_t stageFailures(); // failed transpile/compile/link/reflection

} // namespace ShaderGlue
