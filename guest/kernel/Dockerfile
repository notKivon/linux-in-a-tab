FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential gcc-riscv64-linux-gnu flex bison bc libssl-dev libelf-dev \
    xz-utils curl ca-certificates python3 perl kmod cpio rsync e2fsprogs device-tree-compiler
