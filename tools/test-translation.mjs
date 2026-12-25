// Runs the RISC-V instruction tests through translated code. Each runs twice:
// the first time gets its code translated, and the second uses that. All of it is
// done with tail calls and without.
// Usage: node tools/test-translation.mjs build/riscv-tests/*.bin
import { readFile } from 'node:fs/promises';
import { load, translate } from '../web/translator.js';

const wasm = await readFile(new URL('../web/emulator.wasm', import.meta.url));
let failed = 0, least = 1;
for (const file of process.argv.slice(2)) for (const tails of [true, false]) {
  const emu = await load(wasm);
  emu.create(32, 64, 64, 256 * 1024);
  translate(emu, 1, tails);
  const image = await readFile(file);
  let share = 0;
  for (const pass of [1, 2]) {
    new Uint8Array(emu.memory.buffer, emu.buffer(image.length), image.length).set(image);
    emu.load_test();
    const [ran, translated] = [emu.executed(), emu.translated()];
    let state = 0;
    for (let ms = 0; ms < 200 && state !== -1; ms++) state = emu.run(ms, 0, 200000);
    share = (emu.translated() - translated) / (emu.executed() - ran);
    if (state !== -1 || emu.test_result() !== 0) {
      console.log(`${file}: pass ${pass} ${state === -1 ? 'failed test' : 'hung after test'} ${emu.test_result()}`);
      failed++;
      break;
    }
  }
  least = Math.min(least, share);
}
const count = (process.argv.length - 2) * 2;
console.log(`${count - failed} passed, ${failed} failed; at least ${Math.round(least * 100)}% of each ran translated`);
process.exit(failed || !count ? 1 : 0);
