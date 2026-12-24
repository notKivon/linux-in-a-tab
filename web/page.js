// The page around the emulator: screen, keyboard, mouse and buttons.

const $ = (id) => document.getElementById(id);
const canvas = $('canvas');
const worker = new Worker('worker.js');
const send = (type, data) => worker.postMessage({ type, ...data });

let warning = '';
const show = (text) => { $('status').textContent = text || warning; };

function stop(text, button) {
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
    canvas.focus();
  },
  speed({ mhz, load }) {
    $('light').className = load > 0.5 ? 'busy' : 'on';
    linux.speed = { mhz, load };
  },
  serial({ text }) { linux.serial = (linux.serial + text).slice(-100000); },
  trouble({ text }) { show(text); },
  unsaved({ reason }) {
    warning = reason === 'failed'
      ? 'Saving failed. New changes won’t be saved.'
      : 'Storage unavailable. Changes won’t be saved.';
    show('');
  },
  off() { stop('Linux has shut down.', 'Turn on'); },
  restart() { location.reload(); },
  erased() { location.reload(); },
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

function start() {
  // A refresh should carry on without asking again.
  sessionStorage.setItem('started', '1');
  $('text').textContent = 'Starting…';
  $('again').hidden = true;
  $('again').onclick = () => location.reload();
  const screen = canvas.transferControlToOffscreen();
  claimDisk().then((persist) => {
    if (!persist) {
      warning = 'Linux is open in another tab. Changes here won’t be saved.';
      $('erase').hidden = true;
      show('');
    }
    worker.postMessage({ type: 'start', canvas: screen, persist }, [screen]);
  });
}
$('again').onclick = start;
if (sessionStorage.getItem('started')) start();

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

canvas.addEventListener('keydown', (event) => {
  // Leave Command shortcuts to the browser. macOS hides key-ups during them.
  if (event.metaKey) return letGo();
  const code = KEYS[event.code];
  if (!code) return;
  event.preventDefault();
  press(code, true);
  // macOS reports only that Caps Lock changed, not a press and release.
  if (code === KEYS.CapsLock) press(code, false);
});
canvas.addEventListener('keyup', (event) => {
  const code = KEYS[event.code];
  if (!code) return;
  event.preventDefault();
  if (code === KEYS.CapsLock && /Mac/.test(navigator.platform)) press(code, true);
  press(code, false);
});
canvas.addEventListener('blur', letGo);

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
const BUTTONS = [0, 2, 1]; // The browser puts middle before right; Linux doesn't.
canvas.addEventListener('pointermove', point);
canvas.addEventListener('pointerdown', (event) => {
  event.preventDefault();
  canvas.focus();
  canvas.setPointerCapture(event.pointerId);
  point(event);
  if (event.button < 3) send('button', { index: BUTTONS[event.button], down: true });
});
canvas.addEventListener('pointerup', (event) => {
  point(event);
  if (event.button < 3) send('button', { index: BUTTONS[event.button], down: false });
});
canvas.addEventListener('contextmenu', (event) => event.preventDefault());
let scrolled = 0;
canvas.addEventListener('wheel', (event) => {
  event.preventDefault();
  scrolled += event.deltaMode ? event.deltaY * 30 : event.deltaY;
  const steps = Math.trunc(scrolled / 40);
  if (steps) send('wheel', { steps: -steps });
  scrolled -= steps * 40;
}, { passive: false });

$('erase').onclick = () => $('confirm').showModal();
$('confirm').onclose = () => {
  if ($('confirm').returnValue === 'erase') {
    stop('Erasing…', '');
    send('erase');
  }
  $('confirm').returnValue = '';
  canvas.focus();
};
$('full').onclick = async () => {
  await $('screen').requestFullscreen();
  navigator.keyboard?.lock?.().catch(() => {}); // Sends Escape to Linux too.
  canvas.focus();
};
