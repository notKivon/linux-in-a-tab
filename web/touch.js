// Phones and tablets: fingers as a mouse, zooming, and the on-screen keyboard.
//
// A tap is a click where the finger is, a drag is a drag, and holding still is a
// right click. Two fingers scroll, or zoom if they move apart. When zoomed in,
// they move the view instead of scrolling.

const HOLD = 500, SLOP = 8, MOST = 5;
const $ = (id) => document.getElementById(id);

export function setUpTouch({ canvas, point, button, wheel, press, type, KEYS }) {
  const view = { scale: 1, x: 0, y: 0 };
  function show(scale, x, y) {
    const { offsetWidth: width, offsetHeight: height } = canvas;
    view.scale = Math.min(Math.max(scale, 1), MOST);
    view.x = Math.min(0, Math.max(x, width * (1 - view.scale)));
    view.y = Math.min(0, Math.max(y, height * (1 - view.scale)));
    canvas.style.transform = view.scale === 1 ? '' : `translate(${view.x}px, ${view.y}px) scale(${view.scale})`;
  }

  // Shows part of the screen, given in its own pixels, or without arguments all.
  function zoomTo(x = 0, y = 0, width = canvas.width, height = canvas.height) {
    const { offsetWidth, offsetHeight } = canvas;
    const scale = Math.min(MOST, canvas.width / width, canvas.height / height);
    show(scale, offsetWidth / 2 - (x + width / 2) * scale * offsetWidth / canvas.width,
      offsetHeight / 2 - (y + height / 2) * scale * offsetHeight / canvas.height);
  }

  const fingers = new Map();
  let held = null; // the mouse button that is down
  let first = null, timer = null, pair = null, scrolled = 0;
  const release = () => {
    clearTimeout(timer);
    if (held !== null) button(held, false);
    held = null;
    first = null;
  };
  const measure = () => {
    const [a, b] = [...fingers.values()];
    return {
      x: (a.clientX + b.clientX) / 2, y: (a.clientY + b.clientY) / 2,
      apart: Math.hypot(a.clientX - b.clientX, a.clientY - b.clientY),
    };
  };

  canvas.addEventListener('pointerdown', (event) => {
    if (event.pointerType !== 'touch') return;
    event.preventDefault();
    canvas.setPointerCapture(event.pointerId);
    fingers.set(event.pointerId, event);
    if (fingers.size === 1) {
      first = event;
      point(event);
      timer = setTimeout(() => {
        held = 1;
        button(held, true);
        navigator.vibrate?.(10);
      }, HOLD);
    } else if (fingers.size === 2) {
      release();
      pair = { ...measure(), view: { ...view }, zooming: false };
      scrolled = 0;
    }
  });

  canvas.addEventListener('pointermove', (event) => {
    if (!fingers.has(event.pointerId)) return;
    fingers.set(event.pointerId, event);
    if (first && fingers.size === 1) {
      const moved = Math.hypot(event.clientX - first.clientX, event.clientY - first.clientY);
      if (held === null && moved > SLOP) {
        clearTimeout(timer);
        held = 0;
        point(first);
        button(held, true);
      }
      if (held !== null) point(event);
    } else if (pair && fingers.size === 2) {
      const now = measure();
      if (Math.abs(now.apart - pair.apart) > 4 * SLOP) pair.zooming = true;
      if (pair.zooming || pair.view.scale > 1) {
        const scale = Math.min(Math.max(pair.zooming ? pair.view.scale * now.apart / pair.apart : pair.view.scale, 1), MOST);
        const box = $('screen').getBoundingClientRect();
        // Keep what was under the fingers there.
        const [x, y] = [pair.x - box.left - pair.view.x, pair.y - box.top - pair.view.y];
        const by = scale / pair.view.scale;
        show(scale, now.x - box.left - x * by, now.y - box.top - y * by);
      } else {
        const steps = Math.trunc((now.y - pair.y - scrolled) / 20);
        if (steps) wheel(steps);
        scrolled += steps * 20;
      }
    }
  });

  const up = (event) => {
    if (!fingers.delete(event.pointerId)) return;
    if (first && held === null && event.type === 'pointerup') {
      button(0, true);
      button(0, false);
    }
    release();
    if (fingers.size < 2) pair = null;
  };
  canvas.addEventListener('pointerup', up);
  canvas.addEventListener('pointercancel', up);

  // Phone keyboards report text rather than keys. The field always holds a few
  // characters, so that deleting shows up too, and each change is typed out.
  const field = $('typing'), KEEP = '        ';
  let before = KEEP;
  field.value = KEEP;
  const holders = [...document.querySelectorAll('[data-hold]')];
  function hold(key, down) {
    key.setAttribute('aria-pressed', down);
    press(KEYS[key.dataset.hold], down);
  }
  const letGo = () => {
    for (const key of holders) if (key.getAttribute('aria-pressed') === 'true') hold(key, false);
  };
  field.addEventListener('input', (event) => {
    const now = field.value;
    let same = 0;
    while (same < now.length && now[same] === before[same]) same++;
    for (let i = same; i < before.length; i++) {
      press(KEYS.Backspace, true);
      press(KEYS.Backspace, false);
    }
    type(now.slice(same));
    before = now;
    if (now.length > same) letGo();
    if (!event.isComposing && (now.length < 4 || now.length > 60 || now.endsWith('\n'))) {
      field.value = before = KEEP;
    }
  });
  field.addEventListener('blur', () => {
    letGo();
    field.value = before = KEEP;
    $('keybar').hidden = true;
    $('keys').setAttribute('aria-pressed', false);
    document.body.classList.remove('typing');
  });
  // Buttons must not take the focus, or the keyboard would close.
  for (const area of [$('keybar'), $('keys')]) {
    area.addEventListener('pointerdown', (event) => event.preventDefault());
    area.addEventListener('mousedown', (event) => event.preventDefault());
  }
  $('keys').addEventListener('click', () => {
    if (document.activeElement === field) return field.blur();
    $('keybar').hidden = false;
    $('keys').setAttribute('aria-pressed', true);
    document.body.classList.add('typing');
    field.focus({ preventScroll: true });
    field.setSelectionRange(field.value.length, field.value.length);
  });
  $('keybar').addEventListener('click', ({ target }) => {
    const { key, hold: holds } = target.dataset;
    if (holds) hold(target, target.getAttribute('aria-pressed') !== 'true');
    if (key) {
      press(KEYS[key], true);
      press(KEYS[key], false);
      letGo();
    }
  });
  return zoomTo;
}
