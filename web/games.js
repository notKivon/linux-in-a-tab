// Games: zooming in on them, on-screen buttons for phones, and capturing the
// mouse for Doom. Linux reports which window is in use (active-window.c).

const $ = (id) => document.getElementById(id);
const WIDTH = 1024, HEIGHT = 768;
const phone = matchMedia('(pointer: coarse)');

// Buttons are [label, key, key...], pressed together. A stick is the four keys
// for up, down, left and right; `corners` adds the diagonals in the same order.
const ARROWS = ['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'];
const GAMES = {
  2048: {},
  brogue: {
    stick: ARROWS,
    actions: [['Explore', 'KeyX'], ['Stairs', 'ShiftLeft', 'Period'], ['Search', 'KeyS'], ['Rest', 'KeyZ']],
    extras: [['New', 'KeyN'], ['Items', 'KeyI'], ['Throw', 'KeyT'], ['Enter', 'Enter'], ['Esc', 'Escape']],
  },
  chess: {},
  doom: {
    captures: true,
    stick: ['ArrowUp', 'ArrowDown', 'KeyA', 'KeyD'],
    actions: [['Fire', 'ControlLeft'], ['Use', 'Space']],
    extras: [['Weapon', 'wheel'], ['Map', 'Tab'], ['Yes', 'KeyY'], ['Enter', 'Enter'], ['Esc', 'Escape']],
  },
  gameboy: {
    stick: ARROWS,
    actions: [['B', 'KeyZ'], ['A', 'KeyX']],
    extras: [['Select', 'Backspace'], ['Start', 'Enter'], ['Games', 'Escape']],
  },
  mines: {},
  nethack: {
    stick: ['KeyK', 'KeyJ', 'KeyH', 'KeyL'], corners: ['KeyY', 'KeyU', 'KeyB', 'KeyN'],
    actions: [['Pick up', 'Comma'], ['Search', 'KeyS'], ['Down', 'ShiftLeft', 'Period'], ['Up', 'ShiftLeft', 'Comma']],
    extras: [['Items', 'KeyI'], ['Eat', 'KeyE'], ['Yes', 'KeyY'], ['No', 'KeyN'], ['Enter', 'Enter'], ['Esc', 'Escape']],
  },
  snake: { stick: ARROWS },
  solitaire: {},
  tetris: {
    stick: ARROWS,
    actions: [['Rotate', 'KeyX'], ['Drop', 'Space']],
    extras: [['Hold', 'KeyC'], ['Pause', 'KeyP']],
  },
};

// What Games in the page's menu offers, as in guest/image/files/menu.
const MENU = {
  2048: '2048', Brogue: 'brogue', Chess: 'chess', Doom: 'doom', 'Doom 2': 'doom 2', 'Game Boy': 'gameboy',
  Minesweeper: 'mines', NetHack: 'xterm -name nethack -title NetHack -e nethack', Snake: 'snake',
  Solitaire: 'solitaire', Tetris: 'tetris',
};

export function setUpGames({ canvas, send, press, button, setButtons, wheel, zoomTo, tell, KEYS }) {
  const screen = $('screen');
  let game = null, area = null, last = '', heard = 0;
  let zoomed = true; // Phones can switch back to the whole desktop.

  $('play').onclick = () => $('games').showModal();
  for (const [name, command] of Object.entries(MENU)) {
    const choice = document.createElement('button');
    choice.textContent = name;
    choice.onclick = () => send('open', { command });
    $('games').querySelector('p').append(choice);
  }

  // On-screen buttons

  let controls = []; // for each, a function that lets go of it
  const pad = document.createElement('div');
  pad.id = 'pad';
  pad.hidden = true;
  screen.after(pad);
  // Taking the focus would close the phone's keyboard.
  for (const type of ['mousedown', 'touchstart', 'contextmenu']) {
    pad.addEventListener(type, (event) => event.preventDefault(), { passive: false });
  }
  const make = (kind, parent, text = '') => {
    const element = document.createElement(kind === 'button' ? 'button' : 'div');
    if (kind !== 'button') element.className = kind;
    element.textContent = text;
    parent.append(element);
    return element;
  };

  function makeButton(parent, [label, ...keys]) {
    const element = make('button', parent, label);
    let down = false;
    const set = (now) => {
      if (now === down) return;
      down = now;
      element.classList.toggle('down', now);
      if (keys[0] === 'wheel') return now && wheel(1);
      for (const key of now ? keys : [...keys].reverse()) press(KEYS[key], now);
    };
    controls.push(() => set(false));
    element.addEventListener('pointerdown', (event) => {
      event.preventDefault();
      element.setPointerCapture(event.pointerId);
      set(true);
    });
    for (const type of ['pointerup', 'pointercancel', 'lostpointercapture']) {
      element.addEventListener(type, () => set(false));
    }
  }

  function makeStick(parent, keys, corners) {
    const stick = make('stick', parent);
    for (const [i, arrow] of ['↑', '↓', '←', '→'].entries()) make(`arrow a${i}`, stick, arrow);
    let held = [];
    const set = (now) => {
      for (const key of held) if (!now.includes(key)) press(KEYS[key], false);
      for (const key of now) if (!held.includes(key)) press(KEYS[key], true);
      held = now;
    };
    controls.push(() => set([]));
    const follow = (event) => {
      const box = stick.getBoundingClientRect();
      const x = (event.clientX - box.left) / box.width * 2 - 1, y = (event.clientY - box.top) / box.height * 2 - 1;
      const size = Math.hypot(x, y);
      if (size < 0.18) return set([]);
      // Within 22.5 degrees of a diagonal, both directions count.
      const across = Math.abs(x) / size > 0.38, along = Math.abs(y) / size > 0.38;
      const vertical = y < 0 ? 0 : 1, horizontal = x < 0 ? 2 : 3;
      if (corners && across && along) return set([corners[vertical * 2 + horizontal - 2]]);
      const both = GAMES[game]?.captures || game === 'gameboy';
      if (across && along && both) return set([keys[vertical], keys[horizontal]]);
      set([keys[Math.abs(x) > Math.abs(y) ? horizontal : vertical]]);
    };
    stick.addEventListener('pointerdown', (event) => {
      event.preventDefault();
      stick.setPointerCapture(event.pointerId);
      follow(event);
    });
    stick.addEventListener('pointermove', (event) => {
      if (stick.hasPointerCapture(event.pointerId)) follow(event);
    });
    for (const type of ['pointerup', 'pointercancel', 'lostpointercapture']) stick.addEventListener(type, () => set([]));
  }

  function makePad({ stick, corners, actions = [], extras = [] }) {
    // Controls that are taken away don't hear the finger lift.
    for (const letGo of controls) letGo();
    controls = [];
    pad.replaceChildren();
    const row = make('extras', pad);
    for (const extra of extras) makeButton(row, extra);
    const desktop = make('button', row, 'Desktop');
    // Touching the pad never makes a click.
    desktop.onpointerup = () => {
      zoomed = !zoomed;
      desktop.textContent = zoomed ? 'Desktop' : 'Game';
      arrange();
    };
    if (stick) makeStick(pad, stick, corners);
    if (actions.length) {
      const group = make('actions', pad);
      for (const action of actions) makeButton(group, action);
    }
    pad.classList.toggle('bare', !stick);
  }

  // Zooming. On a phone, the screen takes the shape of the game's window, title
  // bar included, so that it can be closed. Doom fills the screen everywhere.

  function arrange() {
    const captures = game && GAMES[game].captures;
    const crop = game && phone.matches && zoomed;
    document.body.classList.toggle('playing', Boolean(game && phone.matches));
    document.body.classList.toggle('cropped', Boolean(crop));
    pad.hidden = !(game && phone.matches);
    zoomTo();
    canvas.style.clipPath = '';
    for (const name of ['width', 'height', 'left', 'top']) canvas.style[name] = '';
    if (!game) return;
    let { x, y, width, height } = area;
    if (crop) {
      if (!captures) {
        const [left, right, top, bottom] = area.frame;
        [x, y, width, height] = [x - left, y - top, width + left + right, height + top + bottom];
      }
      document.body.style.setProperty('--shape', width / height);
      canvas.style.width = `${100 * WIDTH / width}%`;
      canvas.style.height = `${100 * HEIGHT / height}%`;
      canvas.style.left = `${-100 * x / width}%`;
      canvas.style.top = `${-100 * y / height}%`;
    } else if (captures && !phone.matches) {
      zoomTo(x, y, width, height);
      const far = [y, WIDTH - x - width, HEIGHT - y - height, x];
      const whole = [HEIGHT, WIDTH, HEIGHT, WIDTH];
      canvas.style.clipPath = `inset(${far.map((n, i) => `${Math.max(0, 100 * n / whole[i])}%`).join(' ')})`;
    }
  }
  new ResizeObserver(() => { if (game && GAMES[game].captures) arrange(); }).observe(screen);
  phone.addEventListener('change', () => arrange());

  // Doom turns as the pointer moves. When it would leave the window, it goes
  // back in at the other side, and Doom takes that as moving on.

  let px = 0, py = 0, touch = null;
  const captured = () => document.pointerLockElement === canvas;
  const wrap = (n, size) => ((n % size) + size) % size;
  function turn(dx, dy) {
    px = wrap(px + dx, area.width);
    py = wrap(py + dy, area.height);
    send('move', { x: (area.x + Math.floor(px) + 0.5) / WIDTH, y: (area.y + Math.floor(py) + 0.5) / HEIGHT });
  }
  async function capture() {
    canvas.focus();
    try {
      await canvas.requestPointerLock();
    } catch { /* Browsers refuse just after Escape. The next click works. */ }
  }
  const plays = () => game && GAMES[game].captures && (!phone.matches || zoomed);

  const mouse = {
    pointerdown(event) {
      if (!captured()) return capture();
      setButtons(event.buttons, true);
    },
    pointermove(event) {
      if (captured()) turn(event.movementX, event.movementY);
      setButtons(event.buttons);
    },
    // The button may have gone down before Doom opened or captured the mouse.
    pointerup(event) { setButtons(event.buttons); },
    pointercancel() { setButtons(0); },
  };
  const finger = {
    pointerdown(event) {
      if (touch) return;
      canvas.setPointerCapture(event.pointerId);
      touch = { id: event.pointerId, x: event.clientX, y: event.clientY, moved: 0 };
    },
    pointermove(event) {
      if (touch?.id !== event.pointerId) return;
      const dx = event.clientX - touch.x, dy = event.clientY - touch.y;
      Object.assign(touch, { x: event.clientX, y: event.clientY, moved: touch.moved + Math.hypot(dx, dy) });
      if (touch.moved > 6) turn(dx * 2, dy);
    },
    pointerup(event) {
      if (touch?.id !== event.pointerId) return;
      if (touch.moved <= 6) {
        turn(0, 0);
        button(0, true);
        setTimeout(() => button(0, false), 60);
      }
      touch = null;
    },
    pointercancel(event) { if (touch?.id === event.pointerId) touch = null; },
  };
  // A finger belongs to whatever it first touched, until it lifts.
  const fingers = new Set();
  for (const type of ['pointerdown', 'pointermove', 'pointerup', 'pointercancel']) {
    screen.addEventListener(type, (event) => {
      if (event.pointerType === 'touch' && type !== 'pointerdown') {
        if (!fingers.has(event.pointerId)) return;
        if (type !== 'pointermove') fingers.delete(event.pointerId);
      } else {
        if (!plays() || event.target !== canvas) return;
        if (event.pointerType === 'touch') fingers.add(event.pointerId);
      }
      event.stopPropagation();
      event.preventDefault();
      (event.pointerType === 'touch' ? finger : mouse)[type]?.(event);
    }, true);
  }
  // Escape frees the mouse, and browsers don't pass it on. Send it, for the menu.
  let letting = false;
  document.addEventListener('pointerlockchange', () => {
    if (captured() || letting || !plays()) return letting = false;
    setButtons(0);
    press(KEYS.Escape, true);
    press(KEYS.Escape, false);
    tell('Click to use the mouse.');
  });

  function change(text) {
    const [name, ...numbers] = text.split(' ');
    const [x, y, width, height, ...frame] = numbers.map(Number);
    const next = Object.hasOwn(GAMES, name) ? name : null;
    const before = game;
    game = next;
    area = next && { x, y, width, height, frame };
    if (next !== before) {
      zoomed = true;
      touch = null;
      if (before && captured()) {
        letting = true;
        document.exitPointerLock();
      }
      if (next) {
        makePad(GAMES[next]);
        [px, py] = [width / 2, height / 2];
        if (GAMES[next].captures && !phone.matches) tell('Click to use the mouse.');
      }
    }
    // Without a game, this would undo the visitor's own zooming.
    if (before || next) arrange();
  }

  document.addEventListener('visibilitychange', () => { heard = performance.now(); });
  setInterval(() => {
    // The reports stop when Linux does.
    if (game && !document.hidden && performance.now() - heard > 15000) change(last = '');
  }, 5000);

  // Some games close and reopen their window as they start.
  let gone;
  return ({ text }) => {
    heard = performance.now();
    if (text === last) return;
    clearTimeout(gone);
    last = text;
    gone = setTimeout(change, text ? 0 : 700, text);
  };
}
