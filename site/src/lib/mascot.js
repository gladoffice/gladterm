const canvas = document.querySelector('.mascot canvas');
const antenna = document.querySelector('.mascot .antenna');
const demo = document.querySelector('#tour .screen');
const intro = canvas.closest('.intro');
const reduce = matchMedia('(prefers-reduced-motion: reduce)');
let visible = false;
let sleeping = false;
let pointer = null;
let overFace = false;
let touchStart = null;
let release = 0;
let frame = 0;
let loading = false;
let createRobot;
let model;
let pendingSignal = false;
let badgeTimer;

export function setSleeping(value) {
  sleeping = value;
  canvas.parentElement.classList.toggle('sleeping', sleeping);
  clearTimeout(badgeTimer);
  clearTimeout(release);
  release = 0;
  antenna.classList.remove('signal');
  pointer = touchStart = null;
  pendingSignal = overFace = false;
  if (visible && !reduce.matches && model) {
    model.resize();
    model.setSleeping(sleeping);
  }
}

function badge() {
  clearTimeout(badgeTimer);
  antenna.classList.add('signal');
  badgeTimer = setTimeout(() => antenna.classList.remove('signal'), 1800);
}

antenna.querySelector('button').addEventListener('click', () => {
  if (reduce.matches || canvas.dataset.static) return badge();
  if (model) return model.signal();
  pendingSignal = true;
  follow();
});

function showBadgeOnly() {
  canvas.dataset.static = 'true';
  if (pendingSignal) badge();
  pendingSignal = false;
}

function rest() {
  overFace = false;
  model?.aim(null);
}

function look() {
  frame = 0;
  if (sleeping || !visible || reduce.matches) return;
  if (!pointer && !pendingSignal) return rest();
  if (demo.classList.contains('maximized')) return rest();
  const { x, y } = pointer ?? {};
  const box = demo.getBoundingClientRect();
  if (
    y < intro.getBoundingClientRect().top ||
    y >= box.bottom ||
    (y >= box.top && (x < box.left || x >= box.right))
  )
    return rest();

  if (canvas.dataset.static) return;
  if (!createRobot) {
    if (!loading) {
      // The renderer uses this context. Without one, do not download it.
      if (!canvas.getContext('webgl2', { alpha: true, antialias: true })) return showBadgeOnly();
      loading = true;
      import('./robot.js').then(({ robot }) => {
        createRobot = robot;
        follow();
      }, showBadgeOnly);
    }
    return;
  }
  if (!model) {
    model = createRobot(canvas, antenna, () => {
      if (pointer?.tap && !release) release = setTimeout(leave, 1200);
    });
    model.resize();
  }
  if (pendingSignal) {
    pendingSignal = false;
    model.signal();
  }
  if (!pointer) return;
  const rect = canvas.getBoundingClientRect();
  const u = (x - rect.left) / rect.width;
  const v = (y - rect.top) / rect.height;
  const inside = !pointer.tap && u >= 0 && u < 1 && v >= 0 && v < 1;
  if (inside && !overFace) model.smile();
  overFace = inside;
  model.aim({ x: u - 0.51, y: v - 0.395 });
}

function follow() {
  if (!sleeping && visible && !reduce.matches && !frame) frame = requestAnimationFrame(look);
}
function point(next) {
  clearTimeout(release);
  release = 0;
  pointer = next;
  follow();
}
function leave() {
  point(null);
}
function sync() {
  if (!visible || reduce.matches) {
    if (pointer?.tap) leave();
    overFace = pendingSignal = false;
    model?.stop();
  } else if (!sleeping || canvas.classList.contains('ready')) {
    model?.resize();
    if (pointer) follow();
  }
}
new IntersectionObserver(([entry]) => {
  visible = entry.isIntersecting;
  sync();
}).observe(canvas);
reduce.addEventListener('change', sync);
window.addEventListener('resize', sync);
window.addEventListener('scroll', () => (pointer?.tap ? leave() : follow()), { passive: true });
// Wait for lift-off so a swipe or pinch never starts the renderer.
const listen = { capture: true, passive: true };
window.addEventListener(
  'pointerdown',
  (event) => {
    if (event.pointerType !== 'touch') return;
    touchStart =
      event.isPrimary && visible && !reduce.matches && !sleeping ? { x: event.clientX, y: event.clientY } : null;
  },
  listen,
);
window.addEventListener(
  'pointerup',
  (event) => {
    if (event.pointerType !== 'touch' || !touchStart) return;
    const { clientX: x, clientY: y } = event;
    if (Math.hypot(x - touchStart.x, y - touchStart.y) < 10) point({ x, y, tap: true });
    touchStart = null;
  },
  listen,
);
window.addEventListener(
  'pointermove',
  (event) => {
    if (sleeping || event.pointerType === 'touch' || reduce.matches) return;
    point({ x: event.clientX, y: event.clientY });
  },
  listen,
);
document.documentElement.addEventListener('pointerleave', (event) => {
  if (event.pointerType !== 'touch') leave();
});
window.addEventListener('blur', leave);
window.addEventListener('pointercancel', () => {
  touchStart = null;
  leave();
});
