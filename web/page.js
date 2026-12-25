// The page around the emulator: screen, keyboard, mouse and menu.
import { setUpGames } from './games.js';
import { setUpTouch } from './touch.js';

const $ = (id) => document.getElementById(id);
const canvas = $('canvas');
const worker = new Worker('worker.js', { type: 'module' });
const send = (type, data) => worker.postMessage({ type, ...data });

let warning = '';
const show = (text) => { $('status').textContent = text || warning; };
let fading;
function tell(text) {
  show(text);
  clearTimeout(fading);
  fading = setTimeout(() => show(''), 6000);
}

// Browsers can be set to refuse storage. The page works without it.
function recall(storage, name) {
  try { return window[storage].getItem(name); } catch { return null; }
}
function remember(storage, name, value) {
  try { window[storage].setItem(name, value); } catch { /* It is forgotten. */ }
}

const whileRunning = ['add', 'backup', 'restore', 'restart'].map($);
for (const item of [...whileRunning, $('play')]) item.disabled = true;

function stop(text, button) {
  for (const item of [...whileRunning, $('play')]) item.disabled = true;
  $('text').textContent = text;
  $('again').textContent = button;
  $('again').hidden = !button;
  $('message').hidden = false;
  $('light').className = '';
  show('');
}

const handlers = {
  progress({ percent }) {
    show(percent < 100 ? `Loading… ${percent}%` : '');
  },
  running() {
    $('message').hidden = true;
    for (const item of whileRunning) item.disabled = false;
    canvas.focus();
  },
  speed({ mhz, load }) {
    $('light').className = load > 0.5 ? 'busy' : 'on';
    linux.speed = { mhz, load };
  },
  serial({ text }) { linux.serial = (linux.serial + text).slice(-100000); },
  trouble({ text }) { text ? tell(text) : show(''); },
  refused({ host, reason }) {
    tell({
      'Passcode needed': `${host} needs a passcode: Menu > Network.`,
      'Wrong passcode': 'Wrong passcode. Change it in Menu > Network.',
      'Cannot connect': `Can’t reach ${host}. It may be hosted on Cloudflare.`,
      'No relay': 'The network is unavailable.',
    }[reason] ?? `${host}: ${reason}.`);
  },
  sending({ name, percent }) { show(percent < 100 ? `Adding ${name}… ${percent}%` : ''); },
  received({ path }) { tell(`Saved as ${path}`); },
  file({ name, blob }) {
    const link = document.createElement('a');
    link.href = URL.createObjectURL(blob);
    link.download = name;
    link.click();
    setTimeout(() => URL.revokeObjectURL(link.href), 60000);
  },
  outdated() {
    warning = 'This page is out of date. Refresh it.';
    show('');
  },
  unsaved({ reason }) {
    warning = reason === 'failed'
      ? 'Saving failed. Changes won’t be saved.'
      : 'Storage unavailable. Changes won’t be saved.';
    show('');
  },
  off() { stop('Linux has shut down.', 'Turn on'); },
  restart() { location.reload(); },
  failed({ text }) { stop(`Emulator error: ${text}`, 'Try again'); },
};
worker.onmessage = ({ data }) => handlers[data.type]?.(data);
worker.onerror = (event) => stop(`The emulator crashed: ${event.message}`, 'Restart');

// For use from the browser's developer tools.
const linux = window.linux = {
  serial: '',
  speed: null,
  send: (text) => send('serial', { text }),
};

// Two tabs writing to one disk would corrupt it, so only the first may save.
// After a refresh, the old page can take a moment to let go.
function claimDisk() {
  if (!navigator.locks) return Promise.resolve(true);
  return new Promise((resolve) => {
    navigator.locks.request('linux-disk', { signal: AbortSignal.timeout(2000) }, () => {
      resolve(true);
      return new Promise(() => {});
    }).catch(() => resolve(false));
  });
}

let passcode = recall('localStorage', 'passcode') ?? '';

// Sound. Browsers allow it only after a click or a key press.
let sound = null, muted = recall('localStorage', 'muted') === '1';
function setUpSound() {
  const { port1, port2 } = new MessageChannel();
  if (!window.AudioContext) return port2;
  sound = new AudioContext({ latencyHint: 'interactive' });
  sound.audioWorklet?.addModule('speaker.js').then(() => {
    const speaker = new AudioWorkletNode(sound, 'speaker', {
      numberOfInputs: 0, outputChannelCount: [2],
    });
    speaker.port.postMessage({ port: port1 }, [port1]);
    speaker.connect(sound.destination);
  });
  const allow = () => { if (!muted && sound.state === 'suspended') sound.resume(); };
  for (const type of ['pointerup', 'keydown']) addEventListener(type, allow, true);
  if (!muted) allow();
  else sound.suspend();
  return port2;
}

function start() {
  // A refresh should carry on without asking again.
  remember('sessionStorage', 'started', '1');
  $('text').textContent = 'Starting…';
  $('again').hidden = true;
  $('again').onclick = () => location.reload();
  const screen = canvas.transferControlToOffscreen();
  const port = setUpSound();
  send('passcode', { passcode });
  claimDisk().then((persist) => {
    if (!persist) {
      warning = 'Linux is open in another tab. Changes here won’t be saved.';
      for (const id of ['erase', 'backup', 'restore']) $(id).hidden = true;
      show('');
    }
    worker.postMessage({ type: 'start', canvas: screen, persist, port }, [screen, port]);
  });
}
// Linux key codes, by the position of the key on the keyboard.
const KEYS = {
  Escape: 1, Minus: 12, Equal: 13, Backspace: 14, Tab: 15, BracketLeft: 26, BracketRight: 27,
  Enter: 28, ControlLeft: 29, Semicolon: 39, Quote: 40, Backquote: 41, ShiftLeft: 42,
  Backslash: 43, Comma: 51, Period: 52, Slash: 53, ShiftRight: 54, NumpadMultiply: 55,
  AltLeft: 56, Space: 57, CapsLock: 58, NumLock: 69, ScrollLock: 70, NumpadSubtract: 74,
  NumpadAdd: 78, NumpadDecimal: 83, IntlBackslash: 86, F11: 87, F12: 88, NumpadEnter: 96,
  ControlRight: 97, NumpadDivide: 98, AltRight: 100, Home: 102, ArrowUp: 103, PageUp: 104,
  ArrowLeft: 105, ArrowRight: 106, End: 107, ArrowDown: 108, PageDown: 109, Insert: 110,
  Delete: 111,
};
[...'1234567890'].forEach((c, i) => { KEYS[`Digit${c}`] = 2 + i; });
[...'QWERTYUIOP'].forEach((c, i) => { KEYS[`Key${c}`] = 16 + i; });
[...'ASDFGHJKL'].forEach((c, i) => { KEYS[`Key${c}`] = 30 + i; });
[...'ZXCVBNM'].forEach((c, i) => { KEYS[`Key${c}`] = 44 + i; });
for (let i = 1; i <= 10; i++) KEYS[`F${i}`] = 58 + i;
[...'789 456 1230'].forEach((c, i) => { if (c !== ' ') KEYS[`Numpad${c}`] = 71 + i; });

const held = new Set();
function press(code, down) {
  if (down === held.has(code)) return; // Linux repeats held keys itself.
  down ? held.add(code) : held.delete(code);
  send('key', { code, down });
}
const letGo = () => { for (const code of [...held]) press(code, false); };

function keyDown(event) {
  // Leave Command shortcuts to the browser. macOS hides key-ups during them.
  if (event.metaKey) return letGo();
  const code = KEYS[event.code];
  if (!code) return;
  event.preventDefault();
  press(code, true);
  // macOS reports only that Caps Lock changed, not a press and release.
  if (code === KEYS.CapsLock) press(code, false);
}
function keyUp(event) {
  const code = KEYS[event.code];
  if (!code) return;
  event.preventDefault();
  if (code === KEYS.CapsLock && /Mac/.test(navigator.platform)) press(code, true);
  press(code, false);
}
for (const field of [canvas, $('typing')]) {
  field.addEventListener('keydown', keyDown);
  field.addEventListener('keyup', keyUp);
  field.addEventListener('blur', letGo);
}

// Pasting types the text out.
const PLAIN = '`1234567890-=[]\\;\',./', SHIFTED = '~!@#$%^&*()_+{}|:"<>?';
const PLACES = ['Backquote', ...[...'1234567890'].map((c) => `Digit${c}`), 'Minus', 'Equal',
  'BracketLeft', 'BracketRight', 'Backslash', 'Semicolon', 'Quote', 'Comma', 'Period', 'Slash'];
function type(text) {
  for (const c of text.replace(/\r\n?/g, '\n')) {
    const at = PLAIN.indexOf(c) >= 0 ? PLAIN.indexOf(c) : SHIFTED.indexOf(c);
    const name = { ' ': 'Space', '\n': 'Enter', '\t': 'Tab' }[c] ?? PLACES[at] ?? `Key${c.toUpperCase()}`;
    const code = KEYS[name];
    if (!code) continue;
    const shift = SHIFTED.includes(c) || (c >= 'A' && c <= 'Z');
    if (shift) press(KEYS.ShiftLeft, true);
    press(code, true);
    press(code, false);
    if (shift) press(KEYS.ShiftLeft, false);
  }
}
linux.type = type;
document.addEventListener('paste', (event) => {
  if (document.activeElement === canvas) type(event.clipboardData.getData('text/plain'));
});

function point(event) {
  const box = canvas.getBoundingClientRect();
  send('move', {
    x: (event.clientX - box.left) / box.width,
    y: (event.clientY - box.top) / box.height,
  });
}
const button = (index, down) => send('button', { index, down });
const wheel = (steps) => send('wheel', { steps });
// Browsers report only the first button to go down and the last to come up. What
// happens in between shows up as movement. `now` has a bit for each: left, right
// and middle. A press counts only if it `begins` on the screen.
let buttonsDown = 0;
function setButtons(now, begins = false) {
  if (!buttonsDown && !begins) return;
  for (const index of [0, 1, 2]) {
    if ((now ^ buttonsDown) >> index & 1) button(index, Boolean(now >> index & 1));
  }
  buttonsDown = now & 7;
}
const isTouch = (event) => event.pointerType === 'touch';
canvas.addEventListener('pointermove', (event) => {
  if (isTouch(event)) return;
  point(event);
  setButtons(event.buttons);
});
canvas.addEventListener('pointerdown', (event) => {
  if (isTouch(event)) return;
  event.preventDefault();
  canvas.focus();
  canvas.setPointerCapture(event.pointerId);
  point(event);
  setButtons(event.buttons, true);
});
canvas.addEventListener('pointerup', (event) => {
  if (isTouch(event)) return;
  point(event);
  setButtons(event.buttons);
});
canvas.addEventListener('pointercancel', (event) => { if (!isTouch(event)) setButtons(0); });
canvas.addEventListener('contextmenu', (event) => event.preventDefault());
let scrolled = 0;
canvas.addEventListener('wheel', (event) => {
  event.preventDefault();
  scrolled += event.deltaMode ? event.deltaY * 30 : event.deltaY;
  const steps = Math.trunc(scrolled / 40);
  if (steps) wheel(-steps);
  scrolled -= steps * 40;
}, { passive: false });
linux.zoomTo = setUpTouch({ canvas, point, button, wheel, press, type, KEYS });
const windowChanged = setUpGames({ canvas, send, press, button, setButtons, wheel, zoomTo: linux.zoomTo, tell, KEYS });
handlers.window = (data) => {
  $('play').disabled = false; // Before now, the desktop wasn't up.
  windowChanged(data);
};

// Files dropped on the page go to the home folder.
function addFiles(list) {
  const files = [...list];
  if (files.length) send('files', { files });
}
let over = 0;
const hasFiles = (event) => event.dataTransfer?.types.includes('Files');
addEventListener('dragenter', (event) => {
  if (hasFiles(event) && ++over === 1) $('drop').hidden = false;
});
addEventListener('dragleave', (event) => {
  if (hasFiles(event) && --over === 0) $('drop').hidden = true;
});
addEventListener('dragover', (event) => { if (hasFiles(event)) event.preventDefault(); });
addEventListener('drop', (event) => {
  if (!hasFiles(event)) return;
  event.preventDefault();
  over = 0;
  $('drop').hidden = true;
  const items = [...event.dataTransfer.items].filter((item) => item.kind === 'file');
  if (items.some((item) => item.webkitGetAsEntry?.()?.isDirectory)) {
    tell('Zip folders before adding them.');
  }
  addFiles(items.filter((item) => !item.webkitGetAsEntry?.()?.isDirectory)
    .map((item) => item.getAsFile()));
});

// The menu
const menu = $('menu');
menu.addEventListener('toggle', () => {
  $('mute').textContent = muted ? 'Turn sound on' : 'Mute';
});
menu.addEventListener('click', ({ target }) => {
  if (target.closest('button, a')) menu.hidePopover();
});
function choose(accept, then) {
  const input = document.createElement('input');
  Object.assign(input, { type: 'file', accept, multiple: !accept });
  input.onchange = () => then(input.files);
  input.click();
}
// Shows a dialog, and carries on if its main button is chosen.
function ask(id, then) {
  const dialog = $(id);
  dialog.returnValue = '';
  dialog.onclose = () => {
    if (dialog.returnValue) then();
    canvas.focus();
  };
  dialog.showModal();
}
$('add').onclick = () => choose('', addFiles);
$('backup').onclick = () => send('backup');
$('restore').onclick = () => choose('.backup', ([file]) => {
  ask('confirm-restore', () => send('restore', { file }));
});
$('mute').onclick = () => {
  muted = !muted;
  remember('localStorage', 'muted', muted ? '1' : '0');
  muted ? sound?.suspend() : sound?.resume();
};
$('restart').onclick = () => {
  tell('Restarting…');
  send('restart');
};
$('erase').onclick = () => ask('confirm-erase', () => {
  stop('Erasing…', '');
  send('erase');
});
$('network').onclick = () => {
  $('passcode').value = passcode;
  ask('internet', () => setPasscode($('passcode').value.trim()));
};
function setPasscode(text) {
  passcode = text;
  remember('localStorage', 'passcode', passcode);
  send('passcode', { passcode });
  if (!passcode) return;
  const url = new URL('relay', location.href);
  url.protocol = url.protocol.replace('http', 'ws');
  const socket = new WebSocket(url);
  let answer = 'The network is unavailable.';
  socket.onopen = () => socket.send(JSON.stringify({ host: 'example.com', port: 443, passcode, check: true }));
  socket.onmessage = ({ data }) => { answer = data === 'open' ? 'Passcode accepted.' : `${data}.`; };
  socket.onclose = () => tell(answer);
}
$('full').hidden = !document.fullscreenEnabled;
$('full').onclick = async () => {
  // On phones, the buttons for games are outside the screen.
  const phone = matchMedia('(pointer: coarse)').matches;
  await (phone ? document.documentElement : $('screen')).requestFullscreen();
  navigator.keyboard?.lock?.().catch(() => {}); // Sends Escape to Linux too.
  canvas.focus();
};
document.addEventListener('visibilitychange', () => { if (document.hidden) send('save'); });

$('again').onclick = start;
if (recall('sessionStorage', 'started')) start();
