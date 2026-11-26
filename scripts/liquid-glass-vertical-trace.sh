#!/usr/bin/env bash
# Responsibility: Reproduces a vertical liquid-glass resize and prints its frame trace.

set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
trace_log="${RIODE_TRACE_LOG:-/tmp/opencode/liquid_glass_vertical.trace.log}"
window_title="Forcefloat — Riode Figma Glass"

window_matches() {
    hyprctl -j clients |
        jq --arg title "$window_title" \
            '[.[] | select(.initialTitle == $title or .title == $title)]'
}

frame_with_layers() {
    local size="$1"
    local frame
    while read -r frame; do
        if grep -q "frame=${frame} stage=raster.op .*kind=end-layer" "$trace_log"; then
            printf '%s\n' "$frame"
            return 0
        fi
    done < <(
        grep "stage=frame.begin size=${size}" "$trace_log" |
            sed -nE 's/.*frame=([0-9]+).*/\1/p'
    )
    return 1
}

if [[ "$(window_matches | jq 'length')" != "0" ]]; then
    echo "Refusing to reuse an existing '$window_title' window." >&2
    exit 1
fi

: >"$trace_log"
cd "$root"
RIODE_TRACE_FRAME=1 RIODE_DEBUG_SCISSOR_OVERLAY=1 \
    cargo run -p liquid_glass --release >"$trace_log" 2>&1 &
runner_pid=$!

cleanup() {
    local window_pid
    window_pid="$(window_matches | jq -r '.[0].pid // empty')"
    if [[ "$window_pid" =~ ^[0-9]+$ ]]; then
        kill "$window_pid" >/dev/null 2>&1 || true
    fi
    kill "$runner_pid" >/dev/null 2>&1 || true
}
trap cleanup EXIT

for _ in $(seq 1 240); do
    clients="$(window_matches)"
    if [[ "$(jq 'length' <<<"$clients")" == "1" ]]; then
        break
    fi
    sleep 0.25
done

if [[ "$(jq 'length' <<<"${clients:-[]}")" != "1" ]]; then
    echo "Timed out waiting for '$window_title'; trace: $trace_log" >&2
    exit 1
fi

initial_state="$(jq -r '.[0] | [.floating, .size[0], .size[1]] | @tsv' <<<"$clients")"
if [[ "$initial_state" != $'true\t820\t520' ]]; then
    echo "Expected an initially floating 820x520 window; got: $initial_state" >&2
    exit 1
fi

hyprctl dispatch \
    "hl.dsp.window.resize({ x = 0, y = -300, relative = true, window = \"title:${window_title}\" })" \
    >/dev/null

for _ in $(seq 1 80); do
    resized_state="$(window_matches | jq -r '.[0] | [.size[0], .size[1]] | @tsv' 2>/dev/null || true)"
    if [[ "$resized_state" == $'820\t220' ]]; then
        break
    fi
    sleep 0.1
done

if [[ "${resized_state:-}" != $'820\t220' ]]; then
    echo "Expected a y-only resize to 820x220; got: ${resized_state:-no window}" >&2
    exit 1
fi

resized_frame=""
for _ in $(seq 1 120); do
    if resized_frame="$(frame_with_layers '820x220')"; then
        break
    fi
    sleep 0.1
done

if [[ -z "$resized_frame" ]]; then
    echo "No composited layer trace observed at 820x220; trace: $trace_log" >&2
    exit 1
fi

baseline_frame="$(frame_with_layers '820x520' | head -n 1 || true)"
echo "Initial window: $initial_state"
echo "Resize target: 820x220 (height only)"
echo "Baseline frame: ${baseline_frame:-not found}"
echo "Resized frame: $resized_frame"
echo "Trace: $trace_log"
if [[ -n "$baseline_frame" ]]; then
    grep "frame=${baseline_frame} stage=raster.scissor" "$trace_log"
fi
grep "frame=${resized_frame} stage=raster.target" "$trace_log"
grep "frame=${resized_frame} stage=raster.scissor" "$trace_log"
grep "frame=${resized_frame} stage=raster.effect-geometry" "$trace_log"
grep "frame=${resized_frame} stage=raster.op" "$trace_log"
hold_seconds="${RIODE_TRACE_HOLD_SECONDS:-0}"
if [[ "$hold_seconds" =~ ^[0-9]+$ ]] && ((hold_seconds > 0)); then
    echo "Inspect the diagnostic window; it will close in ${hold_seconds}s."
    sleep "$hold_seconds"
fi
