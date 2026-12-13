#!/usr/bin/env bash
# Responsibility: Refuse a Flatpak bundle whose manifest, desktop entry and metainfo disagree.
#
# Run through direnv so `appstreamcli` is the devshell's:
#
#   direnv exec . bash scripts/packaging-check.sh
#
# The three files name the same app four times over — app-id, desktop basename, metainfo `<id>`, and
# the manifest's `command` against the desktop `Exec` — and every one of them is a string a human
# edits by hand. A mismatch is not a build failure; it is an app that installs and then cannot launch,
# which is why this runs before a bundle is built rather than after.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
bundle="$root/packaging/flatpak"
fail() { echo "packaging-check: $*" >&2; exit 1; }

# The manifest that exists, so a second app added later is checked too rather than silently skipped.
shopt -s nullglob
manifests=("$bundle"/*.json)
[[ ${#manifests[@]} -gt 0 ]] || fail "no manifest in $bundle"

for manifest in "${manifests[@]}"; do
    app_id="$(python3 - "$manifest" <<'PY'
import json, sys
print(json.load(open(sys.argv[1]))["app-id"])
PY
)"
    echo "packaging-check: $app_id"

    # Shape and cross-references, in one pass: the manifest parses, the four required fields are
    # there, the files it installs exist, and its command is what the desktop entry launches.
    python3 - "$manifest" "$bundle" "$app_id" <<'PY'
import json, os, sys

manifest_path, bundle, app_id = sys.argv[1], sys.argv[2], sys.argv[3]
manifest = json.load(open(manifest_path))

for field in ("app-id", "runtime", "runtime-version", "sdk", "command"):
    if not manifest.get(field):
        raise SystemExit(f"packaging-check: {os.path.basename(manifest_path)} has no {field}")

command = manifest["command"]
if not manifest.get("finish-args"):
    raise SystemExit("packaging-check: finish-args is empty, so the app cannot reach a compositor")

for args in manifest["finish-args"]:
    if args.startswith("--filesystem=host"):
        raise SystemExit(f"packaging-check: {args} hands the sandbox the host's files")

desktop = os.path.join(bundle, f"{app_id}.desktop")
metainfo = os.path.join(bundle, f"{app_id}.metainfo.xml")
icon = os.path.join(bundle, f"{app_id}.png")
for path in (desktop, metainfo, icon):
    if not os.path.exists(path):
        raise SystemExit(f"packaging-check: missing {os.path.relpath(path, bundle)}")

entries = {}
for line in open(desktop, encoding="utf-8"):
    line = line.strip()
    if line and not line.startswith(("#", "[")) and "=" in line:
        key, value = line.split("=", 1)
        entries[key] = value
if entries.get("Exec") != command:
    raise SystemExit(f"packaging-check: desktop Exec {entries.get('Exec')!r} is not the manifest command {command!r}")
for key in ("Name", "Type", "Categories"):
    if not entries.get(key):
        raise SystemExit(f"packaging-check: desktop entry has no {key}")

metainfo_text = open(metainfo, encoding="utf-8").read()
if f"<id>{app_id}</id>" not in metainfo_text:
    raise SystemExit(f"packaging-check: metainfo does not declare <id>{app_id}</id>")
if f"{app_id}.desktop" not in metainfo_text:
    raise SystemExit("packaging-check: metainfo has no launchable naming the desktop entry")
if f"<binary>{command}</binary>" not in metainfo_text:
    raise SystemExit(f"packaging-check: metainfo does not provide <binary>{command}</binary>")

module = manifest["modules"][0]
installed = " ".join(module.get("build-commands", []))
for name in (f"{app_id}.desktop", f"{app_id}.metainfo.xml", f"{app_id}.png"):
    if name not in installed:
        raise SystemExit(f"packaging-check: the module never installs {name}")
PY

    # The store's own validator, when the devshell has it: it knows the appstream rules this script
    # deliberately does not re-implement.
    if command -v appstreamcli >/dev/null 2>&1; then
        appstreamcli validate --no-net "$bundle/$app_id.metainfo.xml" >/dev/null \
            || fail "appstreamcli rejected $app_id.metainfo.xml"
    fi
done

echo "packaging-check: ok"
