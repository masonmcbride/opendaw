#!/bin/sh
set -eu
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -f "$work/engine.wasm" "$work/studio.html"; rmdir "$work"' EXIT
rustc --edition 2024 --crate-type cdylib --target wasm32-unknown-unknown \
    -C opt-level=3 -C panic=abort -C strip=symbols -Dwarnings manifold.rs -o "$work/engine.wasm"
{
    cat studio/page.html
    printf '<style>\n'
    cat studio/style.css
    printf '</style>\n<script>\nconst binary = "'
    base64 < "$work/engine.wasm" | tr -d '\n'
    printf '";\nconst example = "'
    base64 < after-hours.od | tr -d '\n'
    printf '";\n'
    cat studio/sound.js studio/studio.js
    printf '\n</script>\n</body>\n</html>\n'
} > "$work/studio.html"
mv "$work/studio.html" OpenDAW.html
