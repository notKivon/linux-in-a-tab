// Runs the emulator away from the page, so the page stays responsive.

const WIDTH = 1024, HEIGHT = 768, RAM_MB = 256;
const CHUNK = 256 * 1024, BLOCK = 4096;

let emu, context, disk, store;
let wake = null; // Ends the current nap early.
let stopped = false;
let saving = Promise.resolve();

const post = (type, data = {}) => postMessage({ type, ...data });
const bytes = (at, length) => new Uint8Array(emu.memory.buffer, at, length);

function fill(...parts) {
  const at = emu.buffer(parts.reduce((n, p) => n + p.length, 0));
  let offset = at;
  for (const part of parts) {
    bytes(offset, part.length).set(part);
    offset += part.length;
  }
}

// Changed disk blocks, kept in IndexedDB. Each save is one transaction, so
// what is stored is always the disk as it was at a single moment.
class Store {
  static async open(image) {
    const request = indexedDB.open('linux-disk', 1);
    request.onupgradeneeded = () => {
      request.result.createObjectStore('blocks');
      request.result.createObjectStore('about');
    };
    const store = new Store();
    store.db = await done(request);
    const read = store.db.transaction(['blocks', 'about']);
    const savedFor = done(read.objectStore('about').get('image'));
    const keys = done(read.objectStore('blocks').getAllKeys());
    const values = done(read.objectStore('blocks').getAll());
    store.saved = new Map();
    if ((await savedFor) === image) {
      const [k, v] = [await keys, await values];
      k.forEach((block, i) => {
        const chunk = Math.floor(block * BLOCK / CHUNK);
        if (!store.saved.has(chunk)) store.saved.set(chunk, []);
        store.saved.get(chunk).push([block * BLOCK % CHUNK, v[i]]);
      });
    } else {
      // Blocks saved from a different disk image would corrupt this one.
      const write = store.db.transaction(['blocks', 'about'], 'readwrite');
      write.objectStore('blocks').clear();
      write.objectStore('about').put(image, 'image');
      await finished(write);
    }
    return store;
  }

  async save(blocks) {
    const write = this.db.transaction('blocks', 'readwrite', { durability: 'relaxed' });
    const table = write.objectStore('blocks');
    for (const [index, data] of blocks) table.put(data, index);
    await finished(write);
  }
}

const done = (request) => new Promise((resolve, reject) => {
  request.onsuccess = () => resolve(request.result);
  request.onerror = () => reject(request.error);
});
const finished = (transaction) => new Promise((resolve, reject) => {
  transaction.oncomplete = resolve;
  transaction.onerror = transaction.onabort = () => reject(transaction.error);
});

async function download(url, options) {
  const response = await fetch(url, options);
  if (!response.ok) {
    throw Object.assign(new Error(`${url}: ${response.status}`), { status: response.status });
  }
  return response;
}

const unzip = async (response) => new Uint8Array(
  await new Response(response.body.pipeThrough(new DecompressionStream('gzip'))).arrayBuffer());

// Chunks fetched ahead of time, because every boot needs them.
const early = new Map();

async function chunkData(index, options) {
  const present = disk.present.has(index);
  const data = present ? await unzip(await download(`disk/${disk.id}/${index}.bin`, options)) : new Uint8Array(CHUNK);
  for (const [at, block] of store?.saved.get(index) ?? []) data.set(block, at);
  return data;
}

async function loadChunk(index, attempt = 0) {
  try {
    const ahead = early.get(index);
    early.delete(index);
    const data = await (ahead ?? chunkData(index));
    store?.saved.delete(index);
    fill(data);
    emu.provide_chunk(index);
  } catch (error) {
    // The files are gone for good once a new version of the site replaces them.
    const text = error.status === 404 ? 'This page is out of date. Refresh it.' : 'Disk read failed. Retrying…';
    post('trouble', { text });
    await new Promise((resolve) => setTimeout(resolve, Math.min(500 * 2 ** attempt, 8000)));
    return loadChunk(index, attempt + 1);
  }
  if (attempt) post('trouble', { text: '' });
  wake?.();
}

function save() {
  const count = emu.take_changed();
  if (!store || !count) return;
  const blocks = [];
  for (let i = 0; i < count; i++) {
    const index = emu.changed_block(i);
    blocks.push([index, bytes(emu.read_block(index), BLOCK).slice()]);
  }
  saving = saving.then(() => store.save(blocks)).catch(() => {
    if (store) post('unsaved', { reason: 'failed' });
    store = null;
  });
}

const channel = new MessageChannel();
let resume;
channel.port1.onmessage = () => resume();
const breathe = () => new Promise((resolve) => {
  resume = resolve;
  channel.port2.postMessage(0);
});
const nap = (ms) => new Promise((resolve) => {
  const timer = setTimeout(resolve, ms);
  wake = () => { clearTimeout(timer); resolve(); };
}).then(() => { wake = null; });

async function loop() {
  const text = new TextDecoder();
  let lastDraw = 0, lastSave = 0, lastSpeed = 0, lastExecuted = 0, busy = 0;
  while (!stopped) {
    const start = performance.now();
    let now = start, state;
    do {
      state = emu.run(now, Date.now(), 200000);
      for (let index; (index = emu.wanted_chunk()) >= 0;) loadChunk(index);
      now = performance.now();
    } while (state === 0 && now - start < 10);
    busy += now - start;

    const length = emu.serial_output();
    if (length) post('serial', { text: text.decode(bytes(emu.buffer_at(), length), { stream: true }) });

    if (now - lastDraw >= 15 || state !== 0) {
      lastDraw = now;
      const rows = emu.draw();
      if (rows) {
        const at = emu.picture() + emu.first_row() * WIDTH * 4;
        const pixels = new Uint8ClampedArray(emu.memory.buffer, at, rows * WIDTH * 4);
        context.putImageData(new ImageData(pixels, WIDTH, rows), 0, emu.first_row());
      }
    }
    if (now - lastSave > 500 || state < 0) {
      lastSave = now;
      save();
    }
    if (now - lastSpeed > 1000) {
      const total = emu.executed();
      post('speed', { mhz: (total - lastExecuted) / busy / 1000, load: busy / (now - lastSpeed) });
      [lastSpeed, lastExecuted, busy] = [now, total, 0];
    }

    if (state < 0) {
      stopped = true;
      await saving;
      post(state === -1 ? 'off' : 'restart');
    } else if (state > 0) {
      await nap(Math.max(0, Math.min(state - now, 16)));
    } else {
      await breathe();
    }
  }
}

function timeZone() {
  const minutes = new Date().getTimezoneOffset();
  const size = Math.abs(minutes);
  const clock = `${Math.floor(size / 60)}:${String(size % 60).padStart(2, '0')}`;
  return `TZ=LOCAL${minutes < 0 ? '-' : ''}${clock}`;
}

async function start(canvas, persist) {
  context = canvas.getContext('2d', { alpha: false });
  disk = await (await download('disk/manifest.json', { cache: 'no-cache' })).json();
  disk.present = new Set(disk.chunks);
  if (persist) {
    try {
      store = await Store.open(disk.id);
    } catch {
      post('unsaved', { reason: 'blocked' });
    }
  }
  const first = Promise.all([
    WebAssembly.instantiateStreaming(download('emulator.wasm', { priority: 'high' }), {}),
    download('kernel.bin', { priority: 'high' }).then(unzip),
  ]);
  let loaded = 0;
  for (const index of disk.boot) {
    const chunk = chunkData(index, { priority: 'low' });
    early.set(index, chunk);
    chunk.catch(() => {}).then(() => {
      loaded++;
      post('progress', { percent: Math.floor(100 * loaded / disk.boot.length) });
    });
  }
  const [module, kernel] = await first;
  emu = module.instance.exports;
  emu.create(RAM_MB, WIDTH, HEIGHT, disk.size);
  // A refresh is like a power cut. These options make Linux write a file's
  // contents before recording that they exist, and do so within a second.
  const mount = 'commit=1,nodelalloc,dioread_lock';
  const line = new TextEncoder().encode(
    `console=ttyS0 root=/dev/vda rootfstype=ext4 rootflags=${mount} rw quiet vt.global_cursor_default=0 ${timeZone()}`);
  fill(kernel, line, crypto.getRandomValues(new Uint8Array(32)));
  emu.load_kernel(kernel.length, line.length);
  post('running');
  await loop();
}

onmessage = ({ data }) => {
  switch (data.type) {
    case 'start':
      start(data.canvas, data.persist).catch((error) => {
        stopped = true;
        post('failed', { text: String(error?.message ?? error) });
      });
      return;
    case 'erase':
      stopped = true;
      saving.finally(async () => {
        store?.db.close();
        await done(indexedDB.deleteDatabase('linux-disk')).catch(() => {});
        post('erased');
      });
      return;
  }
  if (!emu || stopped) return;
  switch (data.type) {
    case 'key': emu.key(data.code, data.down); break;
    case 'move': emu.move_to(data.x, data.y); break;
    case 'button': emu.button(data.index, data.down); break;
    case 'wheel': emu.wheel(data.steps); break;
    case 'serial': fill(new TextEncoder().encode(data.text)); emu.serial_input(); break;
  }
  wake?.();
};
