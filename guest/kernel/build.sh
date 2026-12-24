#!/bin/bash
# Builds build/Image, the RISC-V kernel. Usage: guest/kernel/build.sh
set -euo pipefail
cd "$(dirname "$0")"
VERSION=6.18.71
docker build -q -t linux-emu-builder .
docker run --rm -v "$PWD":/cfg:ro -v "$PWD/../../build":/out linux-emu-builder bash -euc "
cd /root
base=https://cdn.kernel.org/pub/linux/kernel/v6.x
curl -sSfO \$base/linux-$VERSION.tar.xz
curl -sSf \$base/sha256sums.asc | grep ' linux-$VERSION.tar.xz\$' | sha256sum -c
tar xf linux-$VERSION.tar.xz && cd linux-$VERSION
export ARCH=riscv CROSS_COMPILE=riscv64-linux-gnu-
make -s KCONFIG_ALLCONFIG=/cfg/kernel.config allnoconfig
echo '--- requested options that did not stick:'
grep -E '^CONFIG_[A-Z0-9_]+=y' /cfg/kernel.config | while read -r o; do grep -qx \"\$o\" .config || echo \"\$o\"; done
echo '---'
make -j\${JOBS:-8} Image 2>&1 | tail -15
cp arch/riscv/boot/Image /out/Image; cp System.map .config /out/ ; mv /out/.config /out/kernel.resolved.config
ls -la /out"
