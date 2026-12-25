// Splits build/disk.img into compressed chunks in web/disk/<image id>, skipping
// empty ones. Each image gets its own folder, so caches can't mix two of them.
// Usage: node guest/pack.mjs. Then run tools/record-chunks.mjs.
import { createHash } from 'node:crypto';
import { open, mkdir, rename, rm, writeFile, readFile } from 'node:fs/promises';
import { promisify } from 'node:util';
import { gzip } from 'node:zlib';

const CHUNK = 256 * 1024;
const root = new URL('..', import.meta.url).pathname;
const zip = promisify(gzip);
const file = await open(`${root}build/disk.img`);
const { size } = await file.stat();
await rm(`${root}web/disk`, { recursive: true, force: true });
await mkdir(`${root}web/disk/new`, { recursive: true });
const chunks = [], hashes = [];
let next = 0, total = 0;
async function work() {
  while (next < size / CHUNK) {
    const index = next++;
    const data = Buffer.alloc(CHUNK);
    await file.read(data, 0, CHUNK, index * CHUNK);
    if (data.every((b) => b === 0)) continue;
    const packed = await zip(data, { level: 9 });
    await writeFile(`${root}web/disk/new/${index}.bin`, packed);
    chunks.push(index);
    hashes[index] = createHash('sha256').update(data).digest('hex');
    total += packed.length;
  }
}
await Promise.all([work(), work(), work(), work()]);
chunks.sort((a, b) => a - b);
// Identifies this image, so that changes saved for another one are discarded.
const id = createHash('sha256').update(JSON.stringify(Object.entries(hashes))).digest('hex').slice(0, 16);
await rename(`${root}web/disk/new`, `${root}web/disk/${id}`);
// Lists from an earlier image are mostly right, and only used until replaced.
const { boot, programs } = JSON.parse(await readFile(`${root}guest/chunks.json`, 'utf8'));
const keep = (list) => list.filter((index) => hashes[index]);
await writeFile(`${root}web/disk/manifest.json`,
  JSON.stringify({ id, size, chunks, boot: keep(boot), programs: programs.map(keep) }));
console.log(`${chunks.length} chunks, ${(total / 1e6).toFixed(0)} MB, image ${id}`);
