#!/bin/sh
# Ask a published site for its page, script and wasm, and check the headers
# eCad needs: `check_site.sh https://ecad.do.id.au`.
set -eu
site=$1

# A new address can take a few minutes to answer.
tries=0
until curl -sSf -o /dev/null "$site/"; do
  tries=$((tries + 1))
  [ "$tries" -lt 30 ] || { echo "$site doesn't answer"; exit 1; }
  sleep 20
done

has() { # HEADERS WANTED
  echo "$1" | grep -qi "^$2" || { echo "Missing: $2"; echo "$1"; exit 1; }
}

page=$(curl -sSI "$site/")
has "$page" "cross-origin-opener-policy: same-origin"
has "$page" "cross-origin-embedder-policy: require-corp"
js=$(curl -sSf "$site/" | grep -oE 'assets/ecad-[0-9a-f]+\.js' | head -1)
wasm=$(curl -sSf --compressed "$site/$js" | grep -oE 'ecad_bg-[0-9a-f]+\.wasm' | head -1)
[ -n "$wasm" ] || { echo "The page's script names no wasm"; exit 1; }
headers=$(curl -sSI -H 'Accept-Encoding: br' "$site/assets/$wasm")
has "$headers" "HTTP/[0-9.]* 200"
has "$headers" "content-type: application/wasm"
has "$headers" "content-encoding: br"
has "$headers" "cross-origin-embedder-policy: require-corp"
has "$headers" "cache-control: .*immutable"
echo "$site is up: $js, $wasm"
