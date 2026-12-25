// Saves a running Linux the way the page does, carries on with it in a fresh
// emulator, and checks that a shell and its variables are still there.
import { boot, play } from './headless.mjs';

const PIECE = 16384, BLOCK = 4096;
const saved = { ram: new Map(), blocks: new Map() };
function save({ emu, bytes }) {
  for (let i = 0, n = emu.take_changed(); i < n; i++) {
    const index = emu.changed_block(i);
    saved.blocks.set(index, bytes(emu.read_block(index), BLOCK).slice());
  }
  for (let i = 0, n = emu.take_dirty(); i < n; i++) {
    const index = emu.dirty_piece(i);
    if (index < 0) saved.ram.delete(-1 - index);
    else saved.ram.set(index, bytes(emu.ram() + index * PIECE, PIECE).slice());
  }
  const n = emu.save_state();
  saved.state = bytes(emu.buffer_at(), n).slice();
}

const first = await boot();
let next = 6000;
first.onstep = () => {
  if (performance.now() - start < next) return;
  save(first);
  next += 500;
};
const start = performance.now();
await play(first, 10, [[7, () => first.type('MARK=still; echo saved > /root/kept\n')]]);
save(first);
const uptime = 10000;

const second = await boot({ resume: { ...saved, uptime } });
await play(second, 5, [[1, () => second.type('echo $MARK $(cat /root/kept) $((6*7)); date\n')]]);
const passed = /still saved 42/.test(second.serial);
console.log(second.serial);
console.log(passed ? 'Resumed.' : 'Did not resume.');
process.exitCode = passed ? 0 : 1;
