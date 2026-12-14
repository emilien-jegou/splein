#!/usr/bin/env bash
# Check the crates the workspace parks.
#
# Ten crates are `exclude`d from the root manifest: four platforms, five shims, and
# `examples/common`. None is a build input, so `cargo check --workspace` never touches them, and
# nothing else does either — every refactor of the shared image drifts them and no gate says so. This
# is that gate, as one command.
#
# `riode-platform-wayland` used to be on this list and is not any more: it is a workspace member, so
# `cargo check` and `cargo lint` cover it and a second gate for it would be a second answer.
#
# What it covers is exactly what a native build can cover: the crates whose dependency graph is
# host-buildable. The rest need their own OS's SDK (objc2, the Windows APIs, the NDK) and cannot be
# checked from here — pretending otherwise would report a green gate that measured nothing, so they
# are printed as *not checked*, with the reason.
#
# Usage: ./scripts/check-parked.sh [name...]   (default: every host-buildable parked crate)
# Exits non-zero if any checked crate fails.
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

# One target dir for every parked crate. Each is `exclude`d and would otherwise build its own copy of
# the shared image's whole dependency graph — three crates, three 1-3 GB trees, the same units in each.
# Under `target/` (already ignored) and separate from the workspace's own, so a check never recompiles
# the developer's warm units.
export CARGO_TARGET_DIR="$ROOT/target/parked"

# Host-buildable parked crates, by manifest path. A crate joins this list when its dependencies
# build on Linux: the wayland and wgpu shims, which re-export rather than pull a platform stack of
# their own.
CHECKABLE=(
  crates/shims/riode-wayland
  crates/shims/riode-wgpu
)

# Parked crates this script cannot judge, and why. Kept literal so the gap is visible rather than
# inferred from an empty loop.
UNCHECKABLE=(
  "crates/platforms/riode-platform-android|needs the Android NDK"
  "crates/platforms/riode-platform-ios|needs the iOS SDK"
  "crates/platforms/riode-platform-macos|needs the macOS SDK"
  "crates/platforms/riode-platform-windows|needs the Windows SDK"
  "crates/shims/riode-android|needs the Android NDK"
  "crates/shims/riode-ios|needs the iOS SDK"
  "crates/shims/riode-macos|needs the macOS SDK"
  "crates/shims/riode-windows|needs the Windows SDK"
)

wanted=("$@")
failed=()
for dir in "${CHECKABLE[@]}"; do
  name="$(basename "$dir")"
  if [[ ${#wanted[@]} -gt 0 ]]; then
    match=0
    for w in "${wanted[@]}"; do [[ "$w" == "$name" ]] && match=1; done
    [[ $match -eq 1 ]] || continue
  fi
  echo "== $name"
  # The log is kept for the failure that needs it: a green run says one word, and a red one is not
  # buried under the dependency warnings every check of the shared image prints.
  log="$(mktemp)"
  if cargo check --manifest-path "$dir/Cargo.toml" --all-targets --quiet >"$log" 2>&1; then
    echo "   ok"
  else
    echo "   FAILED"
    grep -E '^(error|warning: unused)' "$log" | head -20
    failed+=("$name")
  fi
  rm -f "$log"
done

echo
echo "not checked, by design:"
for entry in "${UNCHECKABLE[@]}"; do
  echo "  ${entry%%|*} — ${entry#*|}"
done

if [[ ${#failed[@]} -gt 0 ]]; then
  echo
  echo "parked crates behind the shared image: ${failed[*]}"
  exit 1
fi
