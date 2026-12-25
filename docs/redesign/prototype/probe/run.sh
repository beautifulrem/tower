#!/bin/sh
# 在真的 WKWebView 里跑三个场面，约一分钟。窗口只在屏幕右下角露 4 像素，不抢焦点。
#   docs/redesign/prototype/probe/run.sh            三个都跑
#   docs/redesign/prototype/probe/run.sh diff       只跑一个
set -e
here=$(cd "$(dirname "$0")" && pwd)
app=${APP:-$here/../../../../apps/desktop}
out=$(mktemp -d "${TMPDIR:-/tmp}/tower-probe.XXXXXX")
(cd "$app" && OUT="$out/page" node_modules/.bin/vite build --config "$here/vite.config.mjs" --logLevel error)
cp "$here/index.html" "$here/../tokens.css" "$here/../ui.css" "$out/page/"
swiftc -O "$here/host.swift" -o "$out/host"
for scene in ${1:-list diff trace}; do "$out/host" "$out/page/index.html" "$scene"; done
