#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 1 ]]; then
    echo "Usage: $0 <input.bam> [threads]" >&2
    exit 1
fi

INPUT="$1"
THREADS="${2:-$(nproc 2>/dev/null || sysctl -n hw.logicalcpu 2>/dev/null || echo 1)}"

BAM_SORT_BIN="$(dirname "$0")/target/debug/bam-sort"
if [[ ! -x "$BAM_SORT_BIN" ]]; then
    BAM_SORT_BIN="$(dirname "$0")/target/release/bam-sort"
fi
if [[ ! -x "$BAM_SORT_BIN" ]]; then
    echo "error: bam-sort binary not found; run 'cargo build' first" >&2
    exit 1
fi

if ! command -v samtools &>/dev/null; then
    echo "error: samtools not found in PATH" >&2
    exit 1
fi

TMPDIR_BENCH=$(mktemp -d)
trap 'rm -rf "$TMPDIR_BENCH"' EXIT

OUT_BAMSORTTOOL="$TMPDIR_BENCH/out_bam_sort.bam"
OUT_SAMTOOLS="$TMPDIR_BENCH/out_samtools.bam"
TMPCHUNKS="$TMPDIR_BENCH/chunks"
mkdir -p "$TMPCHUNKS"

echo "Input:   $INPUT"
echo "Threads: $THREADS"
echo "Outputs: $TMPDIR_BENCH (cleaned up on exit)"
echo

run_timed() {
    local label="$1"; shift
    local start end elapsed
    start=$(date +%s%N)
    "$@"
    end=$(date +%s%N)
    elapsed=$(( (end - start) / 1000000 ))
    printf "%-20s %d ms\n" "$label" "$elapsed"
}

echo "--- Running bam-sort ---"
run_timed "bam-sort" \
    "$BAM_SORT_BIN" -@ "$THREADS" -T "$TMPCHUNKS" "$INPUT" "$OUT_BAMSORTTOOL"

echo
echo "--- Running samtools sort ---"
run_timed "samtools sort" \
    samtools sort -@ "$THREADS" -T "$TMPCHUNKS/st" -o "$OUT_SAMTOOLS" "$INPUT"

echo
echo "Output sizes:"
ls -lh "$OUT_BAMSORTTOOL" "$OUT_SAMTOOLS" | awk '{print $5, $9}'
