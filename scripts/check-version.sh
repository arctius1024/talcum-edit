#!/usr/bin/env bash
# Checks that a release tag (v1.2.3) matches the version in every file that has one.
set -euo pipefail
cd "$(dirname "$0")/.."

want="${1#v}"
status=0
check() {
  if [ "$2" != "$want" ]; then
    echo "$1 has version $2, not $want" >&2
    status=1
  fi
}
check package.json "$(node -p 'require("./package.json").version')"
check package-lock.json "$(node -p 'require("./package-lock.json").version')"
check src-tauri/tauri.conf.json "$(node -p 'require("./src-tauri/tauri.conf.json").version')"
check src-tauri/Cargo.toml "$(sed -n 's/^version = "\(.*\)"/\1/p' src-tauri/Cargo.toml | head -n1)"
exit $status
