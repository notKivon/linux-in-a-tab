# Linux in a tab

A RISC-V emulator written in Rust that boots a Linux desktop in your browser. Try it at [linux.11123334.xyz](https://linux.11123334.xyz).

It has a file manager, text editor, web browser, terminal and games, including Doom, chess and a Game Boy player. Your browser saves the desktop and resumes it when you return.

After building, run it locally with:

    ./start.sh

This opens http://localhost:8086.

## Using it

- **Add files** by dropping them on the page. They go to the home folder.
- **Get files out** by right-clicking them in Files and choosing **Send to your computer**, or with `download FILE` in the terminal.
- **Install programs** with `apk add NAME`.
- **In Doom**, click to capture the mouse and press Esc to release it. WASD moves, E opens doors, and scrolling changes weapon.
- **For Game Boy games**, drop `.gb` files on the page.
- **On a phone**, tap to click, hold to right-click, and drag with one finger. Two fingers scroll or zoom. Open games from **Menu**.

Backups, restarting and erasing are in **Menu**.

## Building

    ./build.sh            # everything below
    ./build.sh emulator   # Rust
    ./build.sh kernel     # Docker
    ./build.sh desktop    # Docker

Loading a new disk image erases saved changes, and backups work only with the image they came from.

To add programs, edit the `apk add` line in `guest/image/Dockerfile`. Menus and settings are in `guest/image/files`.

## Testing

    emulator/tests/run.sh                                     # the official RISC-V instruction tests
    node tools/test-translation.mjs build/riscv-tests/*.bin   # the same, translated to WebAssembly
    node tools/test-resume.mjs                                # saving and resuming
    node tools/test-network.mjs                               # apk and curl, through this computer's network

The first two run on every push. To run Linux without a browser and take screenshots, see `tools/headless.mjs`.

## Deploying

    npm install
    npm run deploy

Change the domain in `cloudflare.config.ts` first.

Anyone can install Alpine packages. Other sites need a passcode, to prevent proxy abuse. Run this, then enter at least 12 characters:

    read -rs CODE && echo "$CODE" | npx cf workers secrets update PASSCODE --worker linux-in-a-tab --type secret_text

To try it locally, put `PASSCODE=...` in `.dev.vars`.

If you changed the kernel or desktop, run `guest/sources.py` and publish `build/sources` too, as the licences require.

## How it works

| Part | Where |
|---|---|
| Processor (RV64GC, Sv39 paging) | `emulator/src/cpu.rs`, `decode.rs`, `fpu.rs` |
| Translation of busy code to WebAssembly | `emulator/src/jit.rs`, `web/translator.js` |
| Disk, keyboard, mouse, serial port, clock | `emulator/src/virtio.rs`, `devices.rs`, `disk.rs` |
| Network, sound, file transfer | `emulator/src/media.rs`, `web/net.js`, `web/speaker.js` |
| Saving and resuming | `emulator/src/state.rs`, `web/store.js` |
| Network relay | `worker/relay.js` |
| Linux kernel | `guest/kernel` |
| Alpine Linux desktop | `guest/image` |
| Games and touch controls | `guest/image/files/games`, `web/games.js` |

The disk is split into 256 KB pieces that are downloaded as Linux reads them. `tools/record-chunks.mjs` works out which ones each program needs, so they can be fetched early.

Changes to the disk and memory are saved to IndexedDB as often as twice a second, less when a lot is changing.

The page ends each TCP connection and passes its contents to the relay over a WebSocket. HTTPS stays encrypted between Linux and the site. Alpine packages come over HTTP, so that the relay can check that nothing else is being fetched. `apk` checks their signatures.

## Limits

- 256 MB of memory and a 768 MB disk.
- US keyboard layout.
- The network carries only TCP and DNS, and can't reach sites hosted on Cloudflare.
- No 3D graphics.

## Licence

The code in this repository is under the [MIT licence](LICENSE). The software inside the disk image keeps its own licences; [SOURCES.md](SOURCES.md) lists them, with source code.
