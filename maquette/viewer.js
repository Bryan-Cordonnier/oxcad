// Oxcad mock-up — 3D view (three.js r147, UMD build from a CDN).
//
// Mouse (close to SolidWorks): wheel = zoom at cursor, middle drag = rotate,
// Ctrl+middle or right drag = pan. Left drag started in empty space also
// rotates (laptops); started on the part it does nothing (selection button).
// Left click = select a face, Ctrl+click = add to selection, double click =
// edit the feature that made the face.
// Z is up, as in the part text (sketch plane XZ = front).
'use strict';

const Viewer = (() => {
  const COLORS = {
    bodies: [0x9fb0c4, 0xd6a95e, 0x8cc49a, 0xc79ad0],
    hover: 0xff9a2e,
    selected: 0x2f7dff,
    feature: 0x7fb8ff,
    ghost: 0x36c26b,
    edges: 0x14181d,
  };

  let ok = false;
  let container, canvas, renderer, scene, camera, root, triad, raycaster;
  let entries = []; // { mesh, edges, face, ghost }
  let hovered = null;
  let selected = new Set();
  let featureFaces = new Set();
  let showEdges = true;
  let dirty = true;
  let callbacks = {};
  let hasFitted = false;
  let lastBBox = null;
  const view = { target: null, dist: 180, az: -Math.PI / 4, el: 0.6155 };
  const FOV = 30;

  function init(el, cb) {
    container = el;
    callbacks = cb || {};
    if (typeof THREE === 'undefined') return false;
    try {
      renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
    } catch (e) {
      return false; // no WebGL: the app shows its "no 3D view" message
    }
    ok = true;
    renderer.setPixelRatio(window.devicePixelRatio || 1);
    canvas = renderer.domElement;
    canvas.className = 'view-canvas';
    container.appendChild(canvas);

    scene = new THREE.Scene();
    camera = new THREE.PerspectiveCamera(FOV, 1, 0.1, 10000);
    camera.up.set(0, 0, 1);
    scene.add(camera);
    scene.add(new THREE.AmbientLight(0xffffff, 0.32));
    scene.add(new THREE.HemisphereLight(0xffffff, 0x50586a, 0.38));
    const key = new THREE.DirectionalLight(0xffffff, 0.72);
    key.position.set(-3, 4, 2);
    key.target.position.set(0, 0, -10);
    camera.add(key);
    camera.add(key.target);
    const fill = new THREE.DirectionalLight(0xffffff, 0.22);
    fill.position.set(4, -2, 1);
    fill.target.position.set(0, 0, -10);
    camera.add(fill);
    camera.add(fill.target);

    root = new THREE.Group();
    scene.add(root);
    raycaster = new THREE.Raycaster();
    view.target = new THREE.Vector3(25, 0, 25);

    triad = document.createElement('canvas');
    triad.className = 'view-triad';
    triad.width = 84; triad.height = 84;
    container.appendChild(triad);

    bindMouse();
    new ResizeObserver(resize).observe(container);
    resize();
    updateCamera();
    loop();
    return true;
  }

  function resize() {
    if (!ok) return;
    const w = Math.max(10, container.clientWidth), h = Math.max(10, container.clientHeight);
    renderer.setSize(w, h, false);
    canvas.style.width = w + 'px';
    canvas.style.height = h + 'px';
    camera.aspect = w / h;
    camera.updateProjectionMatrix();
    dirty = true;
  }

  function updateCamera() {
    const ce = Math.cos(view.el), se = Math.sin(view.el);
    camera.position.set(
      view.target.x + view.dist * ce * Math.cos(view.az),
      view.target.y + view.dist * ce * Math.sin(view.az),
      view.target.z + view.dist * se);
    camera.up.set(0, 0, 1);
    camera.lookAt(view.target);
    camera.near = view.dist / 100;
    camera.far = view.dist * 100;
    camera.updateProjectionMatrix();
    camera.updateMatrixWorld();
    dirty = true;
  }

  // ---------------------------------------------------------------- meshes

  function v3(p) { return new THREE.Vector3(p[0], p[1], p[2]); }

  // Makes the triangle winding agree with the wanted normal (needed for
  // correct lighting with DoubleSide materials).
  function orient(geom, wanted) {
    const pos = geom.attributes.position;
    const idx = geom.index;
    if (!idx || idx.count < 3) return;
    const a = new THREE.Vector3().fromBufferAttribute(pos, idx.getX(0));
    const b = new THREE.Vector3().fromBufferAttribute(pos, idx.getX(1));
    const c = new THREE.Vector3().fromBufferAttribute(pos, idx.getX(2));
    const n = new THREE.Vector3().subVectors(b, a).cross(new THREE.Vector3().subVectors(c, a));
    if (n.dot(wanted) < 0) {
      const arr = idx.array;
      for (let i = 0; i < arr.length; i += 3) { const t = arr[i + 1]; arr[i + 1] = arr[i + 2]; arr[i + 2] = t; }
      idx.needsUpdate = true;
    }
  }

  function planeGeometry(face) {
    const shape = new THREE.Shape(face.outer.map(p => new THREE.Vector2(p[0], p[1])));
    for (const h of face.holes) shape.holes.push(new THREE.Path(h.map(p => new THREE.Vector2(p[0], p[1]))));
    const g = new THREE.ShapeGeometry(shape);
    const pos = g.attributes.position;
    const normal = v3(face.normal).normalize();
    for (let i = 0; i < pos.count; i++) {
      const p = face.to3(pos.getX(i), pos.getY(i));
      pos.setXYZ(i, p[0], p[1], p[2]);
    }
    const nrm = new Float32Array(pos.count * 3);
    for (let i = 0; i < pos.count; i++) { nrm[i * 3] = normal.x; nrm[i * 3 + 1] = normal.y; nrm[i * 3 + 2] = normal.z; }
    g.setAttribute('normal', new THREE.BufferAttribute(nrm, 3));
    if (!g.index) {
      const ids = []; for (let i = 0; i < pos.count; i++) ids.push(i);
      g.setIndex(ids);
    }
    orient(g, normal);
    return g;
  }

  function stripGeometry(face) {
    const pos = [], nrm = [], ids = [];
    face.rows.forEach((row, q) => {
      const n = face.normals[q];
      for (const p of row) { pos.push(p[0], p[1], p[2]); nrm.push(n[0], n[1], n[2]); }
    });
    for (let q = 0; q < face.rows.length - 1; q++) {
      const a = q * 2, b = q * 2 + 1, c = q * 2 + 2, d = q * 2 + 3;
      ids.push(a, c, b, b, c, d);
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
    g.setAttribute('normal', new THREE.Float32BufferAttribute(nrm, 3));
    g.setIndex(ids);
    orient(g, v3(face.normals[0]));
    return g;
  }

  function boreGeometry(face) {
    const g = new THREE.CylinderGeometry(face.radius, face.radius, face.length, 40, 1, true);
    const q = new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 1, 0), v3(face.axis).normalize());
    g.applyQuaternion(q);
    g.translate(face.center[0], face.center[1], face.center[2]);
    return g;
  }

  function clear() {
    for (const e of entries) {
      root.remove(e.mesh);
      e.mesh.geometry.dispose();
      e.mesh.material.dispose();
      if (e.edges) { root.remove(e.edges); e.edges.geometry.dispose(); e.edges.material.dispose(); }
    }
    entries = [];
  }

  // model: output of PartModel.build. ghostFeatures: names drawn as a preview.
  function setModel(model, opts) {
    if (!ok) return;
    const o = opts || {};
    clear();
    hovered = null;
    const ghostSet = new Set(o.ghostFeatures || []);
    for (const face of model.faces) {
      let geom;
      if (face.type === 'plane') geom = planeGeometry(face);
      else if (face.type === 'cyl') geom = stripGeometry(face);
      else geom = boreGeometry(face);
      const ghost = ghostSet.has(face.feature) || ghostSet.has(face.solid);
      const mat = new THREE.MeshStandardMaterial({
        color: COLORS.bodies[face.color % COLORS.bodies.length], metalness: 0.08, roughness: 0.6,
        side: THREE.DoubleSide, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1,
        transparent: ghost, opacity: ghost ? 0.45 : 1, depthWrite: !ghost,
      });
      const mesh = new THREE.Mesh(geom, mat);
      mesh.userData.face = face;
      root.add(mesh);
      let edges = null;
      if (face.type !== 'bore') {
        edges = new THREE.LineSegments(new THREE.EdgesGeometry(geom, 25),
          new THREE.LineBasicMaterial({ color: ghost ? COLORS.ghost : COLORS.edges }));
      } else {
        // only the two rims of a bore
        edges = new THREE.LineSegments(new THREE.EdgesGeometry(geom, 80), new THREE.LineBasicMaterial({ color: COLORS.edges }));
      }
      edges.visible = showEdges;
      root.add(edges);
      entries.push({ mesh, edges, face, ghost });
    }
    lastBBox = model.bbox;
    if ((!hasFitted || o.fit) && model.bbox) { fit(); hasFitted = true; }
    refreshColors();
  }

  function colorOf(e) {
    const name = e.face.name;
    if (e.ghost) return COLORS.ghost;
    if (selected.has(name)) return COLORS.selected;
    if (hovered === name) return COLORS.hover;
    if (featureFaces.has(name)) return COLORS.feature;
    return COLORS.bodies[e.face.color % COLORS.bodies.length];
  }

  function refreshColors() {
    for (const e of entries) e.mesh.material.color.setHex(colorOf(e));
    dirty = true;
  }

  function setSelection(names) { selected = new Set(names); refreshColors(); }
  function setFeatureFaces(names) { featureFaces = new Set(names); refreshColors(); }
  function setEdges(on) { showEdges = on; for (const e of entries) if (e.edges) e.edges.visible = on; dirty = true; }
  function getEdges() { return showEdges; }

  // ---------------------------------------------------------------- camera

  function fit() {
    if (!ok || !lastBBox) return;
    const { min, max } = lastBBox;
    const c = new THREE.Vector3((min[0] + max[0]) / 2, (min[1] + max[1]) / 2, (min[2] + max[2]) / 2);
    const r = Math.max(1, 0.5 * Math.hypot(max[0] - min[0], max[1] - min[1], max[2] - min[2]));
    const vf = THREE.MathUtils.degToRad(FOV) / 2;
    const hf = Math.atan(Math.tan(vf) * camera.aspect);
    view.target.copy(c);
    view.dist = (r / Math.sin(Math.min(vf, hf))) * 1.08;
    updateCamera();
  }

  const VIEWS = {
    iso: [-Math.PI / 4, 0.6155],
    front: [-Math.PI / 2, 0],
    top: [-Math.PI / 2, Math.PI / 2 - 0.0005],
    right: [0, 0],
  };
  function setView(name) {
    if (!ok || !VIEWS[name]) return;
    [view.az, view.el] = VIEWS[name];
    fit();
  }

  // Where some faces are on screen: middle of their bounding box, in pixels
  // from the top-left corner of the view. null if none of them is drawn.
  // Used to open the floating settings window next to what is edited.
  function screenPos(names) {
    if (!ok || !names || !names.length) return null;
    const wanted = new Set(names);
    const box = new THREE.Box3();
    let any = false;
    for (const e of entries) {
      if (!wanted.has(e.face.name)) continue;
      if (!e.mesh.geometry.boundingBox) e.mesh.geometry.computeBoundingBox();
      box.union(e.mesh.geometry.boundingBox.clone().applyMatrix4(e.mesh.matrixWorld));
      any = true;
    }
    if (!any) return null;
    const c = box.getCenter(new THREE.Vector3()).project(camera);
    if (c.z > 1) return null; // behind the camera
    return { x: (c.x + 1) / 2 * container.clientWidth, y: (1 - c.y) / 2 * container.clientHeight };
  }

  // ---------------------------------------------------------------- mouse

  function pick(clientX, clientY) {
    const rect = canvas.getBoundingClientRect();
    const ndc = new THREE.Vector2(((clientX - rect.left) / rect.width) * 2 - 1, -((clientY - rect.top) / rect.height) * 2 + 1);
    raycaster.setFromCamera(ndc, camera);
    const meshes = entries.filter(e => !e.ghost).map(e => e.mesh);
    const hit = raycaster.intersectObjects(meshes, false)[0];
    return hit ? { face: hit.object.userData.face, point: hit.point } : null;
  }

  function bindMouse() {
    let drag = null;
    canvas.addEventListener('contextmenu', e => e.preventDefault());
    canvas.addEventListener('mousedown', e => { if (e.button === 1) e.preventDefault(); }); // no auto-scroll
    canvas.addEventListener('pointerdown', e => {
      // left drag turns the view only when it starts in empty space;
      // on the part, the left button is for selecting
      const onPart = e.button === 0 && !!pick(e.clientX, e.clientY);
      drag = { x: e.clientX, y: e.clientY, lx: e.clientX, ly: e.clientY, button: e.button, moved: false, onPart };
      canvas.setPointerCapture(e.pointerId);
      if (e.button === 1) e.preventDefault();
    });
    canvas.addEventListener('pointermove', e => {
      if (drag) {
        const dx = e.clientX - drag.lx, dy = e.clientY - drag.ly;
        drag.lx = e.clientX; drag.ly = e.clientY;
        if (!drag.moved && Math.hypot(e.clientX - drag.x, e.clientY - drag.y) > 4) drag.moved = true;
        if (!drag.moved) return;
        if (drag.button === 0 && drag.onPart) return;
        const pan = drag.button === 2 || (drag.button === 1 && e.ctrlKey) || (drag.button === 0 && e.shiftKey);
        if (pan) {
          const scale = (2 * view.dist * Math.tan(THREE.MathUtils.degToRad(FOV) / 2)) / canvas.clientHeight;
          const right = new THREE.Vector3().setFromMatrixColumn(camera.matrixWorld, 0);
          const up = new THREE.Vector3().setFromMatrixColumn(camera.matrixWorld, 1);
          view.target.addScaledVector(right, -dx * scale).addScaledVector(up, dy * scale);
        } else {
          view.az -= dx * 0.008;
          view.el = Math.max(-Math.PI / 2 + 0.001, Math.min(Math.PI / 2 - 0.001, view.el + dy * 0.008));
        }
        updateCamera();
        canvas.classList.add('dragging');
        return;
      }
      const hit = pick(e.clientX, e.clientY);
      const name = hit ? hit.face.name : null;
      if (name !== hovered) { hovered = name; refreshColors(); }
      if (callbacks.onHover) callbacks.onHover(hit ? hit.face : null, e.clientX, e.clientY);
    });
    canvas.addEventListener('pointerup', e => {
      if (!drag) return;
      const wasClick = !drag.moved && drag.button === 0;
      drag = null;
      canvas.classList.remove('dragging');
      if (wasClick && callbacks.onPick) {
        const hit = pick(e.clientX, e.clientY);
        callbacks.onPick(hit ? hit.face : null, { add: e.ctrlKey || e.metaKey });
      }
    });
    canvas.addEventListener('pointerleave', () => {
      if (hovered) { hovered = null; refreshColors(); }
      if (callbacks.onHover) callbacks.onHover(null);
    });
    canvas.addEventListener('dblclick', e => {
      const hit = pick(e.clientX, e.clientY);
      if (hit && callbacks.onDoubleClick) callbacks.onDoubleClick(hit.face);
    });
    canvas.addEventListener('wheel', e => {
      e.preventDefault();
      const factor = Math.pow(1.0015, e.deltaY * (e.deltaMode === 1 ? 30 : 1));
      // zoom towards the point under the cursor
      const rect = canvas.getBoundingClientRect();
      const ndc = new THREE.Vector2(((e.clientX - rect.left) / rect.width) * 2 - 1, -((e.clientY - rect.top) / rect.height) * 2 + 1);
      raycaster.setFromCamera(ndc, camera);
      const dir = new THREE.Vector3().subVectors(view.target, camera.position).normalize();
      const plane = new THREE.Plane().setFromNormalAndCoplanarPoint(dir, view.target);
      const p = new THREE.Vector3();
      if (raycaster.ray.intersectPlane(plane, p)) view.target.lerp(p, 1 - factor);
      view.dist = Math.max(2, Math.min(5000, view.dist * factor));
      updateCamera();
    }, { passive: false });
  }

  // ---------------------------------------------------------------- render

  function drawTriad() {
    const ctx = triad.getContext('2d');
    const w = triad.width, h = triad.height, c = w / 2;
    ctx.clearRect(0, 0, w, h);
    const inv = camera.quaternion.clone().invert();
    const axes = [
      { v: new THREE.Vector3(1, 0, 0), color: '#e5484d', label: 'X' },
      { v: new THREE.Vector3(0, 1, 0), color: '#30a46c', label: 'Y' },
      { v: new THREE.Vector3(0, 0, 1), color: '#3e8ef7', label: 'Z' },
    ].map(a => ({ ...a, s: a.v.clone().applyQuaternion(inv) }));
    axes.sort((a, b) => a.s.z - b.s.z);
    ctx.lineWidth = 2.5;
    ctx.font = '600 11px system-ui, sans-serif';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    for (const a of axes) {
      const x = c + a.s.x * 26, y = c - a.s.y * 26;
      ctx.strokeStyle = a.color;
      ctx.beginPath(); ctx.moveTo(c, c); ctx.lineTo(x, y); ctx.stroke();
      ctx.fillStyle = a.color;
      ctx.fillText(a.label, c + a.s.x * 36, c - a.s.y * 36);
    }
  }

  function loop() {
    requestAnimationFrame(loop);
    if (!dirty) return;
    dirty = false;
    renderer.render(scene, camera);
    drawTriad();
  }

  return {
    init, setModel, setSelection, setFeatureFaces, setView, fit, setEdges, getEdges, screenPos,
    isReady: () => ok,
  };
})();
