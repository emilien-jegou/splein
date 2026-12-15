#!/usr/bin/env python3
"""Generate the compile gate for the documentation site's opening examples.

Each page under `documentation/src/components/sections/` opens with one complete
example, written as the `export const code` template the page hands its
`<SectionShell>`. That is the page's promise: the first thing a reader copies
compiles against this tree. Nothing checked it, so the site came to teach
`<g align="center">` after `align` had become `place`, and a shell command
rendered as Rust on the hot-reload page.

This script writes `crates/riode/tests/documentation_page_snippets.rs`:
one module per page holding that page's example verbatim, plus the FNV-1a hash of
the text it was generated from. The test beside it re-reads the `.mdx` at run time
and compares — so editing a page without re-running this script fails the build
with the page's name, instead of leaving a compiled copy that quietly verifies an
older version of the page.

Usage:
    python3 scripts/doc-snippets.py           # regenerate the test
    python3 scripts/doc-snippets.py --check   # fail if it is out of date
"""

import glob
import os
import re
import sys


ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SECTIONS = os.path.join(ROOT, "documentation/src/components/sections")
OUT = os.path.join(ROOT, "crates/riode/tests/documentation_page_snippets.rs")
SNIPPETS = os.path.join(ROOT, "documentation/snippets")
TOOLKIT_CRATE = os.path.join(ROOT, "documentation/snippets-toolkits")
TOOLKIT_OUT = os.path.join(TOOLKIT_CRATE, "tests/toolkit_pages.rs")

# The opening example is the template literal the page passes as `code={code}`.
HERO = re.compile(r"export const code = `(.*?)`\n", re.S)

# Every other fence on the page. The info string is the whole escape hatch: a fence
# marked `rust,norun` is hashed but not compiled, because its fragment is not a program
# (a bare `<g …/>`, a `let` with no function around it). `\w*` would have swallowed the
# marker, so the comma is part of the pattern on purpose.
FENCE = re.compile(r"```([^\s`]*)", re.S)

# A fence that cannot stand alone says so in its info string: `rust,norun`. The
# marker is invisible to the reader and still hashed, so it cannot drift from what
# the site teaches — it is only the compile that is waived. The older first-line
# `// norun: <why>` form is still recognised.
NORUN = re.compile(r"^\s*//\s*norun:", re.M)

# A tag opening in a line: `<g`, `</col`, `<Button`. Not a `<` in a comparison — followed by a
# space or an operand rather than a name — and not a generic argument, which is written straight
# after a type (`Rc<dyn Fn()>`, `Vec::<String>`).
TAG = re.compile(r"(?<![A-Za-z0-9_>:])</?[A-Za-z][\w:-]*[\s/>]")

# A whole view block, as a fence's first line: `view! {`, `view!(`, `view! [` or `view! (`.
VIEW_AT = re.compile(r"^\s*view!\s*[({[]")

# A hidden line of the rustdoc kind — `# use …` renders as nothing and compiles as what it says.
HIDDEN = re.compile(r"^# (\S)")

# A block whose first line is an item is already a module body; anything else is
# a statement sequence and needs a function around it to compile.
ITEM = re.compile(
    r"^\s*(#\[|pub fn |fn |pub struct |struct |pub enum |enum |impl |use |static |const |mod |pub type |type )"
)

FNV_OFFSET = 0xCBF29CE484222325
FNV_PRIME = 0x100000001B3
MASK = 0xFFFFFFFFFFFFFFFF

# Pages whose example names a crate the façade does not depend on, so it cannot be compiled
# there: the toolkit pages, the setup page (which instantiates the wgpu backend and the app's own
# `my_app_ui`), and the one that reaches a real device. Their examples are compiled by
# `documentation/snippets-toolkits` instead — a crate that owns those dependencies and that no
# root `cargo test` builds, because making `riode` dev-depend on eight toolkits and a rasterizer
# would cost every `cargo test -p riode` their build. The value is the crate that answers the
# question, so a page cannot leave the gate without a table here saying where it went.
TOOLKIT_PAGES = {
    "43Toolkits.mdx": "riode-toolkit-query, riode-toolkit-store",
    "44QueryStore.mdx": "riode-toolkit-query",
    "45Router.mdx": "riode-toolkit-router",
    "46IntlUtil.mdx": "riode-toolkit-intl",
    "47SystemToolkits.mdx": "riode-toolkit-dbus",
    "65Gestures.mdx": "riode-input",
    "68Devtools.mdx": "riode-devtools",
    "libs-index.mdx": "riode-toolkit-power",
    "libs/auth.mdx": "riode-toolkit-auth",
    "libs/desktop.mdx": "riode-toolkit-desktop, riode-toolkit-intl",
    "libs/display.mdx": "riode-toolkit-display",
    "libs/polkit.mdx": "riode-toolkit-polkit",
    "libs/tray.mdx": "riode-toolkit-tray",
}

# Pages the toolkit crate cannot answer either, with the reason. A page here is compiled by
# nothing: it needs code that lives in an application, and inventing one would document a shape
# nobody has. Kept deliberately short — every entry is a page the gate does not see.
NOT_COMPILED = {
    "00Setup.mdx": "instantiates the app's own `my_app_ui` and the wgpu backend's window",
    "81LayerShell.mdx": "boots a layer-shell host, which lives in the parked `riode-platform-wayland` crate",
}


def fnv1a(text):
    """The same hash the generated test recomputes, in Rust."""
    h = FNV_OFFSET
    for byte in text.encode():
        h = ((h ^ byte) * FNV_PRIME) & MASK
    return h


def template(page):
    """The page's opening example as written: the text between the template backticks."""
    with open(page, encoding="utf-8") as f:
        match = HERO.search(f.read())
    return match.group(1) if match else None


def example(page):
    """The same text as Rust source: the two escapes MDX needs undone, one import removed."""
    body = template(page)
    if body is None:
        return None
    body = body.replace("\\`", "`").replace("${", "{")
    # The header imports the prelude; a page that also does is one import twice.
    return re.sub(r"^\s*use riode::prelude::\*;\s*$", "", body, flags=re.M)


def feature_of(info):
    """The feature a fence names in its info string, if it needs one.

    A fence marked `rust,feature=image-remote` is how a page documents a capability the façade
    ships without: it is still hashed like every other fence, and it compiles only where the
    dependency the page is describing is in the build. Without the marker the gate would either
    lose the page or force the feature into the default set — the thing the feature table is for.
    """
    for token in info.split(",")[1:]:
        if token.startswith("feature="):
            return token[len("feature="):].strip()
    return None


def body_fences(page):
    """Every `rust` fence after the hero: (info, text) pairs, in page order.

    The hero is not one of these — it is a template literal, not a triple-backtick
    fence — so the two halves of the gate never see one block twice.
    """
    with open(page, encoding="utf-8") as f:
        text = f.read()
    out = []
    for match in re.finditer(r"```([^\s`]*)\n(.*?)```", text, re.S):
        info, body = match.group(1), match.group(2)
        if info.split(",")[0] != "rust":
            continue
        out.append((info, body))
    return out


def unhide(text):
    """A fence with its rustdoc-hidden lines un-hidden: `# use …` renders as nothing.

    The convention exists so a page can show a snippet without showing the plumbing that makes it
    compile. The plumbing is exactly what the compiler needs, so the hidden half is part of the
    program: a bare `#` alone is dropped (rustdoc's blank), and `# x` becomes `x`.
    """
    out = []
    for line in text.splitlines():
        stripped = line.strip()
        if stripped == "#":
            out.append("")
        elif line.startswith("# ") and not line.startswith("#!"):
            out.append(line[2:])
        else:
            out.append(line)
    return "\n".join(out)


def code_of(line):
    """The statement part of a line: everything before its trailing `// …` comment.

    A ladder's lines carry the explanation on the same line — `let x = 1;   // why` — and a fence
    is read for its code, so the sentence has to stop counting when the shape is decided.
    """
    return re.sub(r"//.*$", "", line).strip()


def wrap_fence(lines):
    """A fence as a program: what its lines are decides which function holds them, and what.

    Nothing here is waived — a fence that cannot be made to compile says so in its own first line,
    `// norun: <reason>`, and the script leaves it alone. Everything else is compiled, in one of
    five shapes:

    - an item (`fn`, `struct`, `impl`, …) is already a program;
    - a fence that opens with `view!` is one expression, so a function returns it;
    - a fence with a `view!` block lower down — `let t = …; view! { … }` — is a body and a return;
    - a fence with tags in it is a view. When the lines above the first tag are complete statements
      they become the function's body and the tags the returned `view!`; when they are not, the
      tags are nested in Rust control flow (`match`, `if`, `for`) and the whole fence is the view
      body, because splitting inside an open block would cut it in half. A view whose root is a
      control node gets the `<g>` the framework asks for.
    - anything else is statements or one expression, which needs a `()` function — `let _ = { … };`
      rather than a bare block, because half of these fences are a single value with no semicolon
      (`Transition::ease(0.25).linear()`) and a trailing expression in a `()` function is a type
      error the snippet never made.
    """
    first = next((l for l in lines if l.strip() and not l.strip().startswith("//")), "")
    if ITEM.match(first):
        return lines
    view_at = next((i for i, l in enumerate(lines) if VIEW_AT.match(l)), None)
    if view_at is not None:
        return (
            ["fn example() -> impl IntoElement {"]
            + [f"    {l}" if l.strip() else "" for l in lines[:view_at]]
            + [f"    {l}" if l.strip() else "" for l in lines[view_at:]]
            + ["}"]
        )
    tag_at = next((i for i, line in enumerate(lines) if TAG.search(code_of(line))), None)
    if tag_at is not None:
        head = lines[:tag_at]
        # The body is complete when its *last* statement ends: a `let` may run over several
        # lines (a builder chain), and only its final `;` says the tag below is a sibling.
        last = next((code_of(l) for l in reversed(head) if code_of(l)), "")
        statements = not last or last.endswith(";")
        if statements:
            body = [f"    {l}" if l.strip() else "" for l in head]
            tags = lines[tag_at:]
            roots = [l for l in tags if l.startswith("<") and not l.startswith("</")]
            inner = [f"        {l}" if l.strip() else "" for l in tags]
            if len(roots) > 1:
                inner = (
                    ["        <g>"]
                    + [f"    {l}" if l.strip() else "" for l in inner]
                    + ["        </g>"]
                )
            return (
                ["fn example() -> impl IntoElement {"]
                + body
                + ["    view! {"]
                + inner
                + ["    }", "}"]
            )
        return (
            ["fn example() -> impl IntoElement {", "    view! {", "        <g>"]
            + [f"            {l}" if l.strip() else "" for l in lines]
            + ["        </g>", "    }", "}"]
        )
    return (
        ["fn example() {", "    let _ = {"]
        + [f"    {l}" if l.strip() else "" for l in lines]
        + ["    };", "}"]
    )


def module_name(page):
    return "p_" + re.sub(r"[^a-z0-9]+", "_", os.path.basename(page)[:-4].lower())


# A top-level item of the page, which the page owns the name of.
TOP_ITEM = re.compile(
    r"^(?:pub )?(?:fn|struct|enum|static|const|type) ([A-Za-z_][A-Za-z0-9_]*)", re.M
)


def prefix_of(page):
    """A per-page prefix that starts with a capital letter.

    Capitalised on purpose: `view!` decides whether a tag is a component or a builtin element by
    its shape, and a lowercase first letter reads as an element — which would turn every page's
    `<Button>` into a method call on an `Element`.
    """
    slug = re.sub(r"[^a-z0-9]+", "_", os.path.basename(page)[:-4].lower())
    digits = re.match(r"\d+", slug)
    return "Pg" + (digits.group(0) if digits else slug) + "_"


def disambiguate(body, prefix):
    """Give one page's items a private name.

    `#[component]` exports its attribute dispatch as `#[macro_export] macro_rules! Page_attr`,
    which is crate-root scope: sixty pages that each open with `pub fn Page` cannot share a crate
    as they are. The names a page invents are page-local by construction — nothing outside that
    example can refer to them — so prefixing them here changes no meaning, and the crate-wide macro
    names become unique. What the hash covers is the page, not this file, so the rename is visible
    only to the compiler.
    """
    names = sorted(set(TOP_ITEM.findall(body)), key=len, reverse=True)
    if not names:
        return body
    pattern = re.compile(r"(?<![A-Za-z0-9_])(" + "|".join(map(re.escape, names)) + r")(?![A-Za-z0-9_])")
    return pattern.sub(lambda m: prefix + m.group(1), body)


HEADER = """// Responsibility: every documentation page's opening example compiles against this tree.
//
// GENERATED by `scripts/doc-snippets.py`. Do not edit: edit the page, re-run the script, and the
// diff is the page's own drift.
//
// Each page under `documentation/src/components/sections/` opens with one complete example, the
// `export const code` template the site hands its `<SectionShell>`. That is the page's promise: the
// first thing a reader copies compiles. Nothing checked it, so the site came to teach
// `<g align="center">` after `align` had become `place`, a `<VirtualList>` that exists nowhere, and a
// shell command rendered as Rust on the hot-reload page.
//
// One module per page, included from `documentation/snippets/<slug>.rs`, so a failure names the page.
// A page whose example needs a crate this façade does not depend on is hash-only: it carries no
// module, and the reason is recorded in the script.
//
// The hash closes the other half of the hole: a compiled copy can be older than the page it
// describes, and then the gate verifies a spelling the site no longer teaches. Every page's template
// hash is recomputed from the `.mdx` on each run.

// Warnings are allowed on purpose: this file mirrors pages, and a page decides which imports its own
// example needs. A `deny(warnings)` build would fail on the site's prose, not on the site's code.
#![allow(
    dead_code,
    unused_variables,
    unused_mut,
    unused_imports,
    unreachable_pub,
    non_snake_case,
    non_camel_case_types,
    clippy::all
)]

"""


def body_hash(fences):
    """The page's body fences, folded into one number — the Rust test does the same sum."""
    total = 0
    for _, text in fences:
        total = (total + fnv1a(text)) & MASK
    return total


def rust_string(text):
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"') + '"'


def main():
    pages = sorted(
        glob.glob(os.path.join(SECTIONS, "*.mdx")) + glob.glob(os.path.join(SECTIONS, "libs/*.mdx"))
    )
    modules = []
    rows = []
    toolkit_snippets = {}
    toolkit_modules = []
    snippets = {}

    for page in pages:
        body = example(page)
        raw = template(page)
        if body is None:
            # A `libs/` page has no opening example and never had one, but its fences can
            # still drift. They are hashed and not compiled — they name toolkit crates this
            # façade does not depend on — so a prose edit stays free and a code edit does not.
            fences = body_fences(page)
            if fences:
                name = os.path.relpath(page, SECTIONS)
                rows.append(
                    f'    (include_str!("../src/components/sections/{name}"), '
                    f'"{name}", 0, {body_hash(fences)}),'
                )
            continue
        name = os.path.relpath(page, SECTIONS)
        needs = TOOLKIT_PAGES.get(name)
        waived = NOT_COMPILED.get(name)
        lines = disambiguate(body, prefix_of(page)).rstrip().splitlines()
        first = next((l for l in lines if l.strip() and not l.strip().startswith("//")), "")
        wrapped = not ITEM.match(first)

        # The body fences: the ones that are a program, compiled; the ones marked
        # `rust,norun` hashed only. The hash is over the fence texts alone, so editing
        # prose costs nothing and editing a fence requires a re-run.
        fences = body_fences(page)
        compiled_fences = []
        for index, (info, text) in enumerate(fences):
            if NORUN.match(text) or "norun" in [t.strip() for t in info.split(",")[1:]]:
                # The fence says why in its own first line: it is a continuation of the
                # page's earlier code, or a shape rather than a program. Recorded on the
                # page instead of in a table here, so the reason cannot go stale silently.
                continue
            fence_lines = disambiguate(
                unhide(text), prefix_of(page) + f"F{index}_"
            ).rstrip().splitlines()
            compiled_fences.append((index, wrap_fence(fence_lines)))

        rows.append(
            f'    (include_str!("../src/components/sections/{name}"), '
            f'"{name}", {fnv1a(raw)}, {body_hash(fences)}),'
        )
        slug = re.sub(r"[^a-z0-9]+", "_", name[:-4].lower())

        # The hero's source, whichever crate compiles it: the two destinations differ in their
        # manifest, not in the code the page wrote.
        head = [
            f"// {name} — generated by `scripts/doc-snippets.py` from the page's `export const code`.",
            "use riode::prelude::*;",
            "use riode::paint::props::*;",
            "",
        ]
        body_lines = []
        if wrapped:
            body_lines.append("fn page() {")
            body_lines.extend(("    " + l if l.strip() else "") for l in lines)
            body_lines.append("}")
        else:
            body_lines.extend(lines)
        hero = "\n".join(head + body_lines) + "\n"

        if needs:
            # The page names a crate the façade does not depend on: the toolkit crate compiles
            # it instead, from the same generated text — the hero and every fence under it, since
            # the crate that answers the hero answers its children too.
            toolkit_snippets[slug] = hero
            toolkit_modules.append((f"// {name} — needs {needs}.", f"p_{slug}", f"{slug}.rs"))
            for index, lines in compiled_fences:
                key = f"{slug}.f{index}"
                toolkit_snippets[key] = "\n".join(
                    [
                        f"// {name}, fence {index} — compiled by `scripts/doc-snippets.py`.",
                        "use riode::prelude::*;",
                        "use riode::paint::props::*;",
                        "",
                    ]
                    + lines
                ) + "\n"
                toolkit_modules.append((f"// {name}, fence {index}.", f"p_{slug}_f{index}", f"{key}.rs"))
            continue
        if waived:
            continue

        snippets[slug] = hero
        module = "snippet_" + slug
        modules.append(
            f"mod {module} {{\n"
            f'    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../documentation/snippets/{slug}.rs"));\n'
            f"}}\n"
        )

        for index, lines in compiled_fences:
            key = f"{slug}.f{index}"
            fence_head = [
                f"// {name}, fence {index} — compiled by `scripts/doc-snippets.py`.",
                "use riode::prelude::*;",
                "use riode::paint::props::*;",
                "",
            ]
            snippets[key] = "\n".join(fence_head + lines) + "\n"
            gate = feature_of(fences[index][0])
            cfg = f'#[cfg(feature = "{gate}")]\n' if gate else ""
            modules.append(
                cfg
                + f"mod snippet_{slug}_f{index} {{\n"
                f'    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../documentation/snippets/{key}.rs"));\n'
                f"}}"
            )

    text = "".join(
        [
            HEADER,
            "\n".join(modules),
            "\n\n/// Every page that carries an example: its source, its name, the hash of its template.\n",
            "const PAGES: &[(&str, &str, u64, u64)] = &include!(concat!(\n"
            '    env!("CARGO_MANIFEST_DIR"),\n'
            '    "/../../documentation/snippets/pages.rs"\n'
            "));\n",
            TEST,
        ]
    )
    pages_data = "// Generated by `scripts/doc-snippets.py`: the page index the hash test walks.\n[\n" + "\n".join(rows) + "\n]\n"

    os.makedirs(SNIPPETS, exist_ok=True)
    data_path = os.path.join(SNIPPETS, "pages.rs")
    if not os.path.exists(data_path) or open(data_path, encoding="utf-8").read() != pages_data:
        if "--check" not in sys.argv:
            with open(data_path, "w", encoding="utf-8") as f:
                f.write(pages_data)
    stale = []
    for slug, body in snippets.items():
        path = os.path.join(SNIPPETS, slug + ".rs")
        if not os.path.exists(path) or open(path, encoding="utf-8").read() != body:
            stale.append(path)
        if "--check" not in sys.argv:
            with open(path, "w", encoding="utf-8") as f:
                f.write(body)
    for path in glob.glob(os.path.join(SNIPPETS, "*.rs")):
        if os.path.basename(path) != "pages.rs" and os.path.basename(path)[:-3] not in snippets:
            stale.append(path)
            if "--check" not in sys.argv:
                os.remove(path)

    # The pages the façade cannot compile: written into the crate that owns their dependencies,
    # with one module each so a failure names the page. The test body holds no assertion — being
    # compiled is the assertion — but it exists so `cargo test` reports the check it performed.
    os.makedirs(os.path.dirname(TOOLKIT_OUT), exist_ok=True)
    toolkit_files = {}
    toolkit_mods = []
    for comment, module, file in toolkit_modules:
        toolkit_mods.append(
            f"{comment}\n"
            f"mod {module} {{\n"
            f'    include!(concat!(env!("CARGO_MANIFEST_DIR"), "/{file}"));\n'
            f"}}\n"
        )
    for slug, body in toolkit_snippets.items():
        toolkit_files[slug + ".rs"] = body
    toolkit_text = "".join([TOOLKIT_HEADER, "\n".join(toolkit_mods), TOOLKIT_TEST])
    toolkit_files["tests/toolkit_pages.rs"] = toolkit_text
    for key, body in toolkit_files.items():
        path = TOOLKIT_OUT if key.startswith("tests/") else os.path.join(TOOLKIT_CRATE, key)
        if not os.path.exists(path) or open(path, encoding="utf-8").read() != body:
            stale.append(path)
        if "--check" not in sys.argv:
            with open(path, "w", encoding="utf-8") as f:
                f.write(body)
    for path in glob.glob(os.path.join(TOOLKIT_CRATE, "*.rs")):
        if os.path.basename(path) not in toolkit_files:
            stale.append(path)
            if "--check" not in sys.argv:
                os.remove(path)

    if "--check" in sys.argv:
        with open(OUT, encoding="utf-8") as f:
            if f.read() != text or stale:
                print(
                    "the documentation gate is out of date; run python3 scripts/doc-snippets.py",
                    file=sys.stderr,
                )
                return 1
        print(
            f"{OUT} is current ({len(rows)} pages, {len(modules)} compiled here, "
            f"{len(toolkit_modules)} by the toolkit crate)"
        )
        return 0

    with open(OUT, "w", encoding="utf-8") as f:
        f.write(text)
    print(
        f"wrote {OUT} ({len(rows)} pages, {len(modules)} compiled here, "
        f"{len(toolkit_modules)} by the toolkit crate, {len(stale)} stale snippets)"
    )
    return 0

TOOLKIT_HEADER = """// Responsibility: the documentation pages whose example needs a toolkit, compiled.
//
// GENERATED by `scripts/doc-snippets.py`. Do not edit: edit the page, re-run the script, and the
// diff is the page's own drift.
//
// The façade test one directory up compiles every page whose example stands on `riode` alone, and
// hashes the rest. The pages here are the rest: they name a toolkit crate, or the devtools
// inspector, which the façade refuses to depend on — charging every `cargo test -p riode` eight
// toolkits and a rasterizer would slow the one test everybody runs.
//
// Being compiled is the assertion, so there is nothing to say after it passes: a page whose example
// stopped matching its crate fails here, with the page's name in the path.

#![allow(
    dead_code,
    unused_variables,
    unused_mut,
    unused_imports,
    unreachable_pub,
    non_snake_case,
    non_camel_case_types,
    clippy::all
)]

"""

TOOLKIT_TEST = """
/// One call, so `cargo test` names the gate. The work is the compilation above it.
#[test]
fn every_toolkit_page_compiles() {}
"""

TEST = """
/// FNV-1a over the text the compiler saw, recomputed from the page.
fn fnv1a(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Every `rust` fence after the opening example, hashed by folding them one by one.
///
/// The hash covers these texts and not the prose: a page's body is compiled from them, and
/// a compiled copy older than the fence it mirrors verifies a spelling the site no longer
/// teaches — the same hole the template hash closes, one level down.
///
/// Folded rather than concatenated so no separator has to exist: a change in any fence
/// moves the sum, and an edit that leaves every fence alone changes nothing.
fn body_fences(page: &str) -> u64 {
    let mut hash: u64 = 0;
    let mut rest = page;
    while let Some(open) = rest.find("```") {
        let after = &rest[open + 3..];
        let Some(newline) = after.find('\\n') else { break };
        let info = &after[..newline];
        let Some(close) = after[newline..].find("```") else { break };
        if info.split(',').next() == Some("rust") {
            hash = hash.wrapping_add(fnv1a(&after[newline + 1..newline + close]));
        }
        rest = &after[newline + close + 3..];
    }
    hash
}

/// A page's opening example: the `export const code` template the site renders.
///
/// The one extraction rule, in one place, shared by every page — a page that stops
/// carrying an example fails here rather than silently dropping out of the gate.
fn example(page: &str) -> Option<&str> {
    let open = "export const code = `";
    let start = page.find(open)? + open.len();
    let end = page[start..].find("`\n")? + start;
    Some(&page[start..end])
}

#[test]
fn every_example_is_the_page_it_was_generated_from() {
    let mut stale = Vec::new();
    for (source, name, from, fences) in PAGES {
        match example(source) {
            // A page with no opening example: its fences are the whole record.
            None => {
                if *from != 0 {
                    stale.push(*name);
                }
            }
            Some(page) => {
                if fnv1a(page) != *from {
                    stale.push(*name);
                }
            }
        }
        if body_fences(source) != *fences {
            stale.push(*name);
        }
    }
    assert!(PAGES.len() > 60, "the gate stopped finding pages: {}", PAGES.len());
    assert!(
        stale.is_empty(),
        "these pages changed since the gate was generated — run `python3 scripts/doc-snippets.py` and fix what stops compiling: {stale:?}"
    );
}
"""


if __name__ == "__main__":
    sys.exit(main())
