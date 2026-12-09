#!/usr/bin/env bash
#
# Builds the multi-arch bizkit image (linux/amd64 and linux/arm64) from
# deploy/Dockerfile and pushes it as ghcr.io/hay-kot/bizkit:<version>.
#
# For trying a pre-release image before the first real release. The version
# must have a pre-release suffix, such as 2.0.0-alpha.1. The script never
# pushes latest or a plain version, so it cannot move what users pull by
# default. It expects you to be logged in to ghcr.io already.
#
# Usage: scripts/publish-prerelease.sh [--dry-run] <version>
#   --dry-run  build for this machine's architecture and load the image into
#              the local Docker daemon, as bizkit:<version>. Nothing is pushed.
set -euo pipefail

image="ghcr.io/hay-kot/bizkit"

usage() {
  echo "usage: scripts/publish-prerelease.sh [--dry-run] <version>" >&2
  exit 2
}

dry_run=false
version=""
for arg in "$@"; do
  case "$arg" in
    --dry-run) dry_run=true ;;
    -*) usage ;;
    *)
      [[ -z "$version" ]] || usage
      version="$arg"
      ;;
  esac
done
[[ -n "$version" ]] || usage

# The tag is the version as given, without a leading v, like the image tags
# goreleaser makes minus the v. A hyphen is what makes a semver pre-release.
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+-[0-9A-Za-z.-]+$ ]]; then
  echo "version must be semver with a pre-release suffix, such as 2.0.0-alpha.1: got '$version'" >&2
  exit 2
fi

root="$(git rev-parse --show-toplevel)"
cd "$root"

commit="$(git rev-parse HEAD)"
date="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
build_args=(
  --build-arg "BUILD_VERSION=$version"
  --build-arg "BUILD_COMMIT=$commit"
  --build-arg "BUILD_DATE=$date"
)

if $dry_run; then
  echo "==> dry run: building $image:$version for this machine and loading it locally"
  docker buildx build --file deploy/Dockerfile "${build_args[@]}" \
    --tag "bizkit:$version" --load .
  echo "built bizkit:$version, nothing pushed"
  exit 0
fi

metadata="$(mktemp)"
trap 'rm -f "$metadata"' EXIT

echo "==> building and pushing $image:$version"
docker buildx build --file deploy/Dockerfile "${build_args[@]}" \
  --platform linux/amd64,linux/arm64 \
  --tag "$image:$version" \
  --metadata-file "$metadata" --push .

digest="$(sed -n 's/.*"containerimage.digest": *"\([^"]*\)".*/\1/p' "$metadata")"
echo "pushed $image:$version"
echo "digest: $digest"
