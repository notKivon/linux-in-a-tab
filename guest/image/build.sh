#!/bin/bash
# Builds build/disk.img, the desktop's file system. Usage: guest/image/build.sh
set -euo pipefail
cd "$(dirname "$0")"
SIZE_MB=768
docker build --platform linux/riscv64 --progress=plain -t linux-emu-desktop .
box=$(docker create --platform linux/riscv64 linux-emu-desktop)
trap 'docker rm -f "$box" >/dev/null' EXIT
docker export "$box" | docker run --rm -i -v "$PWD/../../build":/out linux-emu-builder bash -euc "
mkdir /root/fs && tar xp -C /root/fs && cd /root/fs
rm -f .dockerenv; cp etc/resolv.conf.default etc/resolv.conf && rm -rf usr/share/man usr/share/doc
printf linux > etc/hostname; printf '127.0.0.1 localhost linux\n' > etc/hosts
du -sm . | cut -f1
rm -f /root/disk.img
mke2fs -q -t ext4 -d . -L linux -m 0 -N 40000 -O ^metadata_csum -J size=16 /root/disk.img ${SIZE_MB}M
cp --sparse=always /root/disk.img /out/disk.img"
ls -lash ../../build/disk.img
