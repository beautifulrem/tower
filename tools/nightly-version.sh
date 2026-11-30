#!/usr/bin/env bash
# The nightly version of HEAD: a prerelease of the next patch after the version
# the three manifests agree on (the last release; RELEASING.md bumps them when
# releasing), numbered by the commits on main's first-parent line. After 0.1.0
# comes 0.1.1-nightly.305: above 0.1.0, below any next release, and every later
# commit on main gets a higher number.
#
#   tools/nightly-version.sh            prints it
#   tools/nightly-version.sh --stamp    also writes it into the Cargo workspace,
#                                       tauri.conf.json and package.json
#
# Stamping is for a CI build only (.github/workflows/nightly.yml): never commit
# a stamped tree. Needs the full history (a shallow clone counts wrong).
set -euo pipefail
cd "$(dirname "$0")/.."

conf_file=apps/desktop/src-tauri/tauri.conf.json
pkg_file=apps/desktop/package.json

json_version() { node -p 'JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).version' "$1"; }
cargo_version() { sed -n '/^\[workspace\.package\]/,/^\[/{s/^version = "\(.*\)"$/\1/p;}' Cargo.toml; }

conf=$(json_version "$conf_file")
pkg=$(json_version "$pkg_file")
cargo=$(cargo_version)
if [ "$conf" != "$pkg" ] || [ "$conf" != "$cargo" ]; then
  echo "versions disagree: $conf_file $conf, $pkg_file $pkg, Cargo.toml $cargo" >&2
  exit 1
fi
if ! [[ $conf =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "base version '$conf' is not plain x.y.z" >&2
  exit 1
fi
if [ "$(git rev-parse --is-shallow-repository)" = true ]; then
  echo "shallow clone: the commit count would be wrong (fetch the full history)" >&2
  exit 1
fi

IFS=. read -r major minor patch <<<"$conf"
version="$major.$minor.$((patch + 1))-nightly.$(git rev-list --count --first-parent HEAD)"

if [ "${1:-}" = --stamp ]; then
  for f in "$conf_file" "$pkg_file"; do
    V="$version" node -e '
      const fs = require("fs"), f = process.argv[1];
      const j = JSON.parse(fs.readFileSync(f, "utf8"));
      j.version = process.env.V;
      fs.writeFileSync(f, JSON.stringify(j, null, 2) + "\n");
    ' "$f"
  done
  V="$version" perl -0pi -e 's/(\[workspace\.package\]\nversion = ")[^"]*"/$1$ENV{V}"/' Cargo.toml
  for got in "$(json_version "$conf_file")" "$(json_version "$pkg_file")" "$(cargo_version)"; do
    if [ "$got" != "$version" ]; then
      echo "stamping failed: found '$got', wanted '$version'" >&2
      exit 1
    fi
  done
fi

echo "$version"
