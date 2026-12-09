#!/usr/bin/env bash
#
# Prints the tag the next release gets, from the v* tags in the repo.
#
# Usage: scripts/next-tag.sh <patch|minor|major> [version]
#
# A version (such as 2.0.0 or 2.1.0-rc.1) wins over the bump. The first
# release needs one, because there is no tag to bump from. A bump from a
# pre-release tag is refused too: say which release it leads to instead.
set -euo pipefail

level="${1:?usage: scripts/next-tag.sh <patch|minor|major> [version]}"
version="${2:-}"
semver='^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$'

fail() {
  echo "next-tag: $*" >&2
  exit 1
}

if [[ -n "$version" ]]; then
  version="${version#v}"
  [[ "$version" =~ $semver ]] || fail "version $version is not semver, such as 2.0.0 or 2.1.0-rc.1"
  tag="v$version"
  if git rev-parse -q --verify "refs/tags/$tag" >/dev/null; then
    fail "tag $tag exists already"
  fi
  echo "$tag"
  exit 0
fi

# versionsort.suffix puts v2.0.0-rc.1 before v2.0.0.
latest="$(git -c versionsort.suffix=- tag --list 'v[0-9]*' --sort=-v:refname | head -n 1)"
[[ -n "$latest" ]] || fail "the repo has no v* tag to bump from: give the version, such as 2.0.0"
current="${latest#v}"
[[ "$current" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)$ ]] ||
  fail "the latest tag $latest is a pre-release or not semver: give the version"
major="${BASH_REMATCH[1]}" minor="${BASH_REMATCH[2]}" patch="${BASH_REMATCH[3]}"

case "$level" in
  patch) patch=$((patch + 1)) ;;
  minor) minor=$((minor + 1)) patch=0 ;;
  major) major=$((major + 1)) minor=0 patch=0 ;;
  *) fail "level $level is not patch, minor or major" ;;
esac
echo "v$major.$minor.$patch"
