#!/bin/sh
set -eu
cd "$(dirname "$0")"
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-1.90.0}"
out=${OUT_DIR:-build}

case $(uname -s) in
    Darwin) target=aarch64-apple-darwin ;;
    MINGW*|MSYS*|CYGWIN*|Linux) target=x86_64-pc-windows-msvc ;;
    *) echo "Use macOS, Windows (Git Bash) or WSL" >&2; exit 1 ;;
esac

# The optional LLVM dump is for inspecting this build, not a portable project file.
emit=link
case ${1:-} in
    --ir) emit="link,llvm-ir=$out/OpenDAW-$target.ll" ;;
    --engine)
        # Loaded files may be locked or cached by the OS. Keep each build at
        # a distinct path so two generations can coexist during the crossfade.
        model=${2:-stock}
        case $model in
            stock|strings|alloy|room) ;;
            *) echo "usage: ./build-desktop.sh --engine [stock|strings|alloy|room]" >&2; exit 1 ;;
        esac
        mkdir -p "$out"
        name="$out/OpenDAW-engine-$(date +%Y%m%d-%H%M%S)-$$"
        optimize=s
        case "$model" in alloy|room) optimize=3 ;; esac
        set -- -Dwarnings --edition 2024 --cfg desktop --target "$target" --crate-type cdylib \
            -C opt-level="$optimize" -C lto -C panic=abort -C strip=symbols src/library.rs
        if [ "$model" != stock ]; then
            name="$out/OpenDAW-$model-$(date +%Y%m%d-%H%M%S)-$$"
            set -- "$@" --cfg "$model"
        fi
        case $target in
            x86_64-pc-windows-msvc)
                file="$name.dll"
                rustc "$@" -C linker=rust-lld -C link-arg=/noentry -C link-arg=/nodefaultlib \
                    -C link-arg=/noimplib -C link-arg=/debug:none -o "$file" ;;
            aarch64-apple-darwin)
                file="$name.dylib"
                rustc "$@" -o "$file"
                codesign --force --sign - "$file" ;;
        esac
        echo "$file"
        exit 0 ;;
    "") ;;
    *) echo "usage: ./build-desktop.sh [--ir|--engine [stock|strings|alloy|room]]" >&2; exit 1 ;;
esac

build() {
    rustc -Dwarnings --edition 2024 --cfg desktop --target "$target" \
        -C opt-level=s -C lto -C panic=abort -C strip=symbols --emit="$emit" "$@" src/main.rs
}
mkdir -p "$out"
case $target in
    x86_64-pc-windows-msvc)
        # Direct imports and the bundled linker need no Windows SDK.
        build -C linker=rust-lld -C link-arg=/entry:start -C link-arg=/subsystem:windows \
            -C link-arg=/stack:8388608 -C link-arg=/debug:none -C link-arg=/nodefaultlib \
            -C link-arg=/opt:ref -C link-arg=/opt:icf -o "$out/OpenDAW.exe" ;;
    aarch64-apple-darwin)
        # Use the local Apple SDK and native linker.
        app="$out/OpenDAW.app/Contents"
        mkdir -p "$app/MacOS"
        build -o "$app/MacOS/OpenDAW"
        cp src/desktop/Info.plist "$app/Info.plist"
        codesign --force --sign - "$out/OpenDAW.app" ;;
esac
