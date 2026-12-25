// Finds out which pieces of the disk starting up needs, and which each program
// in the menu needs on top, so that the page can fetch them ahead of time.
// Writes guest/chunks.json and web/disk/manifest.json.
import { execFile } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { availableParallelism } from 'node:os';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { boot, play } from './headless.mjs';

const here = fileURLToPath(import.meta.url);
const root = new URL('../', import.meta.url);
const START = 9, RUN = 9; // seconds

if (process.argv[2]) {
  // Record one program.
  const machine = await boot();
  const lists = [[], []];
  let list = lists[0];
  machine.onchunk = (index) => list.push(index);
  await play(machine, START + RUN, [[START, () => {
    list = lists[1];
    machine.type(`DISPLAY=:0 ${process.argv[2]} >/dev/null 2>&1 &\n`);
  }]]);
  console.log(JSON.stringify(lists));
} else {
  const menu = readFileSync(new URL('guest/image/files/menu', root), 'utf8');
  const programs = [...menu.matchAll(/^prog "(.*?)" \S+ (.+)$/gm)].map(([, name, command]) => ({ name, command }));
  const queue = [...programs];
  await Promise.all(Array.from({ length: Math.min(6, availableParallelism() / 2) }, async () => {
    for (let program; (program = queue.shift());) {
      const { stdout } = await promisify(execFile)(process.execPath, [here, program.command]);
      program.lists = JSON.parse(stdout);
    }
  }));
  // Only what every start needed. The rest came from chance timing.
  const boots = programs.map(({ lists }) => new Set(lists[0]));
  const start = programs[0].lists[0].filter((index) => boots.every((set) => set.has(index)));
  const chunks = {
    boot: start,
    programs: programs.map(({ lists }) => [...new Set(lists.flat())].filter((index) => !start.includes(index))),
  };
  const manifest = new URL('web/disk/manifest.json', root);
  const about = JSON.parse(readFileSync(manifest));
  const present = new Set(about.chunks);
  const keep = (list) => list.filter((index) => present.has(index));
  chunks.boot = keep(chunks.boot);
  chunks.programs = chunks.programs.map(keep);
  writeFileSync(new URL('guest/chunks.json', root), `${JSON.stringify(chunks)}\n`);
  writeFileSync(manifest, JSON.stringify({ ...about, ...chunks }));
  console.log(`boot: ${chunks.boot.length} pieces`);
  programs.forEach(({ name }, i) => console.log(`${name}: ${chunks.programs[i].length}`));
}
