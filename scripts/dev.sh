#!/usr/bin/env bash
#
# Runs the whole app locally: builds the web app, builds bizkit with test
# hooks, seeds sample data once and serves on localhost. Google sign-in goes
# to the fake issuer at /__test/oidc, so no real Google client is needed. For
# local use only.
#
# Usage: scripts/dev.sh        (PORT=9000 scripts/dev.sh for another port)
set -euo pipefail

root="$(git rev-parse --show-toplevel)"
cd "$root"
# shellcheck source=lib/server.sh
source "$root/scripts/lib/server.sh"

port="${PORT:-8080}"
data="$root/dev/data"
mkdir -p "$data"

log "building the web app"
mise run web:build

log "building bizkit with test hooks"
cargo build --locked -p bizkit --features test-hooks
bin="$root/target/debug/bizkit"

# The config names the port twice and the data dir relative to the root.
config="$data/bizkit.yaml"
sed "s/8080/$port/g; s|^data_dir: dev/data|data_dir: $data|" dev/bizkit.yaml >"$config"

# Generated once, so secrets sealed in the database survive restarts.
keyfile="$root/dev/secrets.key"
[[ -s "$keyfile" ]] || random_secrets_key >"$keyfile"
BIZKIT_SECRETS_KEY="$(cat "$keyfile")"
export BIZKIT_SECRETS_KEY
# The fake issuer ignores the client secret, but the config needs one to load.
export GOOGLE_CLIENT_SECRET=dev-not-a-secret
# Lets script fetches reach this server, so a script can post to the
# /__test/sink capture route instead of a real Discord webhook.
export BIZKIT_TEST_LOOPBACK_EGRESS=1

# Seeding a namespace twice fails, so the manifest marks it as done.
manifest="$data/seed.json"
if [[ ! -s "$manifest" ]]; then
  log "seeding the team persona"
  "$bin" --no-color --config "$config" dev seed --persona team --ns dev >"$manifest.tmp"
  mv "$manifest.tmp" "$manifest"
fi

log "sign in at http://localhost:$port as admin-dev@bizkit.test or member-dev@bizkit.test"
exec "$bin" --no-color --config "$config" serve
