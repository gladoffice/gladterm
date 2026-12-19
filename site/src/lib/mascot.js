const canvas = document.querySelector('.mascot canvas');
const demo = document.querySelector('#tour .screen');
const intro = canvas.closest('.intro');
const reduce = matchMedia('(prefers-reduced-motion: reduce)');
let visible = false;
let pointer = null;
let touchStart = null;
let release = 0;
let frame = 0;
let loading = false;
let createRobot;
let model;

function look() {
  frame = 0;
  if (!visible || reduce.matches) return;
  if (!pointer || demo.classList.contains('maximized')) return model?.aim(null);
  const { x, y } = pointer;
  const box = demo.getBoundingClientRect();
  if (
    y < intro.getBoundingClientRect().top ||
    y >= box.bottom ||
    (y >= box.top && (x < box.left || x >= box.right))
  )
    return model?.aim(null);

  if (!createRobot) {
    if (!loading) {
      loading = true;
      import('./robot.js').then(({ robot }) => {
        createRobot = robot;
        follow();
      });
    }
    return;
  }
  if (!model) {
    if (!canvas.getContext('webgl2', { alpha: true, antialias: true })) {
      createRobot = null;
      return;
    }
    model = createRobot(canvas, () => {
      if (pointer?.tap && !release) release = setTimeout(leave, 1200);
    });
    model.resize();
    if (!pointer.tap && canvas.matches(':hover')) model.smile();
  }
  const rect = canvas.getBoundingClientRect();
  model.aim({ x: (x - rect.left) / rect.width - 0.51, y: (y - rect.top) / rect.height - 0.395 });
}

function follow() {
  if (visible && !reduce.matches && !frame) frame = requestAnimationFrame(look);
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
    model?.stop();
  } else {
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
      event.isPrimary && visible && !reduce.matches ? { x: event.clientX, y: event.clientY } : null;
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
    if (event.pointerType === 'touch' || reduce.matches) return;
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
canvas.addEventListener('pointerenter', (event) => {
  if (visible && !reduce.matches && event.pointerType !== 'touch') model?.smile();
});
