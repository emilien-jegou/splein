#!/usr/bin/env python3
"""Structural guardrails for the Riode workspace.

Checks the rules in .agents/coding-style.md and architectural-research.md that
rustc/clippy cannot express:

  module-import   non-mod.rs file imports crate-local items from outside its module
  mod-imports     mod.rs imports crate-local items without an `imports` module
  file-length     source file exceeds the 250 code-line hard limit
  responsibility  source file lacks a `// Responsibility:`/`// Single responsibility:` header
  internal-path   non-mod.rs file uses `crate::<own-module>::...` instead of `super::`

Usage:
  python3 scripts/guardrails.py --check        # fail on new violations
  python3 scripts/guardrails.py --update-baseline
  python3 scripts/guardrails.py --report
Baseline entries are `check<TAB>path`; remove entries as files are fixed.
"""

from __future__ import annotations

import argparse
import os
import re
import sys
from collections import Counter

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BASELINE = os.path.join(ROOT, "scripts", "guardrails-baseline.txt")
ROOTS = ["crates", "examples", "bench", "plugins"]
SKIP_DIRS = {"target", "node_modules", "keep_dont_delete", "maio", "rstml", ".git"}
USE_RE = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?use\s+crate::")
IMPORTS_RE = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+imports\s*\{")
HEADER_RE = re.compile(r"^//\s*(Single responsibility|Responsibility)\b", re.IGNORECASE)


def rust_files():
    for root in ROOTS:
        base = os.path.join(ROOT, root)
        for dirpath, dirnames, filenames in os.walk(base):
            dirnames[:] = sorted(d for d in dirnames if d not in SKIP_DIRS)
            for name in sorted(filenames):
                if name.endswith(".rs"):
                    yield os.path.join(dirpath, name)


def rel(path):
    return os.path.relpath(path, ROOT)


def module_context(path):
    """(src_dir, own_components, is_mod) for files inside a crate src tree."""
    parts = rel(path).split(os.sep)
    if "src" not in parts:
        return None
    src_index = len(parts) - 1 - parts[::-1].index("src")
    src_dir = os.sep.join(parts[: src_index + 1])
    own = parts[src_index + 1 : -1]
    return src_dir, own, parts[-1] == "mod.rs"


def has_responsibility_header(path):
    with open(path, errors="ignore") as handle:
        for line in handle:
            text = line.strip()
            if not text or text.startswith("#!["):
                continue
            if text.startswith("//!"):
                return True
            return bool(HEADER_RE.match(text))
    return False


def line_count(path):
    """Code lines only: blank lines, `//` comments, and `///`/`//!` docs excluded."""
    count = 0
    in_block = False
    with open(path, errors="ignore") as handle:
        for line in handle:
            text = line.strip()
            if in_block:
                if "*/" in text:
                    in_block = False
                continue
            if text.startswith("/*"):
                in_block = "*/" not in text
                continue
            if not text or text.startswith("//"):
                continue
            count += 1
    return count


def crate_imports_outside_imports(path):
    """Lines in a mod.rs that `use crate::` outside a `mod imports` block."""
    found = []
    in_imports = False
    depth = 0
    with open(path, errors="ignore") as handle:
        for number, line in enumerate(handle, 1):
            if not in_imports and IMPORTS_RE.match(line):
                in_imports = True
                depth = line.count("{") - line.count("}")
                if depth <= 0:
                    in_imports = False
                continue
            if in_imports:
                depth += line.count("{") - line.count("}")
                if depth <= 0:
                    in_imports = False
                continue
            if USE_RE.match(line):
                found.append(number)
    return found


def collect():
    violations = set()
    for path in rust_files():
        name = rel(path)
        ctx = module_context(path)
        if ctx is not None:
            _src, own, is_mod = ctx
            if is_mod and own:
                if crate_imports_outside_imports(path):
                    violations.add(("mod-imports", name))
            elif own:
                with open(path, errors="ignore") as handle:
                    for number, line in enumerate(handle, 1):
                        if USE_RE.match(line):
                            target = line.split("crate::", 1)[1].strip()
                            if target.startswith("::".join(own) + "::") or target.rstrip(";") == "::".join(own):
                                violations.add(("internal-path", name))
                            else:
                                violations.add(("module-import", name))
        if line_count(path) > 250:
            violations.add(("file-length", name))
        if not has_responsibility_header(path):
            violations.add(("responsibility", name))
    return violations


def load_baseline():
    if not os.path.exists(BASELINE):
        return set()
    entries = set()
    with open(BASELINE, errors="ignore") as handle:
        for line in handle:
            line = line.rstrip("\n")
            if not line or line.startswith("#"):
                continue
            parts = line.split("\t")
            if len(parts) == 2:
                entries.add((parts[0], parts[1]))
    return entries


def write_baseline(violations):
    with open(BASELINE, "w") as handle:
        handle.write("# Generated by scripts/guardrails.py --update-baseline.\n")
        handle.write("# Each entry is a known violation to burn down; new ones fail CI.\n")
        for check, path in sorted(violations):
            handle.write(f"{check}\t{path}\n")


def main():
    parser = argparse.ArgumentParser()
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--check", action="store_true")
    group.add_argument("--update-baseline", action="store_true")
    group.add_argument("--report", action="store_true")
    args = parser.parse_args()

    violations = collect()
    baseline = load_baseline()
    new = sorted(violations - baseline)
    fixed = sorted(baseline - violations)

    if args.update_baseline:
        write_baseline(violations)
        counts = Counter(check for check, _ in violations)
        print(f"baseline updated: {len(violations)} entries {dict(sorted(counts.items()))}")
        return 0

    counts = Counter(check for check, _ in violations)
    print("guardrails:", dict(sorted(counts.items())))
    if fixed:
        print(f"baseline entries now clean: {len(fixed)} (remove them from the baseline)")
    if new:
        print(f"new violations: {len(new)}")
        for check, path in new:
            print(f"  {check}: {path}")
        return 1
    print("no new violations")
    return 0


if __name__ == "__main__":
    sys.exit(main())
