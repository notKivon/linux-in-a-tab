// The network as Linux sees it. There is no real one: this answers ARP, ping
// and DNS itself, and ends each TCP connection here, passing on what it carries.
//
// DNS gives every name its own made-up address. A connection to one of those is
// then opened by name, so the relay can tell which site it is for.

const GUEST_MAC = [0x52, 0x54, 0, 0x12, 0x34, 0x56];
const ROUTER_MAC = [0x52, 0x54, 0, 0x12, 0x34, 0x01];
const GUEST = 0x0a00020f, ROUTER = 0x0a000202, DNS = 0x0a000203;
const NAMES = 0xc6120000; // 198.18.0.0, set aside for tests like this
const FIN = 1, SYN = 2, RST = 4, PSH = 8, ACK = 16;
const WINDOW = 256 * 1024, SCALE = 3;
const RETRY = 1000;

const dotted = (ip) => [24, 16, 8, 0].map((n) => ip >>> n & 255).join('.');

function sum(data, start = 0) {
  let total = start;
  for (let i = 0; i + 1 < data.length; i += 2) total += data[i] << 8 | data[i + 1];
  if (data.length & 1) total += data[data.length - 1] << 8;
  while (total > 0xffff) total = (total & 0xffff) + Math.floor(total / 0x10000);
  return total;
}

export class Network {
  // `deliver(frame)` sends a frame to Linux. `connect(host, port, events)` opens
  // a connection and returns { send, taken, end, close, waiting }. It calls
  // events.open, data, end and fail.
  constructor(deliver, connect, names = []) {
    this.deliver = deliver;
    this.connect = connect;
    this.names = names;
    this.links = new Map();
    this.id = 0;
  }

  receive(frame) {
    const view = new DataView(frame.buffer, frame.byteOffset, frame.length);
    if (frame.length < 34) return;
    const kind = view.getUint16(12);
    if (kind === 0x0806 && frame.length >= 42 && view.getUint16(20) === 1) this.arp(view);
    if (kind !== 0x0800) return;
    const header = (frame[14] & 15) * 4;
    const body = frame.subarray(14 + header, 14 + view.getUint16(16));
    const [from, to] = [view.getUint32(26), view.getUint32(30)];
    if (from !== GUEST) return;
    if (frame[23] === 1) this.ping(to, body);
    if (frame[23] === 6 && body.length >= 20) this.tcp(to, body);
    if (frame[23] === 17 && body.length > 8) this.udp(to, body);
  }

  arp(view) {
    const wanted = view.getUint32(38);
    if (wanted === GUEST || wanted >>> 8 !== GUEST >>> 8) return;
    const reply = new Uint8Array(42);
    const out = new DataView(reply.buffer);
    reply.set([...GUEST_MAC, ...ROUTER_MAC, 8, 6, 0, 1, 8, 0, 6, 4, 0, 2, ...ROUTER_MAC]);
    out.setUint32(28, wanted);
    reply.set(GUEST_MAC, 32);
    out.setUint32(38, GUEST);
    this.deliver(reply);
  }

  // Sends an IP packet to Linux. The checksum of ICMP is worked out differently.
  packet(protocol, from, body, checksumAt) {
    const frame = new Uint8Array(34 + body.length);
    const view = new DataView(frame.buffer);
    frame.set([...GUEST_MAC, ...ROUTER_MAC, 8, 0, 0x45]);
    view.setUint16(16, 20 + body.length);
    view.setUint16(18, this.id = this.id + 1 & 0xffff);
    view.setUint16(20, 0x4000);
    frame[22] = 64;
    frame[23] = protocol;
    view.setUint32(26, from);
    view.setUint32(30, GUEST);
    view.setUint16(24, ~sum(frame.subarray(14, 34)));
    frame.set(body, 34);
    const pseudo = protocol === 1 ? 0 : sum(frame.subarray(26, 34), protocol + body.length);
    view.setUint16(34 + checksumAt, ~sum(frame.subarray(34), pseudo));
    this.deliver(frame);
  }

  ping(to, body) {
    if (body.length < 8 || body[0] !== 8 || (to !== ROUTER && to !== DNS)) return;
    const reply = body.slice();
    reply.set([0, 0, 0, 0]);
    this.packet(1, to, reply, 2);
  }

  udp(to, body) {
    const view = new DataView(body.buffer, body.byteOffset, body.length);
    if (view.getUint16(2) !== 53) return;
    const answer = this.resolve(body.subarray(8));
    if (!answer) return;
    const reply = new Uint8Array(8 + answer.length);
    const out = new DataView(reply.buffer);
    out.setUint16(0, 53);
    out.setUint16(2, view.getUint16(0));
    out.setUint16(4, reply.length);
    reply.set(answer, 8);
    this.packet(17, to, reply, 6);
  }

  resolve(query) {
    if (query.length < 17 || query[2] & 0x80) return null;
    const labels = [];
    let at = 12;
    while (query[at]) {
      if (query[at] > 63 || at + query[at] >= query.length) return null;
      labels.push(String.fromCharCode(...query.subarray(at + 1, at + 1 + query[at])));
      at += query[at] + 1;
    }
    const end = at + 5;
    if (end > query.length) return null;
    const type = query[at + 1] << 8 | query[at + 2];
    const name = labels.join('.').toLowerCase();
    const known = /^[a-z0-9_-]+(\.[a-z0-9_-]+)+$/.test(name) && !/\.(arpa|local|lan)$/.test(name);
    const found = known && type === 1;
    const reply = new Uint8Array(end + (found ? 16 : 0));
    reply.set(query.subarray(0, end));
    reply.set([0x81, known ? 0x80 : 0x83, 0, 1, 0, found ? 1 : 0, 0, 0, 0, 0], 2);
    if (found) {
      let number = this.names.indexOf(name);
      if (number < 0) number = this.names.push(name) - 1;
      reply.set([0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4], end);
      new DataView(reply.buffer).setUint32(end + 12, NAMES + number + 1);
    }
    return reply;
  }

  tcp(to, body) {
    const view = new DataView(body.buffer, body.byteOffset, body.length);
    const segment = {
      from: view.getUint16(0), port: view.getUint16(2), seq: view.getUint32(4),
      ack: view.getUint32(8), flags: body[13], window: view.getUint16(14),
      data: body.subarray((body[12] >> 4) * 4),
    };
    const key = `${segment.from} ${to} ${segment.port}`;
    let link = this.links.get(key);
    if (link && segment.flags & SYN && link.opened) {
      // The port is being used again, so whatever it was used for is over.
      link.drop();
      link = null;
    }
    if (link) return link.receive(segment);
    if ((segment.flags & (SYN | ACK | RST)) !== SYN) {
      if (!(segment.flags & RST)) this.refuse(to, segment);
      return;
    }
    const number = to - NAMES - 1;
    const host = this.names[number] ?? (to >>> 17 === NAMES >>> 17 ? null : dotted(to));
    if (!host || to >>> 8 === GUEST >>> 8) return this.refuse(to, segment);
    this.links.set(key, new Link(this, key, to, segment, body, host));
  }

  refuse(from, { from: to, port, seq, ack, flags, data }) {
    const next = seq + data.length + (flags & SYN ? 1 : 0) + (flags & FIN ? 1 : 0);
    this.segment(from, port, to, flags & ACK ? ack : 0, next, RST | ACK, 0);
  }

  segment(from, port, to, seq, ack, flags, window, data = [], options = []) {
    const body = new Uint8Array(20 + options.length + data.length);
    const view = new DataView(body.buffer);
    view.setUint16(0, port);
    view.setUint16(2, to);
    view.setUint32(4, seq);
    view.setUint32(8, ack);
    body[12] = 5 + options.length / 4 << 4;
    body[13] = flags;
    view.setUint16(14, window);
    body.set(options, 20);
    body.set(data, 20 + options.length);
    this.packet(6, from, body, 16);
  }

  close() {
    for (const link of [...this.links.values()]) link.drop();
  }
}

// One TCP connection. Frames are not lost on the way to Linux, but Linux may
// drop them when it is short of memory, so what it has not acknowledged is kept.
class Link {
  constructor(network, key, address, { from, port, seq, window }, body, host) {
    Object.assign(this, { network, key, address, from, port, window });
    this.received = seq + 1 >>> 0;
    this.base = Math.random() * 2 ** 32 >>> 0; // the first byte not acknowledged
    this.kept = []; // chunks from there on
    this.keptLength = 0;
    this.sent = 0; // how much of that has gone out
    this.largest = 536;
    this.scale = null;
    for (let i = 20; i < (body[12] >> 4) * 4 && body[i];) {
      if (body[i] === 1) { i++; continue; }
      if (body[i] === 2) this.largest = Math.max(body[i + 2] << 8 | body[i + 3], 64);
      if (body[i] === 3) this.scale = Math.min(body[i + 2], 14);
      i += Math.max(body[i + 1], 2);
    }
    this.opened = false;
    this.remote = network.connect(host, port, {
      open: () => this.open(),
      data: (data) => { this.kept.push(data); this.keptLength += data.length; this.push(); },
      end: () => { this.ending = true; this.push(); },
      fail: () => this.fail(),
    });
  }

  send(flags, data, seq = this.base + this.sent, options) {
    const window = this.scale === null ? 0xffff : flags & SYN ? 0xffff : WINDOW >> SCALE;
    this.network.segment(this.address, this.port, this.from, seq >>> 0, this.received,
      flags, window, data, options);
  }

  open() {
    if (this.opened || this.over) return;
    this.opened = true;
    const options = [2, 4, 1460 >> 8, 1460 & 255];
    if (this.scale !== null) options.push(1, 3, 3, SCALE);
    this.send(SYN | ACK, [], this.base, options);
    this.synced = false;
  }

  fail() {
    if (this.over) return;
    this.send(RST | ACK);
    this.drop();
  }

  drop() {
    this.over = true;
    clearTimeout(this.timer);
    this.remote.close();
    if (this.network.links.get(this.key) === this) this.network.links.delete(this.key);
  }

  receive({ seq, ack, flags, window, data }) {
    if (flags & RST) return this.drop();
    if (flags & SYN) return; // Asking again while the connection opens.
    if (!this.opened) return;
    this.window = window << (this.scale ?? 0);
    if (flags & ACK) this.acknowledged(ack);
    const old = this.received - seq | 0;
    const length = data.length + (flags & FIN ? 1 : 0);
    if (length && old >= 0 && old < length && !this.guestEnded) {
      // Too much waiting to go out: ignore this, and Linux will send it again.
      if (this.remote.waiting() > 4 * WINDOW) return;
      const fresh = data.slice(old);
      if (fresh.length) this.remote.send(fresh);
      this.received = seq + length >>> 0;
      if (flags & FIN) {
        this.guestEnded = true;
        this.remote.end();
      }
    }
    if (length) this.send(ACK);
    this.push();
    if (this.guestEnded && this.finished) this.drop();
  }

  acknowledged(ack) {
    let moved = ack - this.base | 0;
    if (moved <= 0) return;
    if (!this.synced) {
      this.synced = true;
      this.base = this.base + 1 >>> 0;
      moved--;
    }
    if (this.endSent && moved === this.keptLength + 1) {
      this.finished = true;
      moved--;
    }
    if (moved > this.keptLength) return;
    this.base = this.base + moved >>> 0;
    this.keptLength -= moved;
    this.sent = Math.max(0, this.sent - moved);
    if (moved) this.remote.taken(moved);
    while (moved > 0) {
      const first = this.kept[0];
      if (first.length > moved) {
        this.kept[0] = first.subarray(moved);
        break;
      }
      moved -= first.length;
      this.kept.shift();
    }
    clearTimeout(this.timer);
    this.timer = null;
  }

  // Sends as much as Linux has room for.
  push() {
    if (!this.synced || this.over) return;
    while (this.sent < this.keptLength && this.sent < this.window) {
      const size = Math.min(this.largest, 1460, this.keptLength - this.sent, this.window - this.sent);
      const data = this.piece(this.sent, size);
      this.send(ACK | PSH, data);
      this.sent += size;
    }
    if (this.ending && !this.endSent && this.sent === this.keptLength) {
      this.send(FIN | ACK);
      this.endSent = true;
    }
    if (!this.timer && (this.sent || (this.endSent && !this.finished))) {
      this.timer = setTimeout(() => {
        this.timer = null;
        this.sent = 0;
        this.endSent = false;
        this.push();
      }, RETRY);
    }
  }

  piece(at, size) {
    const out = new Uint8Array(size);
    let done = 0;
    for (const chunk of this.kept) {
      if (done === size) break;
      if (at >= chunk.length) {
        at -= chunk.length;
        continue;
      }
      const part = chunk.subarray(at, at + size - done);
      out.set(part, done);
      done += part.length;
      at = 0;
    }
    return out;
  }
}

// Opens connections through the relay, one WebSocket for each.
// `worker/relay.js` describes what they say to each other. Linux learns only that
// a connection failed, so `refused(host, reason)` is told why.
export function relay(url, passcode, refused = () => {}) {
  return (host, port, events) => {
    const socket = new WebSocket(url);
    socket.binaryType = 'arraybuffer';
    let state = 'opening', taken = 0, sent = 0; // sent: what the relay has yet to pass on
    const say = (what) => { if (socket.readyState === 1) socket.send(what); };
    socket.onopen = () => say(JSON.stringify({ host, port, passcode: passcode() }));
    socket.onmessage = ({ data }) => {
      if (typeof data !== 'string') return events.data(new Uint8Array(data));
      if (data === 'open') {
        state = 'open';
        events.open();
      } else if (data === 'end') {
        state = 'ended';
        events.end();
      } else if (data.startsWith('took ')) {
        sent -= Number(data.slice(5));
      } else {
        if (state === 'opening') refused(host, data);
        state = 'refused';
        events.fail(data);
      }
    };
    socket.onclose = () => {
      if (state === 'opening') refused(host, 'No relay');
      if (state !== 'ended') events.fail('');
    };
    return {
      send(data) {
        sent += data.length;
        say(data);
      },
      waiting: () => sent,
      end: () => say('end'),
      close: () => { state = 'ended'; socket.close(); },
      // Tells the relay now and then how much has arrived, so it can keep pace.
      taken(count) {
        taken += count;
        if (taken < 65536) return;
        say(`took ${taken}`);
        taken = 0;
      },
    };
  };
}
