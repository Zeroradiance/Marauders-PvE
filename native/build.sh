#!/bin/sh
# Builds the native DLLs with MinGW-w64 GCC (Git Bash on Windows with WinLibs, or Linux with the mingw-w64 package).
#   build.sh [target] [suffix] [outdir]
#     target   pvenative (default), pvepatch, pvenet, or all (the three shipped DLLs)
#     suffix   pvenative only: "2" -> pvenative2.dll talking through native2_cmd.txt (the game keeps a loaded DLL locked)
#     outdir   where the DLLs go (default native/); CI builds to a temp folder so the committed DLLs stay as they are
# Compiler: $CC, else x86_64-w64-mingw32-gcc from PATH, else gcc (WinLibs gcc targets Windows), else the winget
# WinLibs package of whoever runs this.
set -e
TARGET="${1:-pvenative}"
SUFFIX="$2"
# The old form `build.sh 2` (suffix only) still builds pvenative2.dll.
case "$TARGET" in pvenative|pvepatch|pvenet|pvefast|pvecp|pvesr|pveoverlay|steamshim|steamproxy|all) ;; *) SUFFIX="$TARGET"; TARGET=pvenative ;; esac
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="${3:-$HERE}"
mkdir -p "$OUT"
if [ -z "$CC" ]; then
  if command -v x86_64-w64-mingw32-gcc >/dev/null; then
    CC=x86_64-w64-mingw32-gcc
  elif [ -x "$HOME/Projects/marauders/toolchain/llvm-mingw-20261215-msvcrt-ubuntu-22.04-x86_64/bin/x86_64-w64-mingw32-clang" ]; then
    # portable llvm-mingw (this PC has no mingw-w64 gcc); host gcc must NOT win —
    # it would build a Linux object wearing a .dll name.
    CC="$HOME/Projects/marauders/toolchain/llvm-mingw-20261215-msvcrt-ubuntu-22.04-x86_64/bin/x86_64-w64-mingw32-clang"
  else
    command -v gcc >/dev/null ||
      export PATH="$PATH:$(ls -d "$LOCALAPPDATA"/Microsoft/WinGet/Packages/BrechtSanders*/mingw64/bin 2>/dev/null | head -1)"
    if command -v x86_64-w64-mingw32-gcc >/dev/null; then CC=x86_64-w64-mingw32-gcc; else CC=gcc; fi
  fi
fi
ROOT="$(cd "$HERE/.." && (pwd -W 2>/dev/null || pwd))/"
FLAGS="-shared -O2 -Wall -Wextra"

build() {
  case "$1" in
    # In-memory code patches; kernel32 and the CRT only.
    pvepatch)  $CC $FLAGS -o "$OUT/pvepatch.dll" "$HERE/pvepatch.c" ;;
    # WinHTTP hooks: winhttp is reached through the import tables it rewrites (not linked); DNS hooks need ws2_32.
    pvenet)    $CC $FLAGS -o "$OUT/pvenet.dll" "$HERE/pvenet.c" -lws2_32 ;;
    # Control plane (docs/NATIVE-CONTROL-PLANE.md): extern-C door via package.loadlib;
    # concern 2 settles raid tallies over WinHTTP.
    pvecp)     $CC $FLAGS -o "$OUT/pvecp.dll" "$HERE/pvecp.c" -lwinhttp ;;
    # Offline steam_api64.dll replacement (user decision 2026-12-22, option 1): the real
    # shim's pipe step fails offline ("create pipe failed" + error dialog); this one's
    # non-zero SteamInternal_ContextInit makes the exe skip SteamAPI_Init entirely.
    steamshim) $CC $FLAGS -o "$OUT/steamshim.dll" "$HERE/steamshim.c" ;;
    # Offline pipe-race fix (2026-12-24): thin forwarder that loads as steam_api64.dll,
    # preloads the emu under the pipe step's search-skipped name at process attach, and
    # forwards every export to the real dll staged as C:\steamemu\steamreal.dll.
    steamproxy) $CC $FLAGS -o "$OUT/steamproxy.dll" "$HERE/steamproxy.c" ;;
    # Dev helper: needs the repo root baked in for its command/reply files.
    pvenative) $CC $FLAGS -DPVE_ROOT="\"$ROOT\"" -DPREFIX="\"native$SUFFIX\"" -o "$OUT/pvenative$SUFFIX.dll" "$HERE/pvenative.c" ;;
    # SR layer (T9): UE4SS native mod (Luma spec, increment 1 = DX11 device capture).
    # UE4SS ABI headers from the reverse-engineering reference; msvcrt CRT matches UE4SS.dll.
    pvesr)    CXX="$CC"; case "$CXX" in *clang) CXX="${CXX%-clang}-clang++";; *gcc) CXX="${CXX%-gcc}-g++";; esac;
              DEPS_INC=""; for d in "$ROOT/../references/ue4ss-re-src/deps/first/"*/include; do DEPS_INC="$DEPS_INC -I$d"; done;
              # -static: the game env has no libc++.dll/libunwind.dll; the spike ships with
              # only UE4SS+kernel32 deps, so the C++ runtime must be baked in.
              $CXX $FLAGS -static -I"$HERE/pvesr/stub_inc" -I"$ROOT/../references/ue4ss-re-src/UE4SS/include" $DEPS_INC -o "$OUT/pvesr.dll" "$HERE/pvesr/dllmain.cpp" ;;
    # Native overlay carrier (2026-12-24, v2): UE4SS C++ mod that draws through
    # UE4SS's own ImGui overlay (register_tab, the sanctioned door mechanism) and
    # toggles SHIFT+TAB with our own WH_KEYBOARD_LL hook. Statically compiles
    # imgui v1.89 (the version the shipped loader's internal imgui is built from,
    # same as the options-door CI) and links the three-export import stub in
    # third-party/ue4ss-import/ (wine dlltool over the shipped UE4SS.dll exports).
    pveoverlay)
              CXX="$CC"; case "$CXX" in *clang) CXX="${CXX%-clang}-clang++";; *gcc) CXX="${CXX%-gcc}-g++";; esac;
              # stub_inc first (the pvesr recipe): minimal CppUserModBase that avoids
              # the real headers' MSVC-only CRT/format code; register_tab is declared
              # there and binds to the shipped DLL via the import stub lib.
              DEPS_INC=""; for d in "$ROOT/../references/ue4ss-re-src/deps/first/"*/include; do DEPS_INC="$DEPS_INC -I$d"; done;
              IMG="$ROOT/third-party/imgui-1.89"
              $CXX $FLAGS -static -DUNICODE -D_UNICODE -std=c++20 \
                -I"$HERE/pvesr/stub_inc" \
                -I"$ROOT/../references/ue4ss-re-src/UE4SS/include" \
                $DEPS_INC \
                -I"$IMG" \
                -o "$OUT/pveoverlay.dll" "$HERE/pveoverlay/dllmain.cpp" \
                "$IMG/imgui.cpp" "$IMG/imgui_draw.cpp" "$IMG/imgui_tables.cpp" "$IMG/imgui_widgets.cpp" ;;
    # Rust (#664): cargo with the x86_64-pc-windows-gnu target (`rustup target add x86_64-pc-windows-gnu`); links with
    # the same MinGW. Not in "all": CI has no Rust toolchain yet, and the committed pvefast.dll is what ships.
    pvefast)   (cd "$HERE/pvefast" && cargo build -q --release --target x86_64-pc-windows-gnu) &&
               cp "$HERE/pvefast/target/x86_64-pc-windows-gnu/release/pvefast.dll" "$OUT/pvefast.dll" ;;
    *) echo "unknown target: $1 (pvenative, pvepatch, pvenet, pvefast, all)" >&2; exit 2 ;;
  esac
  echo "built $OUT/$1$( [ "$1" = pvenative ] && printf %s "$SUFFIX").dll"
}

if [ "$TARGET" = all ]; then
  for t in pvepatch pvenet pvenative; do build $t; done
else
  build "$TARGET"
fi
