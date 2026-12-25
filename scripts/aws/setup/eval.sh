#!/usr/bin/env bash
# setup/eval.sh — runs ON THE INSTANCE, from ~/ecad, once the working tree
# is unpacked there: packages, rustup with the repo's toolchain, the KiCad
# corpus at the laptop's commit, and a release build of ecad-eval alone
# (it needs ecad-core and nothing of GPUI, so no UI libraries).
#
# Usage: setup/eval.sh <corpus-commit>
# Safe to run again on the same box: every step skips what is there.

set -euo pipefail
COMMIT="${1:?usage: setup/eval.sh <corpus-commit>}"
CORPUS_URL="https://github.com/punkfab/pcb-corpus.git"
CORPUS="$HOME/pcb-corpus"

step() { printf '\n── %s\n' "$*"; }

step "packages"
if ! command -v cc >/dev/null || ! command -v git >/dev/null; then
    sudo DEBIAN_FRONTEND=noninteractive apt-get update -qq
    sudo DEBIAN_FRONTEND=noninteractive apt-get install -yq \
        build-essential pkg-config git curl btop ca-certificates >/tmp/apt.log 2>&1 || { cat /tmp/apt.log; exit 1; }
fi
cc --version | head -1

step "rust"
if [ ! -x "$HOME/.cargo/bin/rustup" ]; then
    curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none >/dev/null
fi
# shellcheck disable=SC1091
. "$HOME/.cargo/env"
cd "$HOME/ecad"
# rust-toolchain.toml names the channel (one nightly); install it explicitly,
# since newer rustup no longer does so on first use.
rustup toolchain install 2>/dev/null || rustup show active-toolchain
rustc -V

step "corpus at $COMMIT"
if [ ! -d "$CORPUS/.git" ]; then
    git clone -q "$CORPUS_URL" "$CORPUS"
fi
if ! git -C "$CORPUS" cat-file -e "$COMMIT^{commit}" 2>/dev/null; then
    git -C "$CORPUS" fetch -q origin
fi
git -C "$CORPUS" checkout -q --detach "$COMMIT"
echo "$(git -C "$CORPUS" rev-parse --short HEAD), $(find "$CORPUS/boards" -name board.kicad_pcb | wc -l) boards"

step "build"
cargo build --release -q -p ecad-eval
ls -l target/release/ecad-eval | awk '{print $5, $9}'
