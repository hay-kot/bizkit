#!/usr/bin/env bash
#
# Runs the Playwright suite against a fresh server.
#
# The server runs the binary itself, not a container, so the suite covers the
# single-binary layout releases ship. Each run gets its own temp data dir and
# a free port, so several checkouts can run at once. Google sign-in goes to
# the fake issuer that a `test-hooks` build serves at /__test/oidc.
#
# Usage: scripts/test-e2e.sh [playwright args...]
set -euo pipefail

root="$(git rev-parse --show-toplevel)"
workdir=""
server_pid=""

# shellcheck source=lib/server.sh
source "$root/scripts/lib/server.sh"

cleanup() {
  [[ -n "$server_pid" ]] && kill "$server_pid" 2>/dev/null || true
  wait 2>/dev/null || true
  [[ -n "$workdir" ]] && rm -rf "$workdir"
}
trap cleanup EXIT

log "building the web app"
(cd "$root" && mise run web:build)

log "installing the e2e packages and the browser"
(cd "$root/e2e" && bun install --frozen-lockfile >/dev/null && ./node_modules/.bin/playwright install chromium >/dev/null)

log "building bizkit with test hooks"
(cd "$root" && cargo build --locked -p bizkit --features test-hooks)
bin="$root/target/debug/bizkit"

workdir="$(mktemp -d)"
port="$(free_port)"
# localhost, not 127.0.0.1: the browser, the CSRF origin check and the fake
# issuer must all see the same origin.
base_url="http://localhost:$port"

cat >"$workdir/bizkit.yaml" <<YAML
listen: 127.0.0.1:$port
public_url: $base_url
data_dir: $workdir/data
# Every test client sends its own X-Forwarded-For, so the per-client sign-in and
# invite limits count each test apart instead of the whole suite as one client.
trusted_proxies: [127.0.0.1/32, "::1/128"]
auth:
  google:
    client_id: e2e
    allowed_domains: [bizkit.test]
    issuer: $base_url/__test/oidc
  email:
    from: "bizkit <signin@bizkit.test>"
    transport: { test_sink: {} }
    policies:
      - { name: team, matches: ["*@bizkit.test"], sign_up: true }
      - { name: closed, matches: ["*@nosignup.test"], sign_up: false }
YAML

BIZKIT_SECRETS_KEY="$(random_secrets_key)"
export BIZKIT_SECRETS_KEY
# The fake issuer ignores the client secret, but the config needs one to load.
export GOOGLE_CLIENT_SECRET=e2e-not-a-secret
# Lets script fetches reach the test sink on this machine. Only a test-hooks
# build reads it.
export BIZKIT_TEST_LOOPBACK_EGRESS=1

log "starting bizkit on $port"
"$bin" --no-color --config "$workdir/bizkit.yaml" serve >"$workdir/bizkit.log" 2>&1 &
server_pid=$!
wait_for bizkit "http://127.0.0.1:$port/healthz" "$server_pid"

export BASE_URL="$base_url"
export E2E_SEED_CMD="$bin --config $workdir/bizkit.yaml dev"

log "running playwright"
status=0
(cd "$root/e2e" && ./node_modules/.bin/playwright test "$@") || status=$?
if [[ $status -ne 0 ]]; then
  mkdir -p "$root/e2e/test-results" && cp "$workdir/bizkit.log" "$root/e2e/test-results/bizkit.log" || true
  echo "server log copied to e2e/test-results/bizkit.log" >&2
fi
exit "$status"
