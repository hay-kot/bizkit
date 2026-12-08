#!/usr/bin/env bash
# Writes the TypeScript types for openapi.json to the file given as $1.
# openapi-typescript needs the TypeScript 5 compiler API, which the web app's
# TypeScript 7 lacks, so it lives in its own package under web/tools.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$1"
cd "$root/web/tools/openapi-gen"
bun install --frozen-lockfile >/dev/null
bunx openapi-typescript "$root/openapi.json" -o "$out" >/dev/null
