#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
export CARGO_TARGET_DIR="$PWD/target"
out="$PWD/target/gf2-bridge"
mkdir -p "$out"
case "${1:-both}" in
  wasm|both)
    cargo build --lib --locked --release --features wasm --target wasm32-unknown-unknown
    wasm-bindgen "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/sublinear_solver.wasm" --out-dir "$out" --target nodejs
    echo '{"type":"commonjs"}' > "$out/package.json"
    ;;
  node) ;;
  *) echo 'Usage: build.sh [wasm|node|both]' >&2; exit 2 ;;
esac
if [[ "${1:-both}" != wasm ]]; then
  cargo build --locked --manifest-path bindings/gf2-node/Cargo.toml --release
  cp "$CARGO_TARGET_DIR/release/libsublinear_gf2_node.so" "$out/gf2.node"
fi
