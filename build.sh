#!/bin/bash
# Builds everything into web/. Usage: ./build.sh [emulator|kernel|desktop]
# With no argument, builds all three. The last two need Docker.
set -euo pipefail
cd "$(dirname "$0")"
what="${1:-all}"
mkdir -p build

if [ "$what" = kernel ] || [ "$what" = all ]; then
  guest/kernel/build.sh
  gzip -9 -c build/Image > web/kernel.bin
fi
if [ "$what" = desktop ] || [ "$what" = all ]; then
  guest/image/build.sh
  node guest/pack.mjs
fi
if [ "$what" = emulator ] || [ "$what" = all ]; then
  cargo="$(command -v cargo || echo ~/.cargo/bin/cargo)"
  RUSTFLAGS="-C target-feature=+simd128 -C strip=symbols" "$cargo" build --release --lib \
    --target wasm32-unknown-unknown --manifest-path emulator/Cargo.toml
  cp emulator/target/wasm32-unknown-unknown/release/emulator.wasm web/
fi
