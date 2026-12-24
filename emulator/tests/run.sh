#!/bin/bash
# Runs the official RISC-V instruction tests on the emulator.
set -euo pipefail
cd "$(dirname "$0")"
out="$PWD/../../build/riscv-tests"
mkdir -p "$out"
if [ -z "$(ls "$out" | head -1)" ]; then
  docker run --rm -v "$PWD":/cfg:ro -v "$out":/out linux-emu-builder bash -euc '
    cd /root
    apt-get install -y -qq git >/dev/null 2>&1
    git clone -q --depth 1 https://github.com/riscv-software-src/riscv-tests t && cd t/isa
    printf "SECTIONS { . = 0x80000000; .text : { *(.text.init) *(.text*) } . = ALIGN(4096); .data : { *(.data*) *(.sdata*) *(.rodata*) *(.bss*) } }" > /root/link.ld
    for f in rv64u[imafdc]/*.S; do
      name=$(basename $(dirname $f))-$(basename $f .S)
      riscv64-linux-gnu-gcc -march=rv64gc -mabi=lp64 -static -mcmodel=medany -nostdlib -nostartfiles -Wl,--build-id=none \
        -I/cfg -Imacros/scalar -T/root/link.ld $f -o /tmp/t.elf 2>/tmp/err || { echo "cannot build $name: $(grep -m1 rror /tmp/err)"; continue; }
      riscv64-linux-gnu-objcopy -O binary /tmp/t.elf /out/$name.bin
    done'
fi
cargo="$(command -v cargo || echo ~/.cargo/bin/cargo)"
"$cargo" run -q --release --manifest-path ../Cargo.toml --bin native -- test "$out"/*.bin
