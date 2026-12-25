// Runs the emulator away from the page, so the page stays responsive.
import { Network, relay } from './net.js';
import { BLOCK, CHUNK, PIECE, Store } from './store.js';
import { load, tidy, translate } from './translator.js';

const WIDTH = 1024, HEIGHT = 768, RAM_MB = 256;
const FRAME = 32768;

let emu, context, disk, store, network, speaker;
let wake = null; // Ends the current nap early.
let stopped = false;
let passcode = '';
let uptime = 0; // How long Linux had been running when this page took over.
let saving = null;
let saves = false; // Whether to save. The store is still read from if not.
let clock = 0; // How long Linux had been running when it last ran.

const post = (type, data = {}, transfer = []) => postMessage({ type, ...data }, transfer);
const bytes = (at, length) => new Uint8Array(emu.memory.buffer, at, length);
const encode = (text) => new TextEncoder().encode(text);
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function fill(...parts) {
  let at = emu.buffer(parts.reduce((n, p) => n + p.length, 0));
  for (const part of parts) {
    bytes(at, part.length).set(part);
    at += part.length;
  }
}

async function download(url, options) {
  const response = await fetch(url, options);
  if (!response.ok) {
    throw Object.assign(new Error(`${url}: ${response.status}`), { status: response.status });
  }
  return response;
}

const unzip = async (packed) => new Uint8Array(await new Response(
  new Blob([packed]).stream().pipeThrough(new DecompressionStream('gzip'))).arrayBuffer());

// Disk

// Compressed chunks fetched ahead of time, as promises.
const ahead = new Map();

function fetchChunk(index, options) {
  if (!ahead.has(index)) {
    const chunk = download(`disk/${disk.id}/${index}.bin`, options).then((r) => r.arrayBuffer());
    // A failure is dealt with, by trying again, only if the chunk is needed.
    chunk.catch(() => ahead.delete(index));
    ahead.set(index, chunk);
  }
  return ahead.get(index);
}

const wantAll = (list, options) => list.filter((index) => !loaded.has(index))
  .map((index) => fetchChunk(index, options));

const loaded = new Set();
async function loadChunk(index, attempt = 0) {
  loaded.add(index);
  // A program's first chunk means the rest will be wanted soon.
  for (const program of disk.programs) if (program.includes(index)) wantAll(program);
  try {
    const data = disk.present.has(index) ? await unzip(await fetchChunk(index)) : new Uint8Array(CHUNK);
    for (const [at, block] of store?.saved.get(index) ?? []) data.set(block, at);
    store?.saved.delete(index);
    ahead.delete(index);
    fill(data);
    emu.provide_chunk(index);
  } catch (error) {
    // The files are gone for good once a new version of the site replaces them.
    if (error.status === 404 && attempt > 2) return post('outdated');
    post('trouble', { text: 'Disk read failed. Retrying…' });
    await pause(Math.min(500 * 2 ** attempt, 8000));
    return loadChunk(index, attempt + 1);
  }
  if (attempt) post('trouble', { text: '' });
  wake?.();
}

// Fetches the menu's programs while nothing else is going on.
async function fetchPrograms() {
  await pause(3000);
  const { saveData, type } = navigator.connection ?? {};
  if (saveData || type === 'cellular') return;
  for (const program of disk.programs) {
    await Promise.allSettled(wantAll(program, { priority: 'low' }));
  }
}

// Saving

let settled = false; // The desktop is up, so RAM is worth saving.
let ramFits = true;
let nextSave = 0;

function save(now) {
  if (!saves || saving) return;
  const start = performance.now();
  const blocks = [];
  const count = emu.take_changed();
  for (let i = 0; i < count; i++) {
    const index = emu.changed_block(i);
    blocks.push([index, bytes(emu.read_block(index), BLOCK).slice()]);
  }
  let ram = null, session;
  if (!stopped && settled && ramFits) {
    ram = [];
    const base = emu.ram();
    const pieces = emu.take_dirty();
    for (let i = 0; i < pieces; i++) {
      const index = emu.dirty_piece(i);
      ram.push(index < 0 ? [-1 - index, null] : [index, bytes(base + index * PIECE, PIECE).slice()]);
    }
    const length = emu.save_state();
    session = { uptime: now, names: network.names, state: bytes(emu.buffer_at(), length).slice() };
  } else if (!count && !stopped) {
    return;
  }
  saving = store.save(blocks, ram, session).catch(async () => {
    // There may be room for the disk alone.
    if (ram) {
      ramFits = false;
      await store.save(blocks, null);
      return;
    }
    throw new Error('full');
  }).catch(() => {
    post('unsaved', { reason: 'failed' });
    saves = false;
  }).then(() => {
    saving = null;
    // Go easy on slow storage, but never fall far behind.
    const now = performance.now();
    nextSave = now + Math.min(Math.max(500, 2 * (now - start)), 2000);
  });
}

// Files

function message(type, data = new Uint8Array(0)) {
  const head = new Uint8Array(5);
  head[0] = type.charCodeAt(0);
  new DataView(head.buffer).setUint32(1, data.length, true);
  fill(head, data);
  emu.bridge_input();
  wake?.();
}

async function sendFile(file) {
  message('F', encode(file.name).slice(0, 200));
  const reader = file.stream().getReader();
  for (let sent = 0; ;) {
    const { done: over, value } = await reader.read();
    if (over) break;
    for (let at = 0; at < value.length; at += FRAME) {
      while (emu.bridge_waiting() > 16 * FRAME) await pause(10);
      if (stopped) return;
      message('D', value.subarray(at, at + FRAME));
    }
    sent += value.length;
    post('sending', { name: file.name, percent: Math.floor(100 * sent / file.size) });
  }
  message('E');
}

let sending = Promise.resolve();
let incoming = null;
function receive(type, data) {
  const text = () => new TextDecoder().decode(data);
  switch (type) {
    case 'F': incoming = { name: text(), parts: [] }; break;
    case 'D': incoming?.parts.push(data); break;
    case 'X': incoming = null; break;
    case 'E':
      if (incoming) post('file', { name: incoming.name, blob: new Blob(incoming.parts) });
      incoming = null;
      break;
    case 'Y': post('received', { path: text() }); break;
    case 'N': post('trouble', { text: `Couldn’t add the file: ${text()}` }); break;
    case 'W': post('window', { text: text() }); break;
  }
}

// Running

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
  const origin = performance.now() - uptime;
  let lastDraw = 0, lastSpeed = performance.now(), lastExecuted = emu.executed(), busy = 0;
  while (!stopped) {
    const start = performance.now();
    let now = start, state;
    do {
      state = emu.run(now - origin, Date.now(), 200000);
      for (let index; (index = emu.wanted_chunk()) >= 0;) loadChunk(index);
      for (let n; (n = emu.frame_sent());) network.receive(bytes(emu.buffer_at(), n).slice());
      now = performance.now();
    } while (state === 0 && now - start < 8);
    busy += now - start;
    tidy(emu);

    const length = emu.serial_output();
    if (length) post('serial', { text: text.decode(bytes(emu.buffer_at(), length), { stream: true }) });
    for (let n; (n = emu.bridge_output());) {
      const data = bytes(emu.buffer_at(), n).slice();
      receive(String.fromCharCode(data[0]), data.subarray(1));
    }
    const heard = emu.sound_output();
    if (heard && speaker) {
      const samples = new Int16Array(bytes(emu.buffer_at(), heard).slice().buffer);
      speaker.postMessage({ rate: emu.sound_rate(), samples }, [samples.buffer]);
    }

    if (now - lastDraw >= 15 || state !== 0) {
      lastDraw = now;
      const rows = emu.draw();
      if (rows) {
        const at = emu.picture() + emu.first_row() * WIDTH * 4;
        const pixels = new Uint8ClampedArray(emu.memory.buffer, at, rows * WIDTH * 4);
        context.putImageData(new ImageData(pixels, WIDTH, rows), 0, emu.first_row());
      }
    }
    clock = now - origin;
    if (now > nextSave) save(clock);
    if (now - lastSpeed > 1000) {
      const total = emu.executed();
      const load = busy / (now - lastSpeed);
      post('speed', { mhz: (total - lastExecuted) / busy / 1000, load });
      const up = now - origin;
      settled ||= up > 60000 || (up > 6000 && load < 0.5);
      [lastSpeed, lastExecuted, busy] = [now, total, 0];
    }

    if (state < 0) {
      stopped = true;
      await saving;
      save(now - origin);
      await saving;
      post(state === -1 ? 'off' : 'restart');
    } else if (state > 0) {
      await nap(Math.max(0, Math.min(state - (now - origin), 16)));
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

async function bootKernel(kernel) {
  const image = await unzip(await kernel);
  // A refresh can be like a power cut. These options make Linux write a file's
  // contents before recording that they exist, and do so within a second.
  const mount = 'commit=1,nodelalloc,dioread_lock';
  const line = encode(
    `console=ttyS0 root=/dev/vda rootfstype=ext4 rootflags=${mount} rw quiet vt.global_cursor_default=0 ${timeZone()}`);
  fill(image, line, crypto.getRandomValues(new Uint8Array(32)));
  emu.load_kernel(image.length, line.length);
}

// Carries on from where the last visit ended. Returns false if that fails.
async function resumeSession({ uptime: before, names, state }) {
  const base = emu.ram();
  await store.readRam((index, data) => bytes(base + index * PIECE, PIECE).set(data));
  fill(state);
  if (!emu.load_state()) return false;
  uptime = before;
  network.names.push(...names);
  message('T', encode(String(Date.now())));
  // Keys held when the page closed were never let go of.
  for (let code = 1; code < 128; code++) emu.key(code, false);
  for (const button of [0, 1, 2]) emu.button(button, false);
  settled = true;
  return true;
}

async function start({ canvas, persist, port }) {
  context = canvas.getContext('2d', { alpha: false });
  speaker = port;
  const code = download('emulator.wasm', { priority: 'high' }).then((r) => r.arrayBuffer());
  disk = await (await download('disk/manifest.json', { cache: 'no-cache' })).json();
  disk.present = new Set(disk.chunks);
  const wasm = await code;
  if (persist) {
    try {
      const digest = await crypto.subtle.digest('SHA-256', wasm);
      store = await Store.open(disk.id, [...new Uint8Array(digest)].join());
      saves = true;
    } catch {
      post('unsaved', { reason: 'blocked' });
    }
  }
  const create = async () => {
    emu = await load(wasm);
    emu.create(RAM_MB, WIDTH, HEIGHT, disk.size);
    translate(emu);
  };
  await create();
  const url = new URL('relay', location.href);
  url.protocol = url.protocol.replace('http', 'ws');
  network = new Network((frame) => {
    fill(frame);
    emu.frame_arrived();
    wake?.();
  }, relay(url, () => passcode, (host, reason) => post('refused', { host, reason })));

  let resumed = false;
  if (store?.session) {
    try {
      resumed = await resumeSession(store.session);
    } catch (error) {
      console.warn('Could not resume:', error);
    }
    if (!resumed) {
      network.names.length = 0;
      await create();
    }
    store.session = null;
  }
  if (!resumed) {
    const kernel = download('kernel.bin', { priority: 'high' }).then((r) => r.arrayBuffer());
    // What is in the database has to stop describing the last session.
    await store?.save([], null);
    let count = 0;
    for (const chunk of wantAll(disk.boot, { priority: 'low' })) {
      chunk.catch(() => {}).then(() => {
        count++;
        post('progress', { percent: Math.floor(100 * count / disk.boot.length) });
      });
    }
    await bootKernel(kernel);
  }
  post('running');
  fetchPrograms();
  await loop();
}

// Stops, waits for the last save, does something, and has the page reload.
async function finish(action) {
  stopped = true;
  wake?.();
  await saving;
  try {
    await action();
    post('restart');
  } catch (error) {
    post('failed', { text: String(error?.message ?? error) });
  }
}

const actions = {
  start: (data) => start(data).catch((error) => {
    stopped = true;
    post('failed', { text: String(error?.message ?? error) });
  }),
  erase: () => finish(async () => {
    store?.close();
    await Store.erase().catch(() => {});
  }),
  passcode: (data) => { passcode = data.passcode; },
};

const running = {
  key: ({ code, down }) => emu.key(code, down),
  move: ({ x, y }) => emu.move_to(x, y),
  button: ({ index, down }) => emu.button(index, down),
  wheel: ({ steps }) => emu.wheel(steps),
  serial({ text }) {
    fill(encode(text));
    emu.serial_input();
  },
  open({ command }) { message('O', encode(command)); },
  // The page is being hidden, and may not be back.
  save() { nextSave = 0; },
  files({ files }) {
    for (const file of files) {
      sending = sending.then(() => sendFile(file)).catch(() => {
        message('X');
        post('trouble', { text: `Couldn’t read ${file.name}.` });
      });
    }
  },
  // Linux restarts itself, or if it does not answer, is made to.
  async restart() {
    message('R');
    await pause(6000);
    // If this fails, what was last saved is still whole.
    if (!stopped) finish(() => store?.save([], null).catch(() => {}));
  },
  async backup() {
    if (!saves) return post('trouble', { text: 'Backups need browser storage.' });
    await saving;
    save(clock);
    await saving;
    if (!saves) return;
    post('file', { name: 'linux-disk.backup', blob: await store.backup() });
  },
  async restore({ file }) {
    if (!saves) return;
    // Linux keeps running until this works, in case the file is no good.
    saves = false;
    await saving;
    try {
      await store.restore(file, disk.size / BLOCK);
    } catch (error) {
      saves = true;
      return post('trouble', {
        text: error.reason === 'version' ? 'That backup needs a different disk image.'
          : 'That isn’t a disk backup.',
      });
    }
    stopped = true;
    post('restart');
  },
};

onmessage = ({ data }) => {
  if (actions[data.type]) return actions[data.type](data);
  if (!emu || !network || stopped) return;
  running[data.type]?.(data);
  wake?.();
};
