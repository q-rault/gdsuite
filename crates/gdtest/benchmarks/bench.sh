#!/usr/bin/env bash
# benchmarks/bench.sh — time gdtest, GUT and gdUnit4 on the same tests.
#
# The tests are GdTest files from the project under test. For GUT and gdUnit4 they
# are converted with transpile.py first, so every runner executes the same test
# bodies. That also means this measures runner overhead on gdtest-style tests,
# not how GUT or gdUnit4 perform on suites written for them.
#
# Writes one TSV line per result to stdout:
#   category  tool  j  total  passed  median_ms  min_ms  max_ms
# Pipe into benchmarks/report.py for the formatted table.
#
# Usage:
#   benchmarks/bench.sh [--tests DIR | --manifest FILE] [--category NAME[,NAME]]
#                       [--tool gdtest,gut,gdunit4,gut-rt,gdunit4-rt|all]
#                       [-j JOBS] [--j-sweep] [--runs N] [--no-warmup]
#
# Which tests run:
#   --manifest FILE   one "path/to/test.gd [file|test] [category]" line per file,
#                     paths relative to GODOT_PROJECT_PATH; isolation defaults to
#                     file, category to "all"
#   --tests DIR       every `extends GdTest` file under DIR (relative to the project),
#                     file isolation, one "all" category. Default: test
#
# Counts are read from each runner's JUnit output, never assumed. A tool whose
# passed count differs from gdtest's is shown but kept out of the speed summary.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
GDTEST_ROOT="$(dirname "$SCRIPT_DIR")"

if [[ -f "$GDTEST_ROOT/.env" ]]; then source "$GDTEST_ROOT/.env"; fi

# GODOT_PROJECT_PATH — Godot project to benchmark (your game repo).
# BENCH_PROJECT_PATH is accepted as a legacy alias.
: "${GODOT_PROJECT_PATH:=${BENCH_PROJECT_PATH:-}}"
: "${GODOT_PROJECT_PATH:?set GODOT_PROJECT_PATH=/path/to/benchmark-project}"
: "${GDTEST_BIN:=$GDTEST_ROOT/../.../../target/release/gdtest}"
: "${GODOT_EXE:?GODOT_EXE must be set in .env or environment}"
: "${GDTEST_HARNESS:=addons/gdtest/gdtest_worker.gd}"
: "${RUNS:=${BENCH_RUNS:-3}}"
: "${JOBS:=4}"
: "${PYTHON3:=python3}"
: "${TOOL_TIMEOUT:=600}"
export PYTHONUTF8=1

[[ -x "$GDTEST_BIN" ]] || { echo "missing $GDTEST_BIN — run: cargo build -p gdtest --release" >&2; exit 1; }

TRANSPILE="$SCRIPT_DIR/transpile.py"
_BENCH_REL=".gdtest_bench"
BENCH_TMP="$GODOT_PROJECT_PATH/$_BENCH_REL"
# gdUnit4 resolves -rd against the project even when the path is absolute, so its
# reports go to a project-relative dir that is removed on exit.
_GDUNIT4_RD_REL=".gdtest_bench_reports"
OUT_TMP="$(mktemp -d "${TMPDIR:-/tmp}/gdtest-bench.XXXXXX")"
trap 'rm -rf "$BENCH_TMP" "$GODOT_PROJECT_PATH/$_GDUNIT4_RD_REL" "$OUT_TMP"' EXIT

# ── Arg parsing ───────────────────────────────────────────────────────────────
CATEGORIES=""
TOOLS="gdtest,gut,gdunit4"
J_SWEEP=false
WARMUP=true
MANIFEST=""
TESTS_DIR="test"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --category)  CATEGORIES="$2"; shift 2 ;;
        --tool)      TOOLS="$2";      shift 2 ;;
        -j)          JOBS="$2";       shift 2 ;;
        --j-sweep)   J_SWEEP=true;    shift ;;
        --runs)      RUNS="$2";       shift 2 ;;
        --no-warmup) WARMUP=false;    shift ;;
        --manifest)  MANIFEST="$2";   shift 2 ;;
        --tests)     TESTS_DIR="$2";  shift 2 ;;
        *) echo "Unknown argument: $1" >&2; exit 1 ;;
    esac
done
[[ "$TOOLS" == "all" ]] && TOOLS="gdtest,gut,gdunit4,gut-rt,gdunit4-rt"

# ── Test selection: "path<TAB>isolation<TAB>category" lines ──────────────────
SELECTION="$OUT_TMP/selection.tsv"
if [[ -n "$MANIFEST" ]]; then
    while read -r path iso cat _rest; do
        [[ -z "${path:-}" || "$path" == \#* ]] && continue
        printf '%s\t%s\t%s\n' "$path" "${iso:-file}" "${cat:-all}"
    done < "$MANIFEST" > "$SELECTION"
else
    ( cd "$GODOT_PROJECT_PATH" && grep -rlE '^[[:space:]]*extends[[:space:]]+GdTest[[:space:]]*$' "$TESTS_DIR" --include='*.gd' | sort ) \
        | while read -r path; do printf '%s\tfile\tall\n' "$path"; done > "$SELECTION"
fi
[[ -s "$SELECTION" ]] || { echo "no GdTest files selected (check --tests or --manifest)" >&2; exit 1; }

if [[ -z "$CATEGORIES" ]]; then
    CATEGORIES="$(cut -f3 "$SELECTION" | awk '!seen[$0]++' | paste -sd, -)"
fi
IFS=',' read -ra active_cats  <<< "$CATEGORIES"
IFS=',' read -ra active_tools <<< "$TOOLS"
echo "== $(wc -l < "$SELECTION" | tr -d ' ') test files, categories: $CATEGORIES ==" >&2

files_for() {  # files_for CATEGORY ISOLATION
    awk -F'\t' -v c="$1" -v i="$2" '$2 == i && (c == "all" || $3 == c) {print $1}' "$SELECTION"
}

# ── Helpers ───────────────────────────────────────────────────────────────────
# Milliseconds since epoch. `date +%s%3N` is GNU-only (macOS prints a literal "3N").
now_ms() { perl -MTime::HiRes=time -e 'printf "%d\n", time()*1000'; }

stats() {  # stats MS... -> "median|min|max"
    printf '%s\n' "$@" | sort -n | awk '{a[NR]=$1} END{print a[int((NR+1)/2)] "|" a[1] "|" a[NR]}'
}

safe_timeout() {
    local secs="$1"; shift
    if   command -v gtimeout >/dev/null 2>&1; then gtimeout "$secs" "$@"
    elif command -v timeout  >/dev/null 2>&1; then timeout  "$secs" "$@"
    else perl -e 'alarm shift; exec @ARGV' "$secs" "$@"
    fi
}

# junit_counts PATH... -> "total|passed" summed over every JUnit file given.
junit_counts() {
    "$PYTHON3" - "$@" <<'PY'
import sys, xml.etree.ElementTree as ET
total = passed = 0
for path in sys.argv[1:]:
    try:
        root = ET.parse(path).getroot()
    except Exception:
        continue
    for case in root.iter("testcase"):
        total += 1
        if not any(child.tag in ("failure", "error", "skipped") for child in case):
            passed += 1
print(f"{total}|{passed}")
PY
}

# time_cmd CMD... -> "median|min|max" over RUNS timed runs.
time_cmd() {
    local -a times=()
    for (( run=1; run<=RUNS; run++ )); do
        local t0 t1; t0=$(now_ms)
        safe_timeout "$TOOL_TIMEOUT" "$@" >/dev/null 2>&1 || true
        t1=$(now_ms); times+=("$(( t1 - t0 ))")
    done
    stats "${times[@]}"
}

sum_results() {  # sum_results "m|n|x|t|p" ... -> element-wise sum
    printf '%s\n' "$@" | awk -F'|' '{for(i=1;i<=NF;i++) s[i]+=$i; n=NF} END{for(i=1;i<=n;i++) printf "%s%d", (i>1?"|":""), s[i]; print ""}'
}

stage() {  # stage TARGET FILE... : transpile GdTest files into BENCH_TMP
    rm -rf "$BENCH_TMP"; mkdir -p "$BENCH_TMP"
    local target="$1"; shift
    for f in "$@"; do
        "$PYTHON3" "$TRANSPILE" --target "$target" "$GODOT_PROJECT_PATH/$f" > "$BENCH_TMP/$(basename "$f")"
    done
    "$GODOT_EXE" --path "$GODOT_PROJECT_PATH" --headless --import >/dev/null 2>&1 || true
}

# ── Runners — each prints "median|min|max|total|passed" ──────────────────────
# Every runner does one untimed probe run first: it warms caches and gives the counts.

run_gdtest() {  # run_gdtest ISOLATION JOBS FILE...
    local iso="$1" jobs="$2"; shift 2
    local -a cmd=("$GDTEST_BIN" --godot-exe "$GODOT_EXE" --project-path "$GODOT_PROJECT_PATH"
                  --harness "$GDTEST_HARNESS" --no-auto-import -j "$jobs" --isolation "$iso" "$@")
    local xml="$OUT_TMP/gdtest.xml"
    safe_timeout "$TOOL_TIMEOUT" "${cmd[@]}" --reporter junit > "$xml" 2>/dev/null || true
    echo "$(time_cmd "${cmd[@]}")|$(junit_counts "$xml")"
}

run_gut() {  # run_gut FILE...
    stage gut "$@"
    local -a cmd=("$GODOT_EXE" --path "$GODOT_PROJECT_PATH" --headless
                  -s res://addons/gut/gut_cmdln.gd -- "-gdir=res://$_BENCH_REL" -gexit)
    local xml="$OUT_TMP/gut.xml"; rm -f "$xml"
    safe_timeout "$TOOL_TIMEOUT" "${cmd[@]}" "-gjunit_xml_file=$xml" >/dev/null 2>&1 || true
    echo "$(time_cmd "${cmd[@]}")|$(junit_counts "$xml")"
}

run_gdunit4() {  # run_gdunit4 FILE...
    stage gdunit4 "$@"
    local rd="$GODOT_PROJECT_PATH/$_GDUNIT4_RD_REL"; rm -rf "$rd"
    local -a cmd=("$GODOT_EXE" --path "$GODOT_PROJECT_PATH" --headless
                  -s res://addons/gdUnit4/bin/GdUnitCmdTool.gd -a "$_BENCH_REL" --ignoreHeadlessMode -c
                  -rd "$_GDUNIT4_RD_REL")
    safe_timeout "$TOOL_TIMEOUT" "${cmd[@]}" >/dev/null 2>&1 || true
    local -a xmls=()
    while IFS= read -r x; do xmls+=("$x"); done < <(find "$rd" -name '*.xml' 2>/dev/null)
    echo "$(time_cmd "${cmd[@]}")|$(junit_counts "${xmls[@]+"${xmls[@]}"}")"
}

# Round trip: GdTest → GUT/gdUnit4 → GdTest, run with gdtest. Checks transpile.py, not speed.
run_roundtrip() {  # run_roundtrip VIA ISOLATION JOBS FILE...
    local via="$1" iso="$2" jobs="$3"; shift 3
    rm -rf "$BENCH_TMP"; mkdir -p "$BENCH_TMP"
    local -a rt=()
    for f in "$@"; do
        local base; base=$(basename "$f")
        "$PYTHON3" "$TRANSPILE" --target "$via" "$GODOT_PROJECT_PATH/$f" > "$OUT_TMP/via_$base"
        "$PYTHON3" "$TRANSPILE" --source "$via" "$OUT_TMP/via_$base" > "$BENCH_TMP/rt_$base"
        rt+=("$_BENCH_REL/rt_$base")
    done
    "$GODOT_EXE" --path "$GODOT_PROJECT_PATH" --headless --import >/dev/null 2>&1 || true
    run_gdtest "$iso" "$jobs" "${rt[@]}"
}

run_one() {
    local cat="$1" tool="$2" jobs="$3"
    local -a fa=() fb=()
    while IFS= read -r f; do [[ -n "$f" ]] && fa+=("$f"); done < <(files_for "$cat" file)
    while IFS= read -r f; do [[ -n "$f" ]] && fb+=("$f"); done < <(files_for "$cat" test)
    (( ${#fa[@]} + ${#fb[@]} )) || { echo "  [$cat] no files" >&2; return; }

    printf '  [%-10s] %-10s ... ' "$cat" "$tool" >&2
    local result j_col="$jobs"
    case "$tool" in
        gdtest|gut-rt|gdunit4-rt)
            local -a parts=()
            for iso in file test; do
                local -a set=()
                [[ "$iso" == file ]] && set=("${fa[@]+"${fa[@]}"}") || set=("${fb[@]+"${fb[@]}"}")
                (( ${#set[@]} )) || continue
                if [[ "$tool" == gdtest ]]; then parts+=("$(run_gdtest "$iso" "$jobs" "${set[@]}")")
                else parts+=("$(run_roundtrip "${tool%-rt}" "$iso" "$jobs" "${set[@]}")")
                fi
            done
            result=$(sum_results "${parts[@]}")
            ;;
        gut)
            [[ -d "$GODOT_PROJECT_PATH/addons/gut" ]] || { echo "skipped (addons/gut not installed)" >&2; return; }
            result=$(run_gut "${fa[@]+"${fa[@]}"}" "${fb[@]+"${fb[@]}"}"); j_col=1 ;;
        gdunit4)
            [[ -d "$GODOT_PROJECT_PATH/addons/gdUnit4" ]] || { echo "skipped (addons/gdUnit4 not installed)" >&2; return; }
            result=$(run_gdunit4 "${fa[@]+"${fa[@]}"}" "${fb[@]+"${fb[@]}"}"); j_col=1 ;;
        *) echo "unknown tool $tool" >&2; return ;;
    esac

    local med min max total passed
    IFS='|' read -r med min max total passed <<< "$result"
    printf '%dms  (min %dms  max %dms)  %s/%s passed\n' "$med" "$min" "$max" "$passed" "$total" >&2
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$cat" "$tool" "$j_col" "$total" "$passed" "$med" "$min" "$max"
}

# ── Entry point ───────────────────────────────────────────────────────────────
if $WARMUP; then
    echo "== Warm-up: Godot import cache ==" >&2
    "$GODOT_EXE" --path "$GODOT_PROJECT_PATH" --headless --import >/dev/null 2>&1 || true
fi

run_sweep() {  # run_sweep JOBS [gdtest-only]
    for cat in "${active_cats[@]}"; do
        for tool in "${active_tools[@]}"; do
            [[ -n "${2:-}" && "$tool" != gdtest ]] && continue
            run_one "$cat" "$tool" "$1"
        done
    done
}

if $J_SWEEP; then
    # GUT and gdUnit4 run in one process whatever -j is, so time them once.
    first=true
    for j in 1 4 8; do
        echo "══ j=$j ════════════════════════════════════════════" >&2
        if $first; then run_sweep "$j"; first=false; else run_sweep "$j" gdtest-only; fi
    done
else
    run_sweep "$JOBS"
fi
