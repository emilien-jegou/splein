// See ShaderGlue.hpp.

#include "Format.hpp"
#include "ShaderGlue.hpp"
#include "GlassBlur.hpp"

#include <hyprland/src/plugins/PluginAPI.hpp>
#include <hyprland/src/render/Shader.hpp>

#include <dlfcn.h>
#include <sstream>
#include <fcntl.h>
#include <cstdlib>
#include <cstring>
#include <elf.h>
#include <link.h>
#include <sys/mman.h>
#include <unistd.h>
#include <unordered_map>
#include <vector>

namespace {

extern "C" {
extern const unsigned char riodeShaderGlueBlobStart[];
extern const unsigned char riodeShaderGlueBlobEnd[];
}

// C mirror of plugins/riode-shader-glue's exported struct (the ABI
// check guards the layout; the glue crate owns the definition).
struct SGlueApi {
    uint32_t abi_version;
    int (*transpile)(const char* wgsl, char* glslBuf, size_t glslCap, char* errBuf, size_t errCap);
};

constexpr uint32_t GLUE_ABI_WANT = 1;
constexpr const char* GLUE_API_SYMBOL = "riode_shader_glue_v1_api";

/// Resolve one exported DATA symbol in a freshly dlopen'd object by
/// walking its link map (DT_SYMTAB/DT_STRTAB/DT_GNU_HASH) instead of
/// dlsym().
///
/// Why not dlsym: in the compositor, dlsym on the memfd'd blob reported
/// "undefined symbol: riode_shader_glue_v1_api" even though the blob
/// exports it (verified offline: byte-identical blob, `nm -D` shows the
/// symbol, dlsym finds it there). The loader's name lookup is not
/// something the plugin should depend on; the dynamic section of the
/// LOADED image is unambiguous.
///
/// Returns the symbol's runtime address, or nullptr.
const void* resolveExported(void* handle, const char* name) {
    struct link_map* lm = nullptr;
    if (dlinfo(handle, RTLD_DI_LINKMAP, &lm) != 0 || !lm || !lm->l_ld)
        return nullptr;

    const Elf64_Dyn* dyn = lm->l_ld;
    const Elf64_Sym* symtab = nullptr;
    const char* strtab = nullptr;
    const uint32_t* gnuHash = nullptr;
    size_t syment = sizeof(Elf64_Sym);
    size_t strsz = 0;
    for (; dyn->d_tag != DT_NULL; ++dyn) {
        switch (dyn->d_tag) {
            case DT_SYMTAB: symtab = reinterpret_cast<const Elf64_Sym*>(dyn->d_un.d_ptr); break;
            case DT_STRTAB: strtab = reinterpret_cast<const char*>(dyn->d_un.d_ptr); break;
            case DT_STRSZ: strsz = static_cast<size_t>(dyn->d_un.d_val); break;
            case DT_SYMENT: syment = static_cast<size_t>(dyn->d_un.d_val); break;
            case DT_GNU_HASH: gnuHash = reinterpret_cast<const uint32_t*>(dyn->d_un.d_ptr); break;
            default: break;
        }
    }
    if (!symtab || !strtab || syment == 0 || !gnuHash || syment < sizeof(Elf64_Sym))
        return nullptr;

    // GNU_HASH bounds the exported range: `symoffset` is the first
    // exported index, and the highest bucket's chain ends at the last
    // one (a chain entry with LSB 1 terminates its chain).
    const uint32_t nbuckets = gnuHash[0];
    const uint32_t symoffset = gnuHash[1];
    const uint32_t bloomSize = gnuHash[2];
    const uint64_t* bloom = reinterpret_cast<const uint64_t*>(&gnuHash[4]);
    const uint32_t* buckets = reinterpret_cast<const uint32_t*>(&bloom[bloomSize]);
    const uint32_t* chain = &buckets[nbuckets];
    uint32_t last = symoffset;
    for (uint32_t i = 0; i < nbuckets; ++i) {
        if (buckets[i] < symoffset)
            continue;
        uint32_t idx = buckets[i];
        while (!(chain[idx - symoffset] & 1u))
            ++idx;
        if (idx > last)
            last = idx;
    }
    // Defensive bounds: never walk more than a sane number of symbols,
    // and never read past the string table.
    if (last < symoffset || last - symoffset > 65536u)
        return nullptr;

    for (uint32_t i = symoffset; i <= last; ++i) {
        const Elf64_Sym& sym = symtab[i];
        if (strsz && sym.st_name >= strsz)
            continue;
        if (std::strcmp(strtab + sym.st_name, name) != 0)
            continue;
        // Shared objects map vaddr 0 at the load base: runtime = base +
        // symbol value.
        return reinterpret_cast<const void*>(static_cast<uintptr_t>(lm->l_addr + sym.st_value));
    }
    return nullptr;
}

/// Name and mapped size of a loaded object (diagnostics: a size that
/// differs from the blob we wrote means the wrong file was loaded).
std::string objectInfo(void* handle) {
    struct link_map* lm = nullptr;
    if (dlinfo(handle, RTLD_DI_LINKMAP, &lm) != 0 || !lm)
        return "object=?";
    // Program headers via dlinfo (link_map's own l_phnum/l_phdr are
    // not exposed by this glibc); the table ends with a PT_NULL entry.
    const Elf64_Phdr* phdr = nullptr;
    size_t mapped = 0;
    if (dlinfo(handle, RTLD_DI_PHDR, &phdr) == 0 && phdr) {
        for (int i = 0; i < 256; ++i) {
            if (phdr[i].p_type == PT_NULL)
                break;
            if (phdr[i].p_type == PT_LOAD)
                mapped += static_cast<size_t>(phdr[i].p_memsz);
        }
    }
    return rfmt::format("object={} mapped={}", lm->l_name ? lm->l_name : "?", mapped);
}

// GLSL from a 4 KiB WGSL module (+ 1.5 KiB ABI) is a few times larger;
// 64 KiB covers any legal wire payload (helper caps WGSL at 4 KiB).
constexpr size_t GLSL_CAP = 64 * 1024;
constexpr size_t ERR_CAP = 512;

const SGlueApi* g_glue = nullptr;
std::string      g_initState = "pending";
std::string      g_loadDetail = "none";
uint64_t         g_stagePrograms = 0;
uint64_t         g_stageFailures = 0;

bool loadGlue(HANDLE handle) {
    (void)handle; // no notification from the loader: it runs inside PLUGIN_INIT
    // Fresh-first, adopt as fallback — the item helper's generation
    // discipline (RTLD_NODELETE residents can never unload, so a stale
    // generation must not serve a newer plugin while the fresh blob works).
    bool freshOk = false;
    {
        const auto blobSize = static_cast<size_t>(riodeShaderGlueBlobEnd - riodeShaderGlueBlobStart);
        if (blobSize >= 1000) {
            // Unique memfd name AND a kept-open fd: glibc's dlopen
            // de-duplicates by PATH STRING, and a closed fd lets the
            // number be recycled — the next loader would then get the
            // PREVIOUS object back (stale blob, missing symbol). Both
            // are closed off here: unique name, fd stays open.
            static unsigned g_blobSeq = 0;
            char blobName[64];
            std::snprintf(blobName, sizeof(blobName), "riode-shader-glue-%d-%u", (int)getpid(), g_blobSeq++);
            int fd = memfd_create(blobName, MFD_CLOEXEC);
            if (fd >= 0) {
                auto* data = reinterpret_cast<const char*>(riodeShaderGlueBlobStart);
                size_t written = 0;
                while (written < blobSize) {
                    ssize_t n = write(fd, data + written, blobSize - written);
                    if (n <= 0)
                        break;
                    written += static_cast<size_t>(n);
                }
                if (written == blobSize) {
                    const auto fdPath = rfmt::format("/proc/self/fd/{}", fd);
                    dlerror();
                    if (void* h = dlopen(fdPath.c_str(), RTLD_NOW | RTLD_GLOBAL | RTLD_NODELETE)) {
                        // Resolve through the link map (see
                        // resolveExported): dlsym is not dependable here.
                        const auto* fresh = static_cast<const SGlueApi*>(resolveExported(h, GLUE_API_SYMBOL));
                        if (fresh) {
                            if (fresh->abi_version == GLUE_ABI_WANT) {
                                g_glue = fresh;
                                g_loadDetail = rfmt::format("fresh-blob api={} transpile={} bytes={} {}",
                                                           (const void*)g_glue, (void*)g_glue->transpile, blobSize,
                                                           objectInfo(h));
                                freshOk = true;
                            } else {
                                g_loadDetail = rfmt::format("fresh-blob-abi-mismatch={} (want {}) bytes={} {}",
                                                           fresh->abi_version, GLUE_ABI_WANT, blobSize, objectInfo(h));
                            }
                        } else {
                            const char* err = dlerror();
                            g_loadDetail = rfmt::format("fresh-symbol-missing:{} bytes={} {}", GLUE_API_SYMBOL, blobSize,
                                                       objectInfo(h));
                            if (err)
                                g_loadDetail += rfmt::format(" (dlerror: {})", err);
                        }
                    } else {
                        const char* err = dlerror();
                        g_loadDetail = rfmt::format("fresh-dlopen-failed:{}", err ? err : "?");
                    }
                } else {
                    g_loadDetail = rfmt::format("fresh-write-short={}/{}", written, blobSize);
                }
                // NOTE: the fd is intentionally NOT closed: the
                // /proc/self/fd path must stay unique for this object
                // (see the memfd name comment above). One fd per
                // plugin load is the price; the plugin loads once.
            } else {
                g_loadDetail = "fresh-memfd-failed";
            }
        } else {
            g_loadDetail = rfmt::format("fresh-blob-too-small={}", blobSize);
        }
        if (freshOk) {
            g_initState = "fresh";
            return true;
        }
    }

    if (void* adopted = dlsym(RTLD_DEFAULT, "riode_shader_glue_v1_api")) {
        g_glue = static_cast<const SGlueApi*>(adopted);
        if (g_glue && g_glue->abi_version == GLUE_ABI_WANT) {
            g_initState = "adopted";
            g_loadDetail = rfmt::format("adopted-resident api={} (fresh failed: {})", (void*)g_glue, g_loadDetail);
            return true;
        }
        g_loadDetail += rfmt::format(" | adopt-rejected-abi-{}", g_glue ? g_glue->abi_version : 9999);
        g_glue = nullptr;
    } else {
        g_loadDetail += " | adopt-no-resident";
    }

    g_initState = "no-glue";
    // No notification from here: this runs inside PLUGIN_INIT, and
    // posting a Hyprland notification that early is not worth the risk.
    // The failure stays loud — the plugin log line and the status JSON
    // (glue_init / glue_load) both name it.
    return false;
}

// FNV-1a over the complete wire module: the cache key. Success and
// failure both stick to it, so a broken stage logs once, not per frame.
uint64_t fnv1a(const std::string& s) {
    uint64_t h = 1469598103934665603ull;
    for (unsigned char c : s) {
        h ^= c;
        h *= 1099511628211ull;
    }
    return h;
}

// The vertex program is *derived from the module*, not written next to it.
//
// naga's GLSL backend declares an entry point's varyings as `smooth in <type> _vs2fs_location<N>;`
// and GLSL ES 3.00 matches varyings **by name**, not by location — so a fixed vertex shader would
// have to guess those names and would break the moment a module declares a different set. This
// reads the declarations out of the fragment source and writes exactly them:
//
//   vec4  -> the quad's colour (what the composition epilogue fades by)
//   vec2  -> the fragment's device position in this box, which is what every absolute read uses
//
// Any other varying is a module this executor has no meaning for, and the stage is refused.
//
// The space is stated here, once: device pixels of *this* box, `y` rising with the GL row, which
// is the space of the snapshot bound on texture units 0 and 1 — so a module's
// `capture_uv(device)` reaches the texel its author meant.
struct Varying {
    std::string type;
    std::string name;
};

std::vector<Varying> entryVaryings(const std::string& glsl) {
    std::vector<Varying> out;
    const std::string   tag = "smooth in ";
    size_t              at = 0;
    while ((at = glsl.find(tag, at)) != std::string::npos) {
        const size_t start = at + tag.size();
        const size_t end = glsl.find(';', start);
        if (end == std::string::npos)
            break;
        std::istringstream decl(glsl.substr(start, end - start));
        Varying            varying;
        if (decl >> varying.type >> varying.name) {
            // Array and block qualifiers have no place in a varying this executor feeds.
            if (!varying.name.empty() && varying.name.back() != ']')
                out.push_back(std::move(varying));
        }
        at = end;
    }
    return out;
}

std::string vertexFor(const std::vector<Varying>& varyings) {
    std::string source = "#version 300 es\n"
                         "layout(location = 0) in vec2 pos;\n"
                         "layout(location = 1) in vec2 uvIn;\n"
                         "uniform mat3 proj;\n"
                         "uniform vec2 boxSize;\n";
    for (const auto& varying : varyings)
        source += "out " + varying.type + " " + varying.name + ";\n";
    source += "void main() {\n"
              "    vec3 p = proj * vec3(pos, 1.0);\n"
              "    gl_Position = vec4(p.xy, 0.0, 1.0);\n";
    for (const auto& varying : varyings) {
        if (varying.type == "vec4")
            source += "    " + varying.name + " = vec4(1.0);\n";
        else
            source += "    " + varying.name + " = uvIn * boxSize;\n";
    }
    source += "}\n";
    return source;
}

// Per-program binding layout (draw code reads it off the StageProgram).// Per-program binding layout (draw code reads it off the StageProgram).
using SBindings = ShaderGlue::StageBindings;
std::unordered_map<GLuint, SBindings> g_bindings;

// Post-link reflection. The names are the contract between this file and the glue crate's
// pinned naga version: module-scope bindings materialize as `_group_<G>_binding_<N>_fs` and
// uniform blocks keep the struct name they were declared with.
//
// A stage is the client's own composed module, so the layout is the engine's:
//   group 0 binding 0  ortho        (4 floats)      -> block, binding point 0
//   group 0 binding 1  ElementGeo   (20 floats)     -> block, binding point 1
//   group 1 binding 0  content      (texture)       -> unit 0
//   group 1 binding 1  backdrop     (texture)       -> unit 1
//   group 1 binding 2  sampler                      -> unit 0
//   any other block                                 -> binding point 2
// A module that declares fewer binds fewer; anything whose role cannot be named fails the
// stage, because a silent misbind samples the wrong texture without raising a GL error.
//
// glUniform* targets the CURRENT program on ES 3.0 (no glProgramUniform*): bind for the
// duration of the reflection, restore after — this runs mid-frame on first compile.
bool reflect(GLuint prog) {
    GLint prevProgram = 0;
    glGetIntegerv(GL_CURRENT_PROGRAM, &prevProgram);
    glUseProgram(prog);
    auto restore = [&] {
        glUseProgram(prevProgram);
    };
    SBindings b;
    // Uniform blocks first: their roles decide the binding points, and block members are what
    // the active-uniform loop below sees.
    std::vector<GLint> genericBlocks;
    GLint              nBlocks = 0;
    glGetProgramiv(prog, GL_ACTIVE_UNIFORM_BLOCKS, &nBlocks);
    char name[256];
    for (GLint bi = 0; bi < nBlocks; ++bi) {
        GLsizei len = 0;
        glGetActiveUniformBlockName(prog, static_cast<GLuint>(bi), sizeof(name), &len, name);
        if (len <= 0)
            continue;
        const std::string block(name, static_cast<size_t>(len));
        if (block.find("ElementGeo") != std::string::npos) {
            b.blockGeo = bi;
            glUniformBlockBinding(prog, static_cast<GLuint>(bi), 1);
        } else if (block.find("Ortho") != std::string::npos) {
            b.blockOrtho = bi;
            glUniformBlockBinding(prog, static_cast<GLuint>(bi), 0);
        } else {
            genericBlocks.push_back(bi);
        }
    }
    if (genericBlocks.size() > 1) {
        GlassBlur::logLine(
            rfmt::format("[hyprland-plugin-riode] shader-glue: {} unrecognized uniform blocks — stage refused", genericBlocks.size()));
        restore();
        return false;
    }
    if (genericBlocks.size() == 1) {
        b.blockStage = genericBlocks[0];
        glUniformBlockBinding(prog, static_cast<GLuint>(b.blockStage), 2);
    }

    GLint nUniforms = 0;
    glGetProgramiv(prog, GL_ACTIVE_UNIFORMS, &nUniforms);
    for (GLint i = 0; i < nUniforms; ++i) {
        GLsizei len = 0;
        glGetActiveUniform(prog, static_cast<GLuint>(i), sizeof(name), &len, nullptr, nullptr, name);
        if (len <= 0 || len >= sizeof(name))
            continue;
        const std::string uniform(name, static_cast<size_t>(len));
        // Our own vertex uniforms — not part of the module's contract.
        if (uniform == "proj" || uniform == "boxSize")
            continue;
        // Block members carry no location of their own; their block already decided.
        GLint block = -1;
        const GLuint uidx = static_cast<GLuint>(i);
        glGetActiveUniformsiv(prog, 1, &uidx, GL_UNIFORM_BLOCK_INDEX, &block);
        if (block >= 0)
            continue;
        // `_group_<G>_binding_<N>_fs`, or `...[0]` for an array element.
        int group = -1, binding = -1;
        const auto at = uniform.find("_group_");
        if (at != std::string::npos && std::sscanf(uniform.c_str() + at, "_group_%d_binding_%d", &group, &binding) == 2) {
            const GLint loc = glGetUniformLocation(prog, uniform.c_str());
            if (loc < 0) {
                restore();
                return false;
            }
            if (group == 1 && binding == 0) {
                glUniform1i(loc, 0);
                b.locContent = loc;
            } else if (group == 1 && binding == 1) {
                glUniform1i(loc, 1);
                b.locBackdrop = loc;
            } else if (group == 1 && binding == 2) {
                // A separate sampler: naga folds it into the sampler2D uniforms above, so this
                // only appears if a future module declares one on its own. One unit serves both
                // textures, which is what the composition prelude assumes.
                glUniform1i(loc, 0);
            } else {
                // A binding this executor has no unit for. Refuse rather than guess: the stage
                // would sample something that is not what the module asks for.
                GlassBlur::logLine(rfmt::format(
                    "[hyprland-plugin-riode] shader-glue: unsupported binding group {} binding {} (`{}`) — stage refused", group,
                    binding, uniform));
                restore();
                return false;
            }
            continue;
        }
        if (uniform.find("[0]") == std::string::npos) {
            // Active, not on the contract — do not guess.
            GlassBlur::logLine(
                rfmt::format("[hyprland-plugin-riode] shader-glue: unrecognized uniform `{}` — stage refused", uniform));
            restore();
            return false;
        }
    }
    b.valid = true;
    g_bindings[prog] = b;
    restore();
    return true;
}

SP<CShader> compile(const std::string& wgsl, uint64_t hash) {
    if (!g_glue)
        return nullptr;
    std::vector<char> glsl(GLSL_CAP, '\0');
    std::vector<char> err(ERR_CAP, '\0');
    if (g_glue->transpile(wgsl.c_str(), glsl.data(), glsl.size(), err.data(), err.size()) != 1) {
        GlassBlur::logLine(rfmt::format("[hyprland-plugin-riode] shader-glue: transpile failed (hash {:016x}): {}", hash,
                                       err.data()));
        return nullptr;
    }
    const auto varyings = entryVaryings(glsl.data());
    for (const auto& varying : varyings) {
        if (varying.type != "vec4" && varying.type != "vec2") {
            GlassBlur::logLine(rfmt::format(
                "[hyprland-plugin-riode] shader-glue: varying `{} {}` has no meaning for a stage — refused (hash {:016x})",
                varying.type, varying.name, hash));
            return nullptr;
        }
    }
    const std::string vertex = vertexFor(varyings);
    auto              shader = makeShared<CShader>();
    if (!shader->createProgram(vertex.c_str(), glsl.data(), true)) {
        GlassBlur::logLine(rfmt::format("[hyprland-plugin-riode] shader-glue: compile failed (hash {:016x})", hash));
        return nullptr;
    }
    if (!reflect(shader->program())) {
        GlassBlur::logLine(rfmt::format("[hyprland-plugin-riode] shader-glue: reflection failed (hash {:016x})", hash));
        return nullptr;
    }
    GlassBlur::logLine(rfmt::format("[hyprland-plugin-riode] shader-glue: stage linked (hash {:016x}, program {})", hash,
                                   shader->program()));
    return shader;
}

std::unordered_map<uint64_t, ShaderGlue::StageProgram> g_cache;

} // namespace

namespace ShaderGlue {

bool init(HANDLE handle) {
    if (g_glue)
        return true;
    return loadGlue(handle);
}

std::string initState() {
    return g_initState;
}

std::string loadDetail() {
    return g_loadDetail;
}

StageProgram programFor(const std::string& wgsl) {
    const uint64_t hash = fnv1a(wgsl);
    if (auto it = g_cache.find(hash); it != g_cache.end())
        return it->second;
    SP<CShader> shader;
    if (g_glue) {
        shader = compile(wgsl, hash);
    } else {
        GlassBlur::logLine(rfmt::format("[hyprland-plugin-riode] shader-glue: unavailable — stage skipped (hash {:016x})", hash));
    }
    StageProgram sp;
    if (shader) {
        ++g_stagePrograms;
        auto bit = g_bindings.find(shader->program());
        if (bit != g_bindings.end())
            sp = StageProgram{shader, bit->second};
        else
            shader = nullptr; // unreachable: reflect() published the layout
    }
    if (!sp.shader)
        ++g_stageFailures;
    g_cache.emplace(hash, sp);
    return sp;
}

uint64_t stagePrograms() {
    return g_stagePrograms;
}

uint64_t stageFailures() {
    return g_stageFailures;
}

} // namespace ShaderGlue
