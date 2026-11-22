#!/usr/bin/env bash
# Golden-output harness for riode-bench read paths.
#
# Runs every `show`/`runs`/`prune` variant listed in bench-perf.md §Part III
# against a fixed reference store, then either records the outputs (--update)
# or diffs the current build against the recorded set. stdout, stderr (with
# `[bench-ops]` lines removed) and the exit code are all pinned.
#
# Usage:
#   scripts/bench-show-golden.sh            # diff current build vs golden set
#   scripts/bench-show-golden.sh --update   # record/replace the golden set
#
# Environment:
#   BENCH_GOLDEN_STORE   Fjall store holding the reference runs.
#                        Default: target/riode-bench/golden-store
#   BENCH_BIN            riode-bench binary. Default: target/release/riode-bench
#   BENCH_MANIFEST       Manifest. Default: bench/benchmark.ron
#   BENCH_GOLDEN_DIR     Golden output directory. Default: target/riode-bench/golden
#   BENCH_GOLDEN_RUN_ID  Run ID used by the `show run` variants.
#                        Default: first complete run reported by `runs`
#   BENCH_GOLDEN_PARAM   Parameter selection for scenario variants.
#                        Default: virtual_logical_rows=1000
#
# Op counters (`RIODE_BENCH_DEBUG_OPS=1`) are captured per variant into
# ops-baseline.txt (--update) or ops-current.txt (diff), from the final
# `[bench-ops]` line the process prints.

set -euo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
BENCH_BIN=${BENCH_BIN:-$ROOT/target/release/riode-bench}
BENCH_MANIFEST=${BENCH_MANIFEST:-$ROOT/bench/benchmark.ron}
BENCH_GOLDEN_STORE=${BENCH_GOLDEN_STORE:-$ROOT/target/riode-bench/golden-store}
BENCH_GOLDEN_DIR=${BENCH_GOLDEN_DIR:-$ROOT/target/riode-bench/golden}
BENCH_GOLDEN_PARAM=${BENCH_GOLDEN_PARAM:-virtual_logical_rows=1000}

UPDATE=0
case ${1:-} in
    "") ;;
    --update) UPDATE=1 ;;
    -h | --help)
        sed -n '2,30p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
        exit 0
        ;;
    *)
        echo "unknown argument: $1 (expected --update or --help)" >&2
        exit 2
        ;;
esac

if [[ ! -x $BENCH_BIN ]]; then
    echo "missing riode-bench binary at $BENCH_BIN" >&2
    echo "build it with: cargo build --release -p riode-bench" >&2
    exit 2
fi
if [[ ! -d $BENCH_GOLDEN_STORE ]]; then
    echo "missing reference store at $BENCH_GOLDEN_STORE" >&2
    echo "record one with: $BENCH_BIN --store $BENCH_GOLDEN_STORE run scroll.scenario.virtual_scroll" >&2
    exit 2
fi
if [[ ! -f $BENCH_MANIFEST ]]; then
    echo "missing manifest at $BENCH_MANIFEST" >&2
    exit 2
fi

resolve_run_id() {
    if [[ -n ${BENCH_GOLDEN_RUN_ID:-} ]]; then
        printf '%s\n' "$BENCH_GOLDEN_RUN_ID"
        return
    fi
    "$BENCH_BIN" --manifest "$BENCH_MANIFEST" --store "$BENCH_GOLDEN_STORE" runs |
        awk '$2 == "[complete]" { print $1; exit }'
}

RUN_ID=$(resolve_run_id)
if [[ -z $RUN_ID ]]; then
    echo "reference store $BENCH_GOLDEN_STORE has no complete run" >&2
    exit 2
fi

TMP=$(mktemp -d "${TMPDIR:-/tmp}/riode-bench-golden.XXXXXX")
trap 'rm -rf "$TMP"' EXIT

SLUGS=()
OPS_CURRENT=$TMP/ops-current.txt
: >"$OPS_CURRENT"

# run_variant <slug> [args...]
run_variant() {
    local slug=$1
    shift
    local out=$TMP/$slug
    local code
    set +e
    RIODE_BENCH_DEBUG_OPS=1 \
        "$BENCH_BIN" --manifest "$BENCH_MANIFEST" --store "$BENCH_GOLDEN_STORE" "$@" \
        >"$out.stdout" 2>"$out.stderr.raw"
    code=$?
    set -e
    printf '%s\n' "$code" >"$out.exit"
    grep -v '^\[bench-ops\]' "$out.stderr.raw" >"$out.stderr" || true
    local ops
    ops=$(grep '^\[bench-ops\]' "$out.stderr.raw" | tail -n 1 || true)
    rm -f "$out.stderr.raw"
    printf '%-26s %s\n' "$slug" "${ops:-no-store-open}" >>"$OPS_CURRENT"
    SLUGS+=("$slug")
}

run_variant show-all
run_variant show-all-literal all
run_variant show-namespace scroll
run_variant show-namespace-stats scroll.stats
run_variant show-namespace-report scroll.report
run_variant show-report scroll.report.frame_attribution
run_variant show-scenario scroll.scenario.virtual_scroll --param "$BENCH_GOLDEN_PARAM"
run_variant show-scenario-diff scroll.scenario.virtual_scroll --param "$BENCH_GOLDEN_PARAM" --diff @last
run_variant show-run show run "$RUN_ID"
run_variant show-run-json show run "$RUN_ID" --json
run_variant runs runs
run_variant prune-dry prune --keep 5

if [[ $UPDATE -eq 1 ]]; then
    mkdir -p "$BENCH_GOLDEN_DIR"
    for slug in "${SLUGS[@]}"; do
        for kind in stdout stderr exit; do
            cp "$TMP/$slug.$kind" "$BENCH_GOLDEN_DIR/$slug.$kind"
        done
    done
    cp "$OPS_CURRENT" "$BENCH_GOLDEN_DIR/ops-baseline.txt"
    echo "recorded ${#SLUGS[@]} variants to $BENCH_GOLDEN_DIR"
    cat "$OPS_CURRENT"
    exit 0
fi

if [[ ! -f $BENCH_GOLDEN_DIR/ops-baseline.txt ]]; then
    echo "no golden set in $BENCH_GOLDEN_DIR; run with --update first" >&2
    exit 2
fi

status=0
for slug in "${SLUGS[@]}"; do
    for kind in stdout stderr exit; do
        golden=$BENCH_GOLDEN_DIR/$slug.$kind
        if [[ ! -f $golden ]]; then
            echo "missing golden file: $golden" >&2
            status=1
            continue
        fi
        if ! diff -u --label "golden/$slug.$kind" --label "current/$slug.$kind" \
            "$golden" "$TMP/$slug.$kind"; then
            status=1
        fi
    done
done

if [[ $status -eq 0 ]]; then
    echo "golden: ${#SLUGS[@]} variants match ($BENCH_GOLDEN_DIR)"
else
    echo "golden: differences detected" >&2
fi

if ! diff -u "$BENCH_GOLDEN_DIR/ops-baseline.txt" "$OPS_CURRENT"; then
    echo "note: op counters differ from baseline (expected between refactor steps)" >&2
fi

exit "$status"
