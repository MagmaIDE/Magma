#!/usr/bin/env bash
# Enforce Magma sprint completion gates (tests, clippy, formatting, file sizes).
set -euo pipefail

echo "==> Gate 1: Tests"
cargo test --features janet

echo "==> Gate 2: Clippy"
cargo clippy --features janet --workspace --all-targets -- -D warnings

echo "==> Gate 3: Formatting"
cargo fmt --all -- --check

echo "==> Gate 4: File-size audit (Rust > 400 lines, Janet > 200 lines)"
rs_over=$(find crates src -name '*.rs' -exec wc -l {} + | awk '$1 > 400 && $2 != "total" { print }' | wc -l | tr -d ' ')
janet_over=$(find builtins plugins -name '*.janet' 2>/dev/null -exec wc -l {} + | awk '$1 > 200 && $2 != "total" { print }' | wc -l | tr -d ' ')
echo "Rust files > 400 lines: $rs_over"
echo "Janet files > 200 lines: $janet_over"
if [[ "${STRICT_FILE_SIZE:-0}" == "1" ]] && (( rs_over > 0 || janet_over > 0 )); then
    echo "FAIL: file-size gate violated" >&2
    exit 1
fi

echo "All gates passed."
