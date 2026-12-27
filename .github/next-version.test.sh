#!/usr/bin/env bash
# Cases for next-version.sh, each in a throwaway repository.
set -euo pipefail

script=$(cd "$(dirname "$0")" && pwd)/next-version.sh
repo=$(mktemp -d)
trap 'rm -rf "$repo"' EXIT
cd "$repo"
export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.invalid
export GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.invalid
git init -q

commit() { git -c commit.gpgsign=false commit -q --allow-empty -m "$1"; }
cargo() { echo "version = \"$1\"" >Cargo.toml; }
expect() {
  local got
  got=$("$script" 2>/dev/null | tr '\n' ' ') || got=refused
  [[ $got == "$2" ]] || { echo "FAIL $1: expected '$2', got '$got'" >&2; exit 1; }
  echo "ok $1"
}

cargo 0.1.0
commit one
expect "no tag" "version=0.1.0 latest=true "
git tag v0.1.0
expect "same commit already tagged" "version=0.1.0 latest=true "
commit two
expect "after v0.1.0" "version=0.1.1 latest=true "
git tag v0.1.9
commit three
expect "after v0.1.9" "version=0.1.10 latest=true "
git tag v0.1.10
cargo 0.2.0
commit four
expect "raised minor" "version=0.2.0 latest=true "
git tag v0.2.0
git checkout -q HEAD~1
cargo 0.1.0
expect "re-run of an older release" "version=0.1.10 latest=false "
git checkout -q HEAD~2
git tag -d v0.1.0 >/dev/null
expect "older commit that was never released" "refused"
