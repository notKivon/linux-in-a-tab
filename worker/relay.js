// Carries TCP connections for the Linux in the page, one per WebSocket.
//
// The page first sends {"host", "port", "passcode"}. The answer is "open", or a
// reason why not. After that, binary messages are the connection's contents, and
// "end" from either side means it has no more to send. Each side says "took <n>"
// as it uses up what it was sent, so that the other can keep pace.
//
// Alpine's packages are the exception. Their servers also serve many other sites,
// so the relay reads each request itself and fetches only what is Alpine's.
import { connect } from 'cloudflare:sockets';
import { packageRequest, visitor } from './checks.js';

// What anyone may reach, over HTTP. Everything else needs the passcode.
const PACKAGES = ['cdn.alpinelinux.org', 'dl-cdn.alpinelinux.org'];
const PACKAGE_LIMIT = 500e6, LIMIT_REACHED = 'Download limit reached';
const PACKAGE_IDLE = 120e3, PATIENCE = 15e3; // milliseconds
const LONGEST_REQUEST = 16384;
const AHEAD = 1 << 20;
const MOST_WAITING = 4 * AHEAD; // more than the page sends without being told to
// Shorter ones could be guessed.
const SHORTEST_PASSCODE = 12;

async function same(a, b) {
  const digest = async (text) => new Uint8Array(
    await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text)));
  return crypto.subtle.timingSafeEqual(await digest(a), await digest(b));
}

async function check({ host, port, passcode }, env) {
  if (typeof host !== 'string' || host.length > 253 || !/^[a-z0-9_.-]+$/i.test(host)
    || !Number.isInteger(port) || port < 1 || port > 65535) return { refusal: 'Bad request' };
  if (PACKAGES.includes(host) && port === 80) return { packages: true };
  if (typeof passcode !== 'string' || !passcode) return { refusal: 'Passcode needed' };
  if (!env.PASSCODE || env.PASSCODE.length < SHORTEST_PASSCODE) {
    return { refusal: 'This site’s owner hasn’t set a valid passcode' };
  }
  if (!await same(passcode, env.PASSCODE)) return { refusal: 'Wrong passcode' };
  return port === 25 ? { refusal: 'Port not allowed' } : {};
}

// Answers requests for packages. `deliver` waits until there is room for more.
const RETURNED = ['accept-ranges', 'content-length', 'content-range', 'content-type', 'date', 'etag',
  'last-modified', 'location'];
async function servePackages(host, signal, next, deliver) {
  let text = '', total = 0;
  const say = (words) => deliver(new TextEncoder().encode(words));
  for (;;) {
    let end;
    while ((end = text.indexOf('\r\n\r\n')) < 0) {
      const data = await next();
      if (data === undefined || data === 'end') return;
      if (typeof data === 'string') continue;
      if (text.length + data.byteLength > LONGEST_REQUEST) return say('HTTP/1.1 431 Too Long\r\n\r\n');
      text += new TextDecoder('latin1').decode(data);
    }
    const request = packageRequest(text.slice(0, end));
    text = text.slice(end + 4);
    if (!request) return say('HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n');
    const { method, path, headers } = request;
    const answer = await fetch(`https://${host}${path}`, { method, headers, redirect: 'manual', signal });
    const encoded = answer.headers.has('content-encoding'); // Then the length is wrong.
    const names = RETURNED.filter((name) => answer.headers.has(name) && !(encoded && name === 'content-length'));
    const last = request.last || (answer.body && !names.includes('content-length'));
    await say([`HTTP/1.1 ${answer.status} ${answer.statusText}`,
      ...names.map((name) => `${name}: ${answer.headers.get(name)}`),
      `connection: ${last ? 'close' : 'keep-alive'}`, '', ''].join('\r\n'));
    if (method === 'GET' && answer.body) {
      for await (const data of answer.body) {
        total += data.length;
        if (total > PACKAGE_LIMIT) throw new Error(LIMIT_REACHED);
        await deliver(data);
      }
    }
    if (last) return;
  }
}

async function serve(page, env) {
  // Messages may arrive while an earlier one is being dealt with.
  const inbox = [];
  let waiting = 0, closed = false, room = AHEAD, socket, timer;
  let wake = () => {}, roomier = () => {};
  const leaving = new AbortController();
  const gone = () => {
    closed = true;
    clearTimeout(timer);
    wake();
    roomier();
    leaving.abort();
    socket?.close().catch(() => {});
  };
  const stop = (reason) => {
    if (closed) return;
    if (reason) page.send(reason);
    page.close(1000);
    gone();
  };
  const patience = (time) => {
    clearTimeout(timer);
    if (!closed) timer = setTimeout(stop, time, 'Timed out');
  };
  page.addEventListener('message', ({ data }) => {
    if (closed) return;
    if (typeof data === 'string' && data.startsWith('took ')) {
      const taken = Number(data.slice(5));
      if (Number.isInteger(taken) && taken > 0) room = Math.min(room + taken, AHEAD);
      return roomier();
    }
    waiting += typeof data === 'string' ? data.length : data.byteLength;
    if (waiting > MOST_WAITING) return stop('Too much data');
    inbox.push(data);
    wake();
  });
  page.addEventListener('close', gone);
  page.addEventListener('error', gone);
  const next = async () => {
    while (!inbox.length && !closed) await new Promise((resolve) => { wake = resolve; });
    if (closed) return undefined;
    const data = inbox.shift();
    waiting -= typeof data === 'string' ? data.length : data.byteLength;
    return data;
  };
  let taken = 0;
  const used = (count) => {
    taken += count;
    if (taken < 65536 || closed) return;
    page.send(`took ${taken}`);
    taken = 0;
  };
  const deliver = async (data) => {
    if (closed) return;
    page.send(data);
    room -= data.length;
    while (room <= 0 && !closed) await new Promise((resolve) => { roomier = resolve; });
  };

  try {
    patience(PATIENCE);
    let request;
    try {
      request = JSON.parse(await next());
    } catch { /* refused below */ }
    const { refusal, packages } = await check(request ?? {}, env);
    if (refusal) return stop(refusal);
    if (request.check) return stop('open');
    if (closed) return;
    if (packages) {
      page.send('open');
      patience(PACKAGE_IDLE);
      await servePackages(request.host, leaving.signal, async () => {
        const data = await next();
        patience(PACKAGE_IDLE);
        if (data?.byteLength) used(data.byteLength);
        return data;
      }, (data) => {
        patience(PACKAGE_IDLE);
        return deliver(data);
      });
      if (!closed) page.send('end');
      return stop();
    }
    socket = connect({ hostname: request.host, port: request.port }, { allowHalfOpen: true });
    await socket.opened;
    clearTimeout(timer);
    if (closed) return;
    page.send('open');

    const down = async () => {
      for await (const data of socket.readable) {
        if (closed) return;
        await deliver(data);
      }
      if (!closed) page.send('end');
    };
    const up = async () => {
      const writer = socket.writable.getWriter();
      for (let data; (data = await next()) !== undefined;) {
        if (data === 'end') return writer.close();
        if (typeof data === 'string') continue;
        await writer.write(new Uint8Array(data));
        used(data.byteLength);
      }
    };
    await Promise.all([down(), up()]);
    stop();
  } catch (error) {
    stop(error.message === LIMIT_REACHED ? LIMIT_REACHED : 'Cannot connect');
  }
}

export default {
  async fetch(request, env, context) {
    const url = new URL(request.url);
    if (url.pathname !== '/relay') return new Response('Not found', { status: 404 });
    if (request.headers.get('Upgrade') !== 'websocket') {
      return new Response('Expected a WebSocket', { status: 426 });
    }
    // Other sites may not use the relay through their visitors.
    if (request.headers.get('Origin') !== url.origin) return new Response('Forbidden', { status: 403 });
    const { success } = await env.LIMIT.limit({ key: visitor(request.headers.get('CF-Connecting-IP') ?? '') });
    if (!success) return new Response('Too many connections', { status: 429 });
    const [client, server] = Object.values(new WebSocketPair());
    server.accept();
    server.binaryType = 'arraybuffer';
    context.waitUntil(serve(server, env));
    return new Response(null, { status: 101, webSocket: client });
  },
};
