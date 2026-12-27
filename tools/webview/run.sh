#!/bin/sh
# Measures the interface in a real WKWebView, the app's own shell, and compares it with the limits of
# docs/redesign/5-architecture.md §5.12. About a minute. The window shows 4 pixels in the corner and takes no focus.
#   tools/webview/run.sh          list, diff, trace, idle and text
#   tools/webview/run.sh diff     one of them
# Exit code: 0 all within their limits, 3 one is over, anything else: it did not run.
# The scenes are samples written as the redesign is planned; each page that is replaced puts the real one in its place.
set -e
here=$(cd "$(dirname "$0")" && pwd)
root=$here/../..
out=$(mktemp -d "${TMPDIR:-/tmp}/tower-webview.XXXXXX")
trap 'rm -rf "$out"' EXIT
(cd "$root/apps/desktop" && OUT="$out/page" node_modules/.bin/vite build --config "$here/vite.config.mjs" --logLevel error)
cp "$here/index.html" "$root/docs/redesign/prototype/tokens.css" "$root/docs/redesign/prototype/ui.css" "$out/page/"
swiftc -O "$here/host.swift" -o "$out/host"
over=0
for scene in ${1:-list diff trace idle text}; do
  "$out/host" "$out/page/index.html" "$scene" >"$out/$scene.json"
  node "$here/check.mjs" "$scene" "$out/$scene.json" || {
    over=$?
    [ $over -eq 3 ] || exit $over
  }
done
exit $over
