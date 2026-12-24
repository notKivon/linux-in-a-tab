# Linux in a tab

A RISC-V emulator written in Rust that boots a Linux desktop in your browser. Try it at [linux.11123334.xyz](https://linux.11123334.xyz).

To run it on your own computer, build it, then:

    ./start.sh

This opens http://localhost:8086. Files and settings are saved in the browser; **Erase disk** starts fresh.

## Building

    ./build.sh            # everything below
    ./build.sh emulator   # Rust
    ./build.sh kernel     # Docker
    ./build.sh desktop    # Docker

Loading a new disk image erases saved changes.

To add programs, edit the `apk add` line in `guest/image/Dockerfile`. Menus and settings are in `guest/image/files`.

## Testing

    emulator/tests/run.sh   # the official RISC-V instruction tests

To run without a browser and take screenshots, see the top of `emulator/src/bin/native.rs`.

## Deploying

    npm install
    npm run deploy

Change the domain in `cloudflare.config.ts` first. If you changed the kernel or desktop, run `guest/sources.py` and publish `build/sources` too, as the licences require.

## How it works

| Part | Where |
|---|---|
| Processor (RV64GC, Sv39 paging) | `emulator/src/cpu.rs`, `decode.rs`, `fpu.rs` |
| Disk, keyboard, mouse, serial port, clock | `emulator/src/virtio.rs`, `devices.rs`, `disk.rs` |
| Browser side | `web/` |
| Linux kernel | `guest/kernel` |
| Alpine Linux desktop | `guest/image` |

The disk is split into 256 KB pieces that are downloaded as Linux reads them. Changed blocks are saved to IndexedDB twice a second.

The processor uses safe Rust with no dependencies, to suit [Rattle](https://github.com/anthropics/rattle) (untested).

## Limits

- No network or sound.
- 256 MB of memory and a 768 MB disk.
- US keyboard layout.

## Licence

The code in this repository is under the [MIT licence](LICENSE). The software inside the disk image keeps its own licences; [SOURCES.md](SOURCES.md) lists them, with source code.
