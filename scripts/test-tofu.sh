#!/usr/bin/env bash
#
# Runs the Terraform provider's acceptance tests, then one OpenTofu
# apply of its example, against a fresh server.
#
# The server is the test-hooks binary on a temp data dir and a free port,
# so several checkouts can run at once. `dev seed` adds a workspace, a
# project and a write token; the provider uses that token, as a user would.
# The server serves its placeholder page, because no test here loads the
# web app.
#
# Usage: scripts/test-tofu.sh [go test args...]
set -euo pipefail

root="$(git rev-parse --show-toplevel)"
workdir="$(mktemp -d)"
server_pid=""

# shellcheck source=lib/server.sh
source "$root/scripts/lib/server.sh"

cleanup() {
  local code=$?
  if [[ $code -ne 0 && -s "$workdir/bizkit.log" ]]; then
    echo "server log:" >&2
    tail -50 "$workdir/bizkit.log" >&2 || true
  fi
  [[ -n "$server_pid" ]] && kill "$server_pid" 2>/dev/null || true
  wait 2>/dev/null || true
  rm -rf "$workdir"
}
trap cleanup EXIT

log "building bizkit with test hooks"
(cd "$root" && cargo build --locked -p bizkit --features test-hooks)
bin="$root/target/debug/bizkit"

port="$(free_port)"
endpoint="http://127.0.0.1:$port"
cat >"$workdir/bizkit.yaml" <<YAML
listen: 127.0.0.1:$port
public_url: $endpoint
data_dir: $workdir/data
auth:
  google:
    client_id: tofu
    allowed_domains: [bizkit.test]
    issuer: $endpoint/__test/oidc
YAML

BIZKIT_SECRETS_KEY="$(random_secrets_key)"
export BIZKIT_SECRETS_KEY
# The mise env sets debug, which floods the log dump on a failure.
export LOG_LEVEL=info
# The fake issuer ignores the client secret, but the config needs one to load.
export GOOGLE_CLIENT_SECRET=tofu-not-a-secret

namespace="tofu$(date +%s)"
log "seeding workspace team-$namespace"
"$bin" --no-color --config "$workdir/bizkit.yaml" dev seed --persona team --ns "$namespace" >"$workdir/manifest.json"

log "starting bizkit on $port"
"$bin" --no-color --config "$workdir/bizkit.yaml" serve >"$workdir/bizkit.log" 2>&1 &
server_pid=$!
wait_for bizkit "$endpoint/healthz" "$server_pid"

manifest() { node -e 'console.log(process.argv[2].split(".").reduce((v, k) => v[k], require(process.argv[1])))' "$workdir/manifest.json" "$1"; }
BIZKIT_ENDPOINT="$endpoint"
BIZKIT_TOKEN="$(manifest write_token.secret)"
BIZKIT_WORKSPACE_ID="$(manifest workspace.id)"
BIZKIT_PROJECT_ID="$(manifest project.id)"
BIZKIT_PROJECT_SLUG="$(manifest project.slug)"
tofu_bin="$(command -v tofu)"
export BIZKIT_ENDPOINT BIZKIT_TOKEN BIZKIT_WORKSPACE_ID BIZKIT_PROJECT_ID

log "running the acceptance tests"
(
  cd "$root/terraform-provider-bizkit"
  TF_ACC=1 TF_ACC_TERRAFORM_PATH="$tofu_bin" TF_ACC_PROVIDER_HOST=registry.opentofu.org TF_ACC_PROVIDER_NAMESPACE=hay-kot \
    go test ./... -run '^TestAcc' -count=1 -timeout 20m "$@"
)

log "building the provider for OpenTofu"
mkdir -p "$workdir/plugins" "$workdir/example"
(cd "$root/terraform-provider-bizkit" && go build -o "$workdir/plugins/terraform-provider-bizkit" .)
# dev_overrides points OpenTofu at the local build, so nothing is downloaded.
cat >"$workdir/tofurc" <<HCL
provider_installation {
  dev_overrides {
    "hay-kot/bizkit" = "$workdir/plugins"
  }
  direct {}
}
HCL
cp "$root"/terraform-provider-bizkit/examples/complete/*.tf "$workdir/example/"

tofu() {
  TF_CLI_CONFIG_FILE="$workdir/tofurc" TF_DATA_DIR="$workdir/tofu-data" TF_IN_AUTOMATION=1 \
    "$tofu_bin" -chdir="$workdir/example" "$@"
}

# No `tofu init`: with dev_overrides it only fails on the registry lookup,
# and OpenTofu advises against it.
log "tofu plan, apply and destroy"
vars=(-var "project_slug=$BIZKIT_PROJECT_SLUG")
tofu plan -input=false -out="$workdir/plan" "${vars[@]}"
tofu apply -input=false "$workdir/plan"
# A second plan must show nothing to do: exit code 2 means a diff.
tofu plan -input=false -detailed-exitcode "${vars[@]}"
tofu destroy -input=false -auto-approve "${vars[@]}"
