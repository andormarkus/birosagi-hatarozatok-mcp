#!/usr/bin/env bash
# Prints the version to release for HEAD (its own tag, else the next free patch of Cargo.toml's
# major.minor) and whether it is the highest one.
set -euo pipefail

tags='^v[0-9]+\.[0-9]+\.[0-9]+$'
series=$(sed -nE 's/^version = "([0-9]+\.[0-9]+)\..*/\1/p' Cargo.toml | head -n 1)
[[ $series ]] || { echo "no version in Cargo.toml" >&2; exit 1; }

version=$(git tag --points-at HEAD | grep -E "$tags" | sort -V | tail -n 1 | cut -c 2- || true)
if [[ ! $version ]]; then
  # An older commit re-run after a newer release must not become a higher version.
  if git tag --contains HEAD | grep -qE "$tags"; then
    echo "a newer commit is already released" >&2
    exit 1
  fi
  patch=$(git tag --list "v$series.*" | grep -E "$tags" | cut -d . -f 3 | sort -n | tail -n 1 || true)
  version=$series.$((${patch:--1} + 1))
fi
highest=$({ git tag --list | grep -E "$tags" || true; echo "v$version"; } | sort -V | tail -n 1)

echo "version=$version"
echo "latest=$([[ $highest == "v$version" ]] && echo true || echo false)"
