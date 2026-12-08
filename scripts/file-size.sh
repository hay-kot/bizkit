#!/usr/bin/env bash
# Fails when a Rust source file is over the line cap, so modules stay split by
# concern. Lines from the first `#[cfg(test)]` on don't count: tests may grow.
set -euo pipefail

cap="${FILE_SIZE_CAP:-600}"
root="$(cd "$(dirname "$0")/.." && pwd)"
status=0
while IFS= read -r -d '' file; do
  lines="$(awk '/^#\[cfg\(test\)\]/ { exit } { n++ } END { print n + 0 }' "$file")"
  if (( lines > cap )); then
    echo "${file#"$root/"}: $lines lines before tests (cap $cap)" >&2
    status=1
  fi
done < <(find "$root/crates" -path '*/target' -prune -o -name '*.rs' -print0)
exit "$status"
