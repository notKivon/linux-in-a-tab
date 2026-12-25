// Carries TCP connections for the Linux in the page, one per WebSocket.
//
// The page first sends {"host", "port", "passcode"}. The answer is "open", or a
// reason why not. After that, binary messages are the connection's contents, and
// "end" from either side means it has no more to send. The page says "took <n>"
// as it uses up what it was sent.
import { connect } from 'cloudflare:sockets';

// What anyone may reach. Everything else needs the passcode.
const PACKAGES = ['cdn.alpinelinux.org', 'dl-cdn.alpinelinux.org'];
const PACKAGE_LIMIT = 500e6;
const AHEAD = 1 << 20;
// Shorter ones could be guessed.
const SHORTEST_PASSCODE = 12;

async function same(a, b) {
  const digest = async (text) => new Uint8Array(
    await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text)));
  return crypto.subtle.timingSafeEqual(await digest(a), await digest(b));
}

async function refusal({ host, port, passcode }, env) {
  if (typeof host !== 'string' || host.length > 253 || !/^[a-z0-9_.-]+$/i.test(host)
    || !Number.isInteger(port) || port < 1 || port > 65535) return 'Bad request';
  if (PACKAGES.includes(host) && (port === 80 || port === 443)) return null;
  if (typeof passcode !== 'string' || !passcode) return 'Passcode needed';
  if (!env.PASSCODE || env.PASSCODE.length < SHORTEST_PASSCODE) return 'This site’s owner hasn’t set a valid passcode';
  if (!await same(passcode, env.PASSCODE)) return 'Wrong passcode';
  return port === 25 ? 'Port not allowed' : null;
}

async function serve(page, env) {
  // Messages may arrive while an earlier one is being dealt with.
  const inbox = [];
  let wake = () => {}, closed = false, room = AHEAD, roomier = () => {};
  page.addEventListener('message', ({ data }) => {
    if (typeof data === 'string' && data.startsWith('took ')) {
      room += Number(data.slice(5)) || 0;
      roomier();
      return;
    }
    inbox.push(data);
    wake();
  });
  const gone = () => { closed = true; wake(); roomier(); };
  page.addEventListener('close', gone);
  page.addEventListener('error', gone);
  const next = async () => {
    while (!inbox.length && !closed) await new Promise((resolve) => { wake = resolve; });
    return inbox.shift();
  };

  let socket;
  try {
    let request;
    try {
      request = JSON.parse(await next());
    } catch {
      request = {};
    }
    const reason = await refusal(request ?? {}, env);
    if (reason) return page.close(1000, page.send(reason));
    if (request.check) return page.close(1000, page.send('open'));
    socket = connect({ hostname: request.host, port: request.port }, { allowHalfOpen: true });
    await socket.opened;
    page.send('open');

    const limit = PACKAGES.includes(request.host) ? PACKAGE_LIMIT : Infinity;
    const down = (async () => {
      let total = 0;
      for await (const data of socket.readable) {
        total += data.length;
        if (closed || total > limit) return;
        page.send(data);
        room -= data.length;
        while (room <= 0 && !closed) await new Promise((resolve) => { roomier = resolve; });
      }
      if (!closed) page.send('end');
    })();
    const up = (async () => {
      const writer = socket.writable.getWriter();
      for (let data; (data = await next()) !== undefined;) {
        if (data === 'end') {
          await writer.close();
          return;
        }
        if (typeof data !== 'string') await writer.write(new Uint8Array(data));
      }
      // The page has gone.
      await socket.close();
    })();
    await Promise.all([down, up]);
  } catch {
    if (!closed) page.send('Cannot connect');
  }
  socket?.close().catch(() => {});
  if (!closed) page.close(1000);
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
    const { success } = await env.LIMIT.limit({ key: request.headers.get('CF-Connecting-IP') ?? '' });
    if (!success) return new Response('Too many connections', { status: 429 });
    const [client, server] = Object.values(new WebSocketPair());
    server.accept();
    server.binaryType = 'arraybuffer';
    context.waitUntil(serve(server, env));
    return new Response(null, { status: 101, webSocket: client });
  },
};
