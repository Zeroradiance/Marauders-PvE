#!/usr/bin/env bash
# Build the PvE mod's two DLLs into mods/PvEMod/dlls/ (not committed). First run scripts/setup-mod-toolchain.sh.
# Needs on this PC: clang-cl, lld-link, llvm-readobj, llvm-dlltool; tools/ue4ss/UE4SS.dll.
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
cd "$repo"
tools=$(cd .. && pwd)/toolchain
refs=$(cd .. && pwd)/references
sdk=$tools/xwin/sdk
ue4ss=$refs/RE-UE4SS-d935b5b
pseudo=$refs/UEPseudo-d09b721
out=target/mod
dlls=mods/PvEMod/dlls
[ -d "$sdk/crt" ] || { echo "no Windows SDK: run scripts/setup-mod-toolchain.sh" >&2; exit 1; }
mkdir -p "$out" "$dlls"

# the import library: every name the shipped UE4SS.dll exports
{
    echo "LIBRARY UE4SS.dll"
    echo "EXPORTS"
    llvm-readobj --coff-exports tools/ue4ss/UE4SS.dll | sed -n 's/^ *Name: \(..*\)$/\1/p'
} > "$out/ue4ss.def"
llvm-dlltool -m i386:x86-64 -d "$out/ue4ss.def" -l "$out/ue4ss.lib"

inc=(/Inative/pve-bridge-cpp/include
     /I"$ue4ss/UE4SS/include" /I"$ue4ss/UE4SS/generated_include"
     /I"$pseudo/include" /I"$pseudo/include/Unreal" /I"$pseudo/include/Unreal/Core" /I"$pseudo/generated_include"
     /Ithird-party/imgui-1.89 /I"$refs/imguicolorTextEdit-src"
     /I"$refs/zydis-v4.1.0/include" /I"$refs/zydis-v4.1.0/dependencies/zycore/include")
for d in "$ue4ss"/deps/first/*/include; do
    case $d in */deps/first/Unreal/include) ;; *) inc+=(/I"$d") ;; esac   # RE-UE4SS's copy of UEPseudo is empty
done
for d in crt/include sdk/include/ucrt sdk/include/um sdk/include/shared; do inc+=(/imsvc "$sdk/$d"); done
lib=("/libpath:$sdk/crt/lib/x86_64" "/libpath:$sdk/sdk/lib/um/x86_64" "/libpath:$sdk/sdk/lib/ucrt/x86_64")

# Delayed template parsing: UEPseudo and UE4SS have templates that only MSVC's way of parsing accepts.
# As UE4SS's Game__Shipping__Win64 build; /MD because std::function crosses into UE4SS.dll
defs=(/DUNICODE /D_UNICODE /DNOMINMAX /DUE_GAME /DUE_BUILD_SHIPPING /DPLATFORM_WINDOWS /DPLATFORM_MICROSOFT
      /DOVERRIDE_PLATFORM_HEADER_NAME=Windows /DUBT_COMPILED_PLATFORM=Win64 /DZYDIS_STATIC_BUILD /DZYCORE_STATIC_BUILD)
for f in native/pve-bridge-cpp/src/*.cpp; do
    clang-cl --target=x86_64-pc-windows-msvc /nologo /c /MD /O2 /EHsc /std:c++latest -fms-extensions \
        -Wno-unknown-pragmas -Wno-unused-parameter /clang:-fdelayed-template-parsing \
        -Wno-delayed-template-parsing-in-cxx20 -Wno-nontrivial-memcall "${defs[@]}" "${inc[@]}" "$f" "/Fo$out/$(basename "$f" .cpp).obj"
done
lld-link /nologo /dll /noimplib "/out:$dlls/main.dll" "${lib[@]}" "$out"/*.obj "$out/ue4ss.lib" bcrypt.lib

# the Rust half: the system cargo (it has the crates the workspace needs) with the private compiler, which has
# the Windows target
rustc=$(echo "$tools"/rustup/toolchains/1.100.1-*/bin/rustc)
rustflags=""
for d in crt/lib/x86_64 sdk/lib/um/x86_64 sdk/lib/ucrt/x86_64; do rustflags+=" -Lnative=$sdk/$d"; done
RUSTC=$rustc RUSTFLAGS=$rustflags CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=lld-link \
    cargo build -p pve-mod --release --target x86_64-pc-windows-msvc --offline --target-dir "$out/rust"
cp "$out/rust/x86_64-pc-windows-msvc/release/pve_mod.dll" "$dlls/"
echo "built $dlls/main.dll and pve_mod.dll"
