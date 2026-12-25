// Runs Linux without a browser, for tests and measurements. As a program:
//
//   node tools/headless.mjs <seconds> [script file]
//
// Each line of the script is `<seconds> <command>`, where the command is one of
// `serial <text>`, `shot <file.ppm>`, `key <code>`, `click <x> <y> [button]`,
// `mark <name>` (starts a new row in the summary) and `off`.
// With TRANSLATE=0, only the interpreter runs.
import { readFileSync, writeFileSync } from 'node:fs';
import { gunzipSync } from 'node:zlib';
import { load, tidy, translate } from '../web/translator.js';

const web = new URL('../web/', import.meta.url);
const WIDTH = 1024, HEIGHT = 768;

// `resume` has what was saved: `ram`, `blocks`, `state` and `uptime`.
export async function boot({ threshold = 60000, options = '', resume } = {}) {
  const manifest = JSON.parse(readFileSync(new URL('disk/manifest.json', web)));
  const present = new Set(manifest.chunks);
  const emu = await load(readFileSync(new URL('emulator.wasm', web)));
  const bytes = (at, n) => new Uint8Array(emu.memory.buffer, at, n);
  const fill = (...parts) => {
    let at = emu.buffer(parts.reduce((n, p) => n + p.length, 0));
    for (const part of parts) {
      bytes(at, part.length).set(part);
      at += part.length;
    }
  };
  emu.create(256, WIDTH, HEIGHT, manifest.size);
  if (threshold) translate(emu, threshold);
  if (resume) {
    for (const [index, data] of resume.ram) bytes(emu.ram() + index * 16384, 16384).set(data);
    fill(resume.state);
    if (!emu.load_state()) throw new Error('the state was refused');
  } else {
    const kernel = gunzipSync(readFileSync(new URL('kernel.bin', web)));
    const line = new TextEncoder().encode('console=ttyS0 root=/dev/vda rootfstype=ext4 '
      + `rootflags=commit=1,nodelalloc,dioread_lock rw quiet vt.global_cursor_default=0 TZ=LOCAL0:00 ${options}`);
    fill(kernel, line, new Uint8Array(32).fill(7));
    emu.load_kernel(kernel.length, line.length);
  }

  const machine = {
    emu, bytes, fill, manifest, uptime: resume?.uptime ?? 0, serial: '', busy: 0, chunks: [], state: 0,
    onchunk: () => {},
    chunk(index) {
      return present.has(index)
        ? readFileSync(new URL(`disk/${manifest.id}/${index}.bin`, web)) : null;
    },
    type(text) {
      fill(new TextEncoder().encode(text));
      emu.serial_input();
    },
    shot(file) {
      emu.draw();
      const from = bytes(emu.picture(), WIDTH * HEIGHT * 4);
      const to = Buffer.alloc(WIDTH * HEIGHT * 3);
      for (let i = 0, j = 0; i < from.length; i += 4) {
        for (let k = 0; k < 3; k++) to[j++] = from[i + k];
      }
      writeFileSync(file, Buffer.concat([Buffer.from(`P6 ${WIDTH} ${HEIGHT} 255\n`), to]));
    },
    // Runs once. Returns how long to wait before the next time.
    step(now) {
      const start = performance.now();
      const state = machine.state = emu.run(now, Date.now(), 200000);
      let any = false;
      for (let index; (index = emu.wanted_chunk()) >= 0;) {
        const packed = machine.chunk(index);
        machine.onchunk(index, packed?.length ?? 0);
        const data = packed ? gunzipSync(packed) : Buffer.alloc(256 * 1024);
        for (let i = 0; i < 64; i++) {
          const block = resume?.blocks.get(index * 64 + i);
          if (block) data.set(block, i * 4096);
        }
        fill(data);
        emu.provide_chunk(index);
        any = true;
      }
      const length = emu.serial_output();
      if (length) machine.serial += Buffer.from(bytes(emu.buffer_at(), length)).toString();
      tidy(emu);
      machine.onstep?.();
      machine.busy += performance.now() - start;
      return any || state <= 0 ? 0 : Math.min(state - now, 16);
    },
  };
  return machine;
}

// Runs a machine for a time, carrying out `[seconds, function]` pairs.
export async function play(machine, seconds, script = []) {
  const start = performance.now();
  script = [...script];
  while (machine.state >= 0) {
    const now = performance.now() - start;
    if (now > seconds * 1000) break;
    while (script.length && script[0][0] * 1000 <= now) script.shift()[1]();
    const wait = machine.step(now + machine.uptime);
    if (wait > 0) await new Promise((resolve) => setTimeout(resolve, wait));
  }
}

if (process.argv[1] === new URL(import.meta.url).pathname) {
  const machine = await boot({ threshold: Number(process.env.TRANSLATE ?? 60000) });
  const { emu } = machine;
  const rows = [];
  const mark = (name) => rows.push({
    name, pieces: 0, kB: 0, busy: machine.busy, ran: emu.executed(), translated: emu.translated(),
  });
  mark('boot');
  machine.onchunk = (_, size) => {
    rows.at(-1).pieces++;
    rows.at(-1).kB += size / 1000;
  };
  const commands = {
    serial: (text) => machine.type(`${text}\n`),
    shot: (file) => machine.shot(file),
    key: (code) => { emu.key(+code, true); emu.key(+code, false); },
    click: (text) => {
      const [x, y, button = 0] = text.split(' ').map(Number);
      emu.move_to(x / WIDTH, y / HEIGHT);
      emu.button(button, true);
      emu.button(button, false);
    },
    mark,
    off: () => machine.type('poweroff\n'),
  };
  const script = (process.argv[3] ? readFileSync(process.argv[3], 'utf8') : '').split('\n')
    .map((line) => line.match(/^(\S+) (\S+) ?(.*)$/)).filter(Boolean)
    .map(([, at, verb, rest]) => [Number(at), () => commands[verb](rest)]);
  await play(machine, Number(process.argv[2]), script);
  mark('end');
  console.log(machine.serial);
  console.table(rows.slice(0, -1).map((row, i) => {
    const next = rows[i + 1];
    const ran = next.ran - row.ran;
    return {
      name: row.name, pieces: row.pieces, kB: Math.round(row.kB),
      'busy s': +((next.busy - row.busy) / 1000).toFixed(1),
      'million halfwords/s': Math.round(ran / (next.busy - row.busy) / 1000),
      'translated %': Math.round(100 * (next.translated - row.translated) / ran),
    };
  }));
}
