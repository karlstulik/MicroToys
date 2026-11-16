#!/usr/bin/env bash
# Builds the whole game into one self-contained HTML file: dist/microtoys.html
# (the wasm and the JS glue are embedded, so the file works offline and from file://).
#
# Needs: rustup target add wasm32-unknown-unknown, and `cargo install wasm-bindgen-cli` at the
# version in Cargo.lock. `wasm-opt` (binaryen) is used when installed.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --profile web --target wasm32-unknown-unknown
WASM=target/wasm32-unknown-unknown/web/microtoys.wasm
OUT=target/web-pkg
rm -rf "$OUT" && mkdir -p "$OUT" dist
# Optimise the raw wasm first: running wasm-opt on wasm-bindgen's output breaks its reference
# table (the page fails with "WebAssembly.Table.set(): ... function-typed object").
if [ -z "${NO_WASM_OPT:-}" ] && command -v wasm-opt >/dev/null; then
  wasm-opt -Oz --enable-reference-types --enable-bulk-memory --enable-sign-ext \
    --enable-mutable-globals --enable-nontrapping-float-to-int --enable-simd --enable-multivalue \
    -o "$OUT/opt.wasm" "$WASM"
  WASM="$OUT/opt.wasm"
fi
wasm-bindgen --target no-modules --no-typescript --out-dir "$OUT" --out-name microtoys "$WASM"

python3 - "$OUT" dist/microtoys.html <<'PY'
import base64, sys
out, dest = sys.argv[1], sys.argv[2]
html = open("web/template.html", encoding="utf-8").read()
glue = open(f"{out}/microtoys.js", encoding="utf-8").read().replace("</script", "<\\/script")
wasm = base64.b64encode(open(f"{out}/microtoys_bg.wasm", "rb").read()).decode()
html = html.replace("/*__GLUE__*/", glue)
html = html.replace("/*__WASM__*/", wasm)
open(dest, "w", encoding="utf-8").write(html)
PY
ls -lh dist/microtoys.html
