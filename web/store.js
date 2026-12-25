// What is kept between visits, in IndexedDB: changed disk blocks, the contents
// of RAM and the state of the machine.
//
// Each save is one transaction, so what is stored is always the whole computer
// as it was at a single moment. Without RAM, only the disk is: starting from
// that is like starting after a power cut.

export const CHUNK = 256 * 1024, BLOCK = 4096, PIECE = 16384;
const NAME = 'linux-disk', STORES = ['blocks', 'about', 'ram'];

export const done = (request) => new Promise((resolve, reject) => {
  request.onsuccess = () => resolve(request.result);
  request.onerror = () => reject(request.error);
});
const finished = (transaction) => new Promise((resolve, reject) => {
  transaction.oncomplete = resolve;
  transaction.onerror = transaction.onabort = () => reject(transaction.error);
});

function connect() {
  const request = indexedDB.open(NAME, 2);
  request.onupgradeneeded = () => {
    for (const name of STORES) {
      if (!request.result.objectStoreNames.contains(name)) request.result.createObjectStore(name);
    }
  };
  return done(request);
}

export class Store {
  // `image` identifies the disk image and `version` the emulator.
  static async open(image, version) {
    const store = new Store();
    store.db = await connect();
    store.image = image;
    store.version = version;
    store.saved = new Map(); // for each chunk, its changed blocks
    const read = store.db.transaction(STORES);
    const about = read.objectStore('about');
    const [savedFor, session] = await Promise.all([done(about.get('image')), done(about.get('session'))]);
    if (savedFor !== image) {
      // Blocks saved from a different disk image would corrupt this one.
      await store.replace([]);
      return store;
    }
    const [blocks, table] = [store.db.transaction('blocks'), 'blocks'];
    const [keys, values] = await Promise.all([
      done(blocks.objectStore(table).getAllKeys()), done(blocks.objectStore(table).getAll()),
    ]);
    keys.forEach((block, i) => {
      const chunk = Math.floor(block * BLOCK / CHUNK);
      if (!store.saved.has(chunk)) store.saved.set(chunk, []);
      store.saved.get(chunk).push([block * BLOCK % CHUNK, values[i]]);
    });
    if (session?.version === version) store.session = session;
    return store;
  }

  // Calls `each(number, data)` for every piece of RAM that is not all zeros.
  async readRam(each) {
    const table = this.db.transaction('ram').objectStore('ram');
    const [keys, values] = await Promise.all([done(table.getAllKeys()), done(table.getAll())]);
    keys.forEach((key, i) => each(key, values[i]));
  }

  // `ram` is a list of [number, data or null for zeros], or null to forget RAM.
  async save(blocks, ram, session) {
    const write = this.db.transaction(STORES, 'readwrite', { durability: 'relaxed' });
    const table = write.objectStore('blocks'), pieces = write.objectStore('ram');
    for (const [index, data] of blocks) table.put(data, index);
    if (ram) {
      for (const [index, data] of ram) data ? pieces.put(data, index) : pieces.delete(index);
      write.objectStore('about').put({ ...session, version: this.version }, 'session');
    } else {
      pieces.clear();
      write.objectStore('about').delete('session');
    }
    await finished(write);
  }

  // Starts again with only these blocks changed.
  async replace(blocks) {
    const write = this.db.transaction(STORES, 'readwrite');
    const end = finished(write);
    try {
      for (const name of STORES) write.objectStore(name).clear();
      write.objectStore('about').put(this.image, 'image');
      for (const [index, data] of blocks) write.objectStore('blocks').put(data, index);
    } catch (error) {
      // Without this, what came before the error would still be carried out.
      write.abort();
      await end.catch(() => {});
      throw error;
    }
    await end;
  }

  // A backup is a line of JSON, then the blocks it lists, all compressed.
  async backup() {
    const table = this.db.transaction('blocks').objectStore('blocks');
    const [keys, values] = await Promise.all([done(table.getAllKeys()), done(table.getAll())]);
    const head = `${JSON.stringify({ image: this.image, blocks: keys })}\n`;
    return new Response(new Blob([head, ...values]).stream()
      .pipeThrough(new CompressionStream('gzip'))).blob();
  }

  // `size` is how many blocks the disk has.
  async restore(file, size) {
    const data = new Uint8Array(await new Response(
      file.stream().pipeThrough(new DecompressionStream('gzip'))).arrayBuffer());
    const end = data.indexOf(10);
    const { image, blocks } = JSON.parse(new TextDecoder().decode(data.subarray(0, end)));
    if (image !== this.image) {
      throw Object.assign(new Error('different image'), { reason: 'version' });
    }
    if (data.length !== end + 1 + blocks.length * BLOCK) throw new Error('wrong length');
    const valid = blocks.every((index) => Number.isInteger(index) && index >= 0 && index < size);
    if (!valid || new Set(blocks).size !== blocks.length) throw new Error('wrong blocks');
    await this.replace(blocks.map((index, i) => {
      const at = end + 1 + i * BLOCK;
      return [index, data.slice(at, at + BLOCK)];
    }));
  }

  close() {
    this.db.close();
  }

  static erase() {
    return done(indexedDB.deleteDatabase(NAME));
  }
}
