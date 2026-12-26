import {
  WebGLRenderer,
  Scene,
  OrthographicCamera,
  Group,
  Mesh,
  MeshStandardMaterial,
  DirectionalLight,
  HemisphereLight,
  SphereGeometry,
  CylinderGeometry,
  CapsuleGeometry,
  TubeGeometry,
  QuadraticBezierCurve3,
  Vector3,
  Shape,
  ExtrudeGeometry,
  MathUtils,
  PCFShadowMap,
} from 'three';
import { mergeGeometries, toCreasedNormals } from 'three/addons/utils/BufferGeometryUtils.js';
import { RoundedBoxGeometry } from 'three/addons/geometries/RoundedBoxGeometry.js';

export function robot(canvas, antenna, onTarget) {
  const renderer = new WebGLRenderer({ canvas, antialias: true, alpha: true });
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = PCFShadowMap;
  const scene = new Scene();
  const camera = new OrthographicCamera(-3.1, 3.1, 2.75, -2.75, 0.1, 40);
  camera.position.set(0, 0, 13);
  function light(color, intensity, x, y, z) {
    const lamp = new DirectionalLight(color, intensity);
    lamp.position.set(x, y, z);
    scene.add(lamp);
    return lamp;
  }
  scene.add(new HemisphereLight(0xfffbf7, 0xb7d7ff, 1.66));
  const key = light(0xfff5e9, 2.14, -4, 7, 5);
  key.castShadow = true;
  key.shadow.mapSize.set(512, 512);
  Object.assign(key.shadow.camera, { left: -3.2, right: 3.2, top: 3.2, bottom: -3.2 });
  key.shadow.camera.updateProjectionMatrix();
  key.shadow.normalBias = 0.018;
  key.shadow.bias = -0.0002;
  light(0xbdeeff, 2.4, 4, 4, -3);
  light(0xfafcff, 0.47, 1, 1, 4);
  const material = (color, roughness = 0.38, metalness = 0.06) =>
    new MeshStandardMaterial({ color, roughness, metalness });
  const blue = material(0x009de8, 0.24, 0.14),
    navy = material(0x102f59),
    trim = material(0x0053af, 0.34, 0.24);
  const white = material(0xf4f8ff, 0.32),
    edge = material(0xc0d4ed),
    ink = material(0x0b1c3e, 0.18);
  const lip = material(0xff354b, 0.28),
    lightblue = material(0x47cafa, 0.22),
    chrome = material(0x8cabc9, 0.28, 0.5);
  function group(parent, x, y, z) {
    const o = new Group();
    o.position.set(x, y, z);
    parent.add(o);
    return o;
  }
  function part(parent, geometry, mat, x, y, z) {
    const o = new Mesh(geometry, mat);
    parent.add(o);
    o.position.set(x, y, z);
    o.castShadow = o.receiveShadow = true;
    return o;
  }
  const box = (p, m, x, y, z, w, h, d, r) =>
    part(p, new RoundedBoxGeometry(w, h, d, 2, r), m, x, y, z);
  const ball = (p, m, x, y, z, r) => part(p, new SphereGeometry(r, 20, 12), m, x, y, z);
  function bar(p, m, a, b, r) {
    const mid = new Vector3().lerpVectors(a, b, 0.5);
    const line = part(p, new CapsuleGeometry(r, a.distanceTo(b), 5, 16), m, mid.x, mid.y, mid.z);
    line.quaternion.setFromUnitVectors(new Vector3(0, 1, 0), b.clone().sub(a).normalize());
    return line;
  }
  function plate(p, m, width, height, r, z, depth, bevel) {
    const a = width / 2 - bevel,
      b = height / 2 - bevel,
      t = r - bevel;
    const s = new Shape();
    s.moveTo(-a + t, -b);
    s.lineTo(a - t, -b);
    s.quadraticCurveTo(a, -b, a, -b + t);
    s.lineTo(a, b - t);
    s.quadraticCurveTo(a, b, a - t, b);
    s.lineTo(-a + t, b);
    s.quadraticCurveTo(-a, b, -a, b - t);
    s.lineTo(-a, -b + t);
    s.quadraticCurveTo(-a, -b, -a + t, -b);
    return part(
      p,
      toCreasedNormals(
        new ExtrudeGeometry(s, {
          depth,
          bevelThickness: bevel,
          bevelSize: bevel,
          bevelSegments: 5,
          curveSegments: 10,
        }),
        0.6,
      ),
      m,
      0,
      0,
      z,
    );
  }
  const head = group(scene, 0, 0, 0);
  const shell = group(head, 0, 0, 0);
  plate(shell, white, 3.33, 3.15, 0.66, -1.05, 1.36, 0.27);
  plate(shell, trim, 3.41, 3.23, 0.69, 0.34, 0.18, 0.09);
  plate(shell, blue, 3.47, 3.28, 0.72, 0.56, 0.27, 0.15);
  plate(shell, trim, 2.94, 2.75, 0.49, 0.93, 0.01, 0.042);
  plate(shell, white, 2.83, 2.64, 0.45, 0.95, 0.015, 0.045);
  const eyes = [];
  for (const side of [-1, 1]) {
    const eye = group(head, side * 0.67, 0.23, 1.017);
    // Both point inward, as in >_<.
    const corner = new Vector3(side * -0.23, 0, 0);
    for (const y of [-0.26, 0.26]) bar(eye, ink, new Vector3(side * 0.23, y, 0), corner, 0.115);
    eyes.push(eye);
    const ear = group(shell, side * 1.67, -0.05, -0.03);
    ear.rotation.z = (-side * Math.PI) / 2;
    for (const [color, r, d, y] of [
      [navy, 0.56, 0.18, 0],
      [edge, 0.525, 0.2, 0.14],
      [white, 0.5, 0.18, 0.24],
      [blue, 0.368, 0.07, 0.35],
      [trim, 0.265, 0.035, 0.39],
    ]) {
      part(ear, new CylinderGeometry(r, r, d, 36), color, 0, y, 0);
    }
    for (let i = 0; i < 3; i++)
      box(shell, navy, side * 1.65, -0.94, -0.53 + i * 0.16, 0.07, 0.29, 0.07, 0.032);
  }
  const mouth = group(head, 0, -0.24, 1.028);
  const smileLine = new QuadraticBezierCurve3(
    new Vector3(-0.5, 0, 0),
    new Vector3(0, -0.52, 0),
    new Vector3(0.5, 0, 0),
  );
  const mouthTube = part(mouth, new TubeGeometry(smileLine, 32, 0.137, 16), lip, 0, 0, 0).geometry;
  const mouthEnds = [0, 1].map(() => ball(mouth, lip, -0.5, 0, 0, 0.137));
  const spring = group(head, 1.14, 1.58, -0.45);
  const tip = new Vector3(0.32, 0.4, 0);
  const projected = new Vector3();
  bar(spring, chrome, new Vector3(), tip, 0.048);
  ball(shell, trim, 1.14, 1.58, -0.45, 0.14);
  ball(spring, lip, tip.x, tip.y, tip.z, 0.192);
  const body = group(scene, 0, 0, 0);
  const chest = group(body, 0.21, -2.28, -0.35);
  chest.rotation.y = -0.23;
  part(chest, new CylinderGeometry(0.54, 0.54, 0.8, 28), navy, 0, 0.98, 0);
  box(chest, white, 0, -0.12, 0, 2.25, 2.05, 1.58, 0.44);
  box(chest, navy, 0, 0.05, 0.79, 1.02, 0.58, 0.11, 0.08);
  const V = (x, y) => new Vector3(x, y, 0.865);
  bar(chest, lightblue, V(-0.31, 0.19), V(-0.16, 0.045), 0.039);
  bar(chest, lightblue, V(-0.16, 0.045), V(-0.31, -0.1), 0.039);
  bar(chest, white, V(0.01, -0.1), V(0.29, -0.1), 0.039);
  for (const side of [-1, 1]) {
    ball(chest, trim, 1.1 * side, 0.0, 0, 0.39);
    const hand = group(body, side * 1.69, -2.46, 1.24);
    bar(body, navy, new Vector3(1.18 * side, -2.29, -0.24), hand.position, 0.28);
    hand.rotation.z = side * -0.12;
    box(hand, blue, 0, 0.03, 0, 1.25, 0.78, 0.85, 0.38);
    for (let j = -1; j < 2; j++) {
      box(hand, white, j * 0.381, -0.045 + (j === 0 ? 0.08 : 0), 0.31, 0.375, 0.77, 0.62, 0.186);
    }
  }

  // The head and torso move independently. Batch rigid parts within each,
  // leaving the eyes and smile free to animate.
  for (const root of [shell, body]) {
    const batches = new Map();
    root.updateMatrixWorld();
    root.traverse((mesh) => {
      if (!mesh.isMesh) return;
      const geometry = mesh.geometry.index ? mesh.geometry.toNonIndexed() : mesh.geometry;
      if (!batches.has(mesh.material)) batches.set(mesh.material, []);
      batches.get(mesh.material).push(geometry.applyMatrix4(mesh.matrixWorld));
    });
    root.clear();
    for (const [material, parts] of batches) part(root, mergeGeometries(parts), material, 0, 0, 0);
  }
  head.position.set(0.06, 0.35, 0);
  const rest = new Vector3(0.075, -0.34, 0.13);
  const asleep = new Vector3(-0.49, -0.26, 0.13);
  const pose = rest.clone();
  const target = rest.clone();
  const release = rest.clone();
  let resized = true;
  let tracking = false;
  let returnStart = -1;
  let smileStart = -1;
  let signalStart = -1;
  let screen;
  let cursor;
  let sleepFace;

  function faceVisible(visible) {
    mouth.visible = visible;
    for (const eye of eyes) eye.visible = visible;
  }

  function sleepDisplay() {
    const display = group(head, 0, 0, 1.03);
    const glass = material(0x0644ba, 0.72);
    glass.emissive.setHex(0x002986);
    plate(display, glass, 2.82, 2.63, 0.43, 0, 0.02, 0.01);
    // Three rounded Z strokes in the same style as the chest prompt.
    for (const [x, y, size] of [[-0.64, -0.08, 1], [0.19, 0.02, 0.7], [0.83, 0.2, 0.52]]) {
      const z = group(display, x, y, 0.085);
      z.scale.setScalar(size);
      const points = [new Vector3(-0.33, 0.45), new Vector3(0.33, 0.45),
        new Vector3(-0.33, -0.45), new Vector3(0.33, -0.45)];
      for (let i = 1; i < points.length; i++) bar(z, white, points[i - 1], points[i], 0.088);
    }
    return display;
  }

  function setSleeping(sleeping) {
    if (sleeping && !sleepFace) sleepFace = sleepDisplay();
    if (sleepFace) sleepFace.visible = sleeping;
    faceVisible(!sleeping);
    if (screen) screen.visible = false;
    signalStart = -1;
    spring.rotation.z = 0;
    head.position.y = 0.35;
    tracking = false;
    release.copy(pose);
    target.copy(sleeping ? asleep : rest);
    returnStart = performance.now();
    smileStart = sleeping ? -1 : returnStart;
    update();
  }

  function signal() {
    if (!screen) {
      screen = group(head, 0, 0, 1.03);
      const glass = material(0x05162f, 0.8);
      const cyan = material(0x35ccff);
      cyan.emissive.setHex(0x1699ff);
      plate(screen, glass, 2.82, 2.63, 0.43, 0, 0.02, 0.01);
      const joint = new Vector3(-0.2, 0, 0.08);
      for (const sign of [-1, 1])
        bar(screen, cyan, new Vector3(-0.7, sign * 0.45, 0.08), joint, 0.086);
      cursor = bar(screen, white, new Vector3(0.08, -0.45, 0.08), new Vector3(0.67, -0.45, 0.08), 0.078);
    }
    signalStart = performance.now();
    update();
  }
  let previous = 0;
  let frame = 0;

  function aim(pointer) {
    if (pointer) {
      // Aim from eye level. Ease into the neck limits near the edges of the page.
      const yaw = 0.58 * Math.tanh(pointer.x * 2.25);
      const pitch = 0.38 * Math.tanh(pointer.y * 2.4);
      target.set(pitch, yaw, 0.035 - yaw * 0.12 - pitch * 0.16);
      returnStart = -1;
    } else if (tracking) {
      release.copy(pose);
      returnStart = performance.now();
      target.copy(rest);
    }
    tracking = Boolean(pointer);
    if (resized || returnStart >= 0 || !pose.equals(target)) update();
    else if (tracking) onTarget();
  }

  function draw(now) {
    frame = 0;
    const dt = previous ? Math.min((now - previous) / 1000, 0.1) : 1 / 60;
    previous = now;
    if (tracking) {
      pose.lerp(target, 1 - Math.exp(-18 * dt));
      if (pose.distanceToSquared(target) < 1e-6) pose.copy(target);
      else update();
    } else if (returnStart >= 0) {
      // Lean back gently to sleep. Spring back with a small overshoot on waking.
      const sleeping = sleepFace?.visible;
      const t = MathUtils.clamp((now - returnStart) / (sleeping ? 690 : 460), 0, 1);
      const progress = sleeping ? MathUtils.smootherstep(t, 0, 1) : 1 + (t - 1) ** 2 * (2.6 * t - 1);
      pose.lerpVectors(release, target, progress);
      if (t < 1) update();
      else {
        pose.copy(target);
        returnStart = -1;
      }
    }
    head.rotation.set(pose.x, pose.y, pose.z);
    if (signalStart >= 0) {
      const elapsed = Math.max(0, now - signalStart);
      const wave = Math.sin(elapsed / 64) * Math.exp(-elapsed / 315);
      spring.rotation.z = -0.88 * wave;
      head.rotation.z -= 0.13 * wave;
      head.position.y = 0.35 - 0.16 * wave;
      screen.visible = elapsed >= 130 && elapsed < 1410;
      cursor.visible = elapsed % 530 < 320;
      faceVisible(!screen.visible);
      if (elapsed < 1410) update();
      else {
        spring.rotation.z = 0;
        head.position.y = 0.35;
        signalStart = -1;
        smileStart = now;
      }
    }
    const time = smileStart < 0 ? 1 : MathUtils.clamp((now - smileStart) / 550, 0, 1);
    for (const eye of eyes) eye.scale.y = 1 - 0.94 * Math.sin(Math.PI * Math.min(time * 2.7, 1));
    // Draw the smile from left to right, in whole rings of the tube.
    const rings = Math.round(32 * (1 - (1 - time) ** 3));
    mouthTube.setDrawRange(0, rings * 16 * 6);
    smileLine.getPoint(rings / 32, mouthEnds[1].position);
    renderer.render(scene, camera);
    // Keep the focusable target on the moving tip without a second hit-test render.
    projected.copy(tip).applyMatrix4(spring.matrixWorld).project(camera);
    antenna.style.transform = `translate(${(projected.x + 1) * 50}%, ${(1 - projected.y) * 50}%)`;
    if (resized) canvas.classList.add('ready');
    resized = false;
    if (time < 1) update();
    else smileStart = -1;
    if (!frame) {
      previous = 0;
      if (tracking) onTarget();
    }
  }
  function update() {
    if (!frame) frame = requestAnimationFrame(draw);
  }
  function resize() {
    const scale = Math.min(window.devicePixelRatio, 2);
    const width = Math.round(canvas.clientWidth * scale);
    const height = Math.round(canvas.clientHeight * scale);
    if (width !== canvas.width || height !== canvas.height) {
      renderer.setSize(width, height, false);
      resized = true;
      update();
    }
  }
  function stop() {
    cancelAnimationFrame(frame);
    frame = previous = 0;
    tracking = false;
    returnStart = smileStart = signalStart = -1;
    antenna.style.removeProperty('transform');
    spring.rotation.z = 0;
    head.position.y = 0.35;
    if (screen) screen.visible = false;
    if (sleepFace) sleepFace.visible = false;
    faceVisible(true);
    pose.copy(rest);
    target.copy(rest);
    canvas.classList.remove('ready');
    resized = true;
  }
  function smile() {
    smileStart = performance.now();
    update();
  }
  return { aim, resize, stop, smile, signal, setSleeping };
}
