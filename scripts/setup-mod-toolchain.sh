#!/usr/bin/env bash
# Fetch what scripts/build-mod.sh needs, into ../toolchain and ../references (outside the repo). Safe to run twice.
# Downloads Microsoft's C++ runtime and Windows SDK (xwin), which accepts Microsoft's licence:
# https://go.microsoft.com/fwlink/?LinkId=2086102
# Nothing is installed system-wide.
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
tools=$(cd "$repo/.." && pwd)/toolchain
refs=$(cd "$repo/.." && pwd)/references
rust=1.100.1
mkdir -p "$tools" "$refs"

[ -x "$tools/xwin/bin/xwin" ] || cargo install xwin --locked --root "$tools/xwin"
[ -f "$tools/xwin/sdk/.complete" ] || {
    "$tools/xwin/bin/xwin" --accept-license --cache-dir "$tools/xwin/cache" splat --output "$tools/xwin/sdk"
    touch "$tools/xwin/sdk/.complete"
}

# A private Rust with the Windows target: Arch's rustc rejects the official Windows std, and this leaves the
# system Rust alone.
export RUSTUP_HOME="$tools/rustup" CARGO_HOME="$tools/cargo"
if [ ! -x "$CARGO_HOME/bin/rustup" ]; then
    tmp=$(mktemp -d)
    url=https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init
    curl -fsSL "$url" -o "$tmp/rustup-init"
    echo "$(curl -fsSL "$url.sha256" | cut -d' ' -f1)  $tmp/rustup-init" | sha256sum -c -
    chmod +x "$tmp/rustup-init"
    "$tmp/rustup-init" -y --no-modify-path --profile minimal --default-toolchain "$rust" \
        --target x86_64-pc-windows-msvc
    rm -rf "$tmp"
fi

# fetch <dir> <url> <ref>: only when missing
fetch() {
    [ -d "$1" ] && return
    git -c credential.helper='!gh auth git-credential' clone --filter=blob:none "$2" "$1"
    git -C "$1" -c advice.detachedHead=false checkout "$3"
}
fetch "$refs/RE-UE4SS-d935b5b" https://github.com/UE4SS-RE/RE-UE4SS.git d935b5b23bac03b65c14ae38382b02007204cc2e
# Epic-derived headers: never commit them, never fetch their `upstream` remote (gigabytes of engine history)
fetch "$refs/UEPseudo-d09b721" https://github.com/Re-UE4SS/UEPseudo.git d09b7218bfe7392adeffb500fdeee0b42ca1cd27
fetch "$refs/imguicolorTextEdit-src" https://github.com/UE4SS-RE/ImGuiColorTextEdit.git 6d943aba9f7cef05da80b86dbb0253b63818f95c
# the ImGui version UE4SS d935b5b was built with (ignored by git)
fetch "$repo/third-party/imgui-1.89" https://github.com/ocornut/imgui.git v1.89
# Zydis (MIT) with its Zycore submodule, at UE4SS d935b5b's pin: UE4SS's headers include it
[ -d "$refs/zydis-v4.1.0" ] || git -c advice.detachedHead=false clone --depth 1 --branch v4.1.0 \
    --recurse-submodules --shallow-submodules https://github.com/zyantific/zydis.git "$refs/zydis-v4.1.0"
echo "mod toolchain ready"
