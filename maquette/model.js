// Oxcad mock-up — evaluates a parsed part into geometry + build report.
//
// This is a stand-in for the real engine (cad-engine on OpenCascade).
// It only knows what the bracket needs: closed line sketches, extrusions,
// fillets on edges parallel to the extrusion (done exactly in 2D on the
// profile), holes placed in the frame of a side face (u from the middle of
// the segment, v across from the mid-plane), and body combines.
// Faces get the stable names of the study: base.side(c), base.start,
// inner_round.face, leg_holes.bore[1]...
// No THREE dependency: the viewer turns face descriptors into meshes.
'use strict';

const PartModel = (() => {
  // ISO 273 clearance (normal series), tap drill, heat-set insert (typical, to check per brand)
  const HOLE_TABLE = {
    'M2': { clearance: 2.4, tap: 1.6, heat_insert: 3.2 },
    'M2.5': { clearance: 2.9, tap: 2.05, heat_insert: 3.6 },
    'M3': { clearance: 3.4, tap: 2.5, heat_insert: 4.0 },
    'M4': { clearance: 4.5, tap: 3.3, heat_insert: 5.6 },
    'M5': { clearance: 5.5, tap: 4.2, heat_insert: 6.4 },
    'M6': { clearance: 6.6, tap: 5.0, heat_insert: 8.0 },
    'M8': { clearance: 9.0, tap: 6.8, heat_insert: 10.0 },
  };
  const MATERIALS = { PLA: 1.24, PETG: 1.27, ABS: 1.04, ASA: 1.07, PA12: 1.01 };
  const MIN_WALL = 1.2;

  const PLANES = {
    XY: { U: [1, 0, 0], V: [0, 1, 0], N: [0, 0, 1] },
    XZ: { U: [1, 0, 0], V: [0, 0, 1], N: [0, -1, 0] },
    YZ: { U: [0, 1, 0], V: [0, 0, 1], N: [1, 0, 0] },
  };

  // --- small vector helpers (2D arrays [x, y], 3D arrays [x, y, z])
  const sub = (a, b) => [a[0] - b[0], a[1] - b[1]];
  const add = (a, b) => [a[0] + b[0], a[1] + b[1]];
  const mul = (a, k) => [a[0] * k, a[1] * k];
  const dot = (a, b) => a[0] * b[0] + a[1] * b[1];
  const len = a => Math.hypot(a[0], a[1]);
  const norm = a => { const l = len(a) || 1; return [a[0] / l, a[1] / l]; };
  const dist = (a, b) => len(sub(a, b));

  function shoelace(pts) {
    let s = 0;
    for (let i = 0; i < pts.length; i++) {
      const a = pts[i], b = pts[(i + 1) % pts.length];
      s += a[0] * b[1] - b[0] * a[1];
    }
    return s / 2;
  }

  function circlePts(c, r, n) {
    const out = [];
    for (let k = 0; k < n; k++) {
      const a = (k / n) * Math.PI * 2;
      out.push([c[0] + r * Math.cos(a), c[1] + r * Math.sin(a)]);
    }
    return out;
  }

  class BuildError extends Error {
    constructor(code, args, line) { super(code); this.code = code; this.args = args || {}; this.line = line; }
  }

  // English messages: what the AI reads (the UI translates from the code).
  const MESSAGES = {
    E0101: () => 'expected `part "Name" {` as the first block',
    E0102: a => `unknown block \`${a.word}\``,
    E0103: a => `cannot read this line: \`${a.text}\``,
    E0104: () => 'unexpected `}`',
    E0105: () => 'missing `}` at end of file',
    E0106: a => `two features are named \`${a.name}\``,
    E0107: a => `field \`${a.field}\` written twice`,
    E0201: a => `invalid expression \`${a.expr}\``,
    E0202: a => `unknown parameter \`${a.name}\``,
    E0203: () => 'division by zero',
    E0204: a => `expected a point (x, y), got \`${a.expr}\``,
    E0301: a => `missing field \`${a.field}\``,
    E0302: a => `\`${a.ref}\` does not exist (or is defined later)`,
    E0303: a => `unknown value \`${a.value}\` for \`${a.field}\``,
    E0401: a => `plane \`${a.plane}\` is not supported in this mock-up`,
    E0402: () => 'profile is not closed (last segment must be `close`)',
    E0403: () => 'profile has fewer than 3 segments',
    E0501: a => `cannot resolve edge reference \`${a.ref}\``,
    E0502: a => `faces side(${a.s1}) and side(${a.s2}) have no common edge`,
    E0507: a => `radius ${a.r} too large: max ${a.max} on this edge`,
    E0508: () => 'radius must be greater than 0',
    E0601: a => `unknown body \`${a.name}\``,
    E0701: a => `cannot resolve face \`${a.ref}\``,
    E0702: a => `hole ${a.index} at (${a.u}, ${a.v}) is outside face ${a.face}`,
    E0703: a => `unknown thread size \`${a.size}\``,
  };
  const HINTS = {
    E0507: a => `try radius: ${a.max}`,
    E0502: () => 'pick two segments that follow each other in the sketch',
    E0302: () => 'check the name, or move this feature after the one it uses',
    E0202: () => 'declare it in params { } first',
    E0702: () => 'u runs along the segment from its middle, v across the width (0 = mid-plane)',
  };
  const message = (code, args) => (MESSAGES[code] ? MESSAGES[code](args || {}) : code);
  const hint = (code, args) => (HINTS[code] ? HINTS[code](args || {}) : null);

  function build(doc, opts) {
    const t0 = (typeof performance !== 'undefined' ? performance.now() : 0);
    const res = {
      ok: true, errors: [], warnings: [], scope: {}, params: {}, features: [], info: {},
      bodies: [], faces: [], bbox: null, volume: 0, area: 0, density: 0,
      name: doc.name, fileName: (opts && opts.fileName) || 'part.part', revision: (opts && opts.revision) || 1,
      minWall: null, time: 0,
    };
    const addError = (line, code, args, feature) => {
      res.errors.push({ line, code, args: args || {}, feature: feature || null, text: message(code, args), hint: hint(code, args) });
    };
    for (const e of doc.errors) addError(e.line, e.code, e.args);
    if (doc.errors.length) { res.ok = false; return res; }

    const material = doc.props.material || 'PLA';
    res.material = material;
    res.density = MATERIALS[material] || 1.0;

    // params, in order
    for (const p of doc.params) {
      try {
        res.scope[p.name] = PartDoc.evalExpr(p.expr, res.scope);
        res.params[p.name] = res.scope[p.name];
      } catch (e) {
        addError(p.line, e.code || 'E0201', e.args, '@params');
      }
    }

    const sketches = {};
    const solids = {};
    const bodies = []; // { name, solids: [] , alias }
    const bodyByName = name => bodies.find(b => b.name === name);

    const evalField = (f, key, def) => {
      if (!(key in f.fields)) {
        if (def !== undefined) return def;
        throw new BuildError('E0301', { field: key }, f.start);
      }
      try { return PartDoc.evalExpr(f.fields[key], res.scope); }
      catch (e) { throw new BuildError(e.code || 'E0201', e.args, f.fieldLines[key]); }
    };
    const rawField = (f, key, def) => {
      if (key in f.fields) return f.fields[key].trim();
      if (def !== undefined) return def;
      throw new BuildError('E0301', { field: key }, f.start);
    };

    const handlers = {
      sketch(f, info) {
        const plane = rawField(f, 'plane', 'XY');
        if (!PLANES[plane]) throw new BuildError('E0401', { plane }, f.fieldLines.plane);
        const pts = [];
        try {
          pts.push(PartDoc.evalPoint(f.startPoint || '(0, 0)', res.scope));
          for (const sg of f.segments) if (!sg.close) pts.push(PartDoc.evalPoint(sg.to, res.scope));
        } catch (e) { throw new BuildError(e.code || 'E0201', e.args, f.start); }
        if (f.segments.length < 3) throw new BuildError('E0403', {}, f.start);
        if (!f.segments[f.segments.length - 1].close) throw new BuildError('E0402', {}, f.segments[f.segments.length - 1].line);
        sketches[f.name] = { name: f.name, plane, pts, segNames: f.segments.map(s => s.name), segComments: f.segments.map(s => s.comment) };
        info.summary = `closed, ${f.segments.length} segments, fully defined`;
        info.data = { plane, segments: f.segments.length };
      },

      extrude(f, info) {
        const profile = rawField(f, 'profile');
        const sk = sketches[profile];
        if (!sk) throw new BuildError('E0302', { ref: profile }, f.fieldLines.profile);
        const d = evalField(f, 'distance');
        const direction = rawField(f, 'direction', 'one_side');
        if (!['one_side', 'symmetric', 'two_sides'].includes(direction)) throw new BuildError('E0303', { field: 'direction', value: direction }, f.fieldLines.direction);
        const [n0, n1] = direction === 'one_side' ? [0, d] : [-d / 2, d / 2];
        const bodySpec = rawField(f, 'body', 'auto');
        let bodyName;
        let m;
        if ((m = /^new(?:\s+"([^"]*)")?$/.exec(bodySpec))) {
          bodyName = m[1] || f.name;
          if (bodyByName(bodyName)) bodyName = f.name;
          bodies.push({ name: bodyName, solids: [] });
        } else if (bodySpec === 'auto') {
          // mock-up: assume contact with the first body (the real engine checks it)
          if (!bodies.length) bodies.push({ name: 'main', solids: [] });
          bodyName = bodies[0].name;
        } else {
          if (!bodyByName(bodySpec)) throw new BuildError('E0601', { name: bodySpec }, f.fieldLines.body);
          bodyName = bodySpec;
        }
        const solid = { name: f.name, sketch: sk, n0, n1, distance: d, direction, fillets: {}, holes: [], body: bodyName, line: f.start };
        solids[f.name] = solid;
        bodyByName(bodyName).solids.push(solid);
        info.data = { distance: d, direction, body: bodyName };
        info.solid = solid;
      },

      fillet(f, info) {
        const ref = rawField(f, 'edges');
        const r = evalField(f, 'radius');
        if (r <= 0) throw new BuildError('E0508', {}, f.fieldLines.radius);
        const m = /^edge_between\(\s*(\w+)\.side\((\w+)\)\s*,\s*(\w+)\.side\((\w+)\)\s*\)$/.exec(ref);
        if (!m || m[1] !== m[3]) throw new BuildError('E0501', { ref }, f.fieldLines.edges);
        const solid = solids[m[1]];
        if (!solid) throw new BuildError('E0302', { ref: m[1] }, f.fieldLines.edges);
        const segs = solid.sketch.segNames;
        const i = segs.indexOf(m[2]), j = segs.indexOf(m[4]);
        if (i < 0) throw new BuildError('E0302', { ref: `${m[1]}.side(${m[2]})` }, f.fieldLines.edges);
        if (j < 0) throw new BuildError('E0302', { ref: `${m[1]}.side(${m[4]})` }, f.fieldLines.edges);
        const n = segs.length;
        let vertex = -1;
        if (j === (i + 1) % n) vertex = j;
        else if (i === (j + 1) % n) vertex = i;
        if (vertex < 0) throw new BuildError('E0502', { s1: m[2], s2: m[4] }, f.fieldLines.edges);
        solid.fillets[vertex] = { r, feature: f.name, line: f.fieldLines.radius };
        info.summary = `1 edge, R${fmtNum(r)}`;
        info.data = { radius: r, edges: 1 };
      },

      chamfer(f, info) {
        const ref = rawField(f, 'edges');
        const d = evalField(f, 'distance');
        // count edges for "X.edges(start) + X.edges(end)"; not drawn in the mock-up (0.6 mm)
        let count = 0;
        for (const part of ref.split('+')) {
          const m = /^\s*(\w+)\.edges\((start|end)\)\s*$/.exec(part);
          if (!m || !solids[m[1]]) throw new BuildError('E0501', { ref: part.trim() }, f.fieldLines.edges);
          const s = solids[m[1]];
          count += s.sketch.pts.length + Object.keys(s.fillets).length;
        }
        info.summary = `${count} edges, ${fmtNum(d)}`;
        info.data = { distance: d, edges: count };
      },

      hole(f, info) {
        const ref = rawField(f, 'face');
        const m = /^(\w+)\.side\((\w+)\)$/.exec(ref);
        if (!m) throw new BuildError('E0701', { ref }, f.fieldLines.face);
        const solid = solids[m[1]];
        if (!solid) throw new BuildError('E0302', { ref: m[1] }, f.fieldLines.face);
        const seg = solid.sketch.segNames.indexOf(m[2]);
        if (seg < 0) throw new BuildError('E0302', { ref }, f.fieldLines.face);
        let pts;
        try { pts = PartDoc.evalPointList(rawField(f, 'at'), res.scope); }
        catch (e) { throw new BuildError(e.code || 'E0201', e.args, f.fieldLines.at); }
        const size = rawField(f, 'size', 'M3');
        const fit = rawField(f, 'fit', 'clearance');
        if (!HOLE_TABLE[size]) throw new BuildError('E0703', { size }, f.fieldLines.size);
        if (!['clearance', 'tap', 'heat_insert'].includes(fit)) throw new BuildError('E0303', { field: 'fit', value: fit }, f.fieldLines.fit);
        const forced = 'diameter' in f.fields ? evalField(f, 'diameter') : null;
        const d = forced || HOLE_TABLE[size][fit];
        const depthRaw = rawField(f, 'depth', 'through');
        const depth = depthRaw === 'through' || depthRaw === 'through_next' ? depthRaw : evalField(f, 'depth');
        pts.forEach((p, k) => solid.holes.push({ feature: f.name, seg, u: p[0], v: p[1], d, depth, index: k, line: f.fieldLines.at }));
        info.summary = `${pts.length} hole${pts.length > 1 ? 's' : ''}, d ${fmtNum(d)} ${typeof depth === 'string' ? 'through' : 'depth ' + fmtNum(depth)}`;
        info.data = { count: pts.length, d, size, fit, forced: !!forced, through: typeof depth === 'string', depth };
      },

      combine(f, info) {
        const op = rawField(f, 'op', 'union');
        if (!['union', 'subtract', 'intersect'].includes(op)) throw new BuildError('E0303', { field: 'op', value: op }, f.fieldLines.op);
        const target = rawField(f, 'target');
        const tb = bodyByName(target);
        if (!tb) throw new BuildError('E0601', { name: target }, f.fieldLines.target);
        const toolsRaw = rawField(f, 'tools');
        const inner = toolsRaw.replace(/^\[/, '').replace(/\]$/, '');
        const tools = inner.split(',').map(s => s.trim()).filter(Boolean);
        for (const name of tools) {
          const b = bodyByName(name);
          if (!b || b === tb) throw new BuildError('E0601', { name }, f.fieldLines.tools);
          bodies.splice(bodies.indexOf(b), 1);
          if (op === 'union') {
            for (const s of b.solids) { s.body = tb.name; tb.solids.push(s); }
          } else {
            // subtract / intersect are not drawn in this mock-up: the tool body is consumed
            for (const s of b.solids) s.consumed = op;
            res.warnings.push({ code: 'W0901', line: f.start, feature: f.name, args: { op }, text: `${op} is not drawn in this mock-up` });
            info.status = 'warn';
          }
        }
        info.summary = `${op}: ${tools.join(', ')} -> ${target}`;
        info.data = { op, target, tools };
      },
    };

    for (const f of doc.features) {
      const info = { name: f.name, kind: f.kind, status: 'ok', summary: '', line: f.start, data: {} };
      res.info[f.name] = info;
      res.features.push(info);
      const h = handlers[f.kind];
      if (!h) {
        info.status = 'warn';
        info.summary = 'not simulated in this mock-up';
        res.warnings.push({ code: 'W0902', line: f.start, feature: f.name, args: { kind: f.kind }, text: `${f.kind} is not simulated in this mock-up` });
        continue;
      }
      try { h(f, info); }
      catch (e) {
        info.status = 'error';
        if (e instanceof BuildError) addError(e.line ?? f.start, e.code, e.args, f.name);
        else addError(f.start, 'E0201', { expr: String(e && e.message) }, f.name);
      }
    }

    // ---- geometry of every solid (fillets and holes applied)
    for (const solid of Object.values(solids)) {
      try { solidGeometry(solid, res); }
      catch (e) {
        if (e instanceof BuildError) {
          const feat = e.args.feature || solid.name;
          addError(e.line ?? solid.line, e.code, e.args, feat);
          if (res.info[feat]) res.info[feat].status = 'error';
        } else throw e;
      }
    }

    if (res.minWall && res.minWall.value < MIN_WALL) {
      res.warnings.push({ code: 'W0801', line: null, feature: null, args: { value: fmtNum(res.minWall.value, 1), min: MIN_WALL },
        text: `wall ${fmtNum(res.minWall.value, 1)} mm is thinner than ${MIN_WALL} mm (${res.minWall.what})` });
    }

    // ---- extrude summaries (volume per feature) and bodies
    for (const solid of Object.values(solids)) {
      const info = res.info[solid.name];
      if (info && solid.volume != null && info.status !== 'error') {
        info.summary = `+${fmtNum(solid.volume / 1000, 2)} cm3`;
        info.data.volume = solid.volume;
      }
    }
    res.bodies = bodies.map((b, k) => {
      const vol = b.solids.filter(s => !s.consumed).reduce((acc, s) => acc + (s.volume || 0), 0);
      return { name: b.name, volume: vol, mass: vol / 1000 * res.density, color: k, solids: b.solids.map(s => s.name) };
    });
    res.volume = res.bodies.reduce((a, b) => a + b.volume, 0);
    for (const face of res.faces) {
      const b = res.bodies.find(x => x.solids.includes(face.solid));
      face.body = b ? b.name : null;
      face.color = b ? b.color : 0;
    }
    res.faces = res.faces.filter(fc => !fc.consumed);

    // A later solid that sits on an earlier one (the gusset on the bracket)
    // has faces lying on the same plane, facing each other: they are inside
    // the merged volume. Drop the later one so the view does not flicker.
    // (Mock-up shortcut: the real engine gets this from the boolean union.)
    const order = Object.keys(solids);
    const planes = res.faces.filter(fc => fc.type === 'plane');
    const d3 = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    res.faces = res.faces.filter(fc => fc.type !== 'plane' || !planes.some(g =>
      order.indexOf(g.solid) < order.indexOf(fc.solid) &&
      d3(fc.normal, g.normal) < -0.9999 &&
      Math.abs(d3([fc.point[0] - g.point[0], fc.point[1] - g.point[1], fc.point[2] - g.point[2]], g.normal)) < 1e-6));
    // area of the outer skin only (after both filters above)
    for (const face of res.faces) res.area += face.area;

    // bbox
    if (res.faces.length) {
      const min = [Infinity, Infinity, Infinity], max = [-Infinity, -Infinity, -Infinity];
      for (const fc of res.faces) for (const p of fc.samples) for (let k = 0; k < 3; k++) {
        if (p[k] < min[k]) min[k] = p[k];
        if (p[k] > max[k]) max[k] = p[k];
      }
      res.bbox = { min, max, size: [max[0] - min[0], max[1] - min[1], max[2] - min[2]] };
    }

    res.ok = res.errors.length === 0;
    res.time = (typeof performance !== 'undefined' ? performance.now() : 0) - t0;
    return res;
  }

  // Builds faces of one extruded solid. Fillets are exact here because the
  // filleted edges are parallel to the extrusion: a 2D fillet of the profile.
  function solidGeometry(solid, res) {
    const sk = solid.sketch;
    const P = sk.pts;
    const n = P.length;
    const plane = PLANES[sk.plane];
    const map = (p, h) => [0, 1, 2].map(k => plane.U[k] * p[0] + plane.V[k] * p[1] + plane.N[k] * h);
    const mapDir = d => [0, 1, 2].map(k => plane.U[k] * d[0] + plane.V[k] * d[1]);
    const ccw = shoelace(P) > 0;

    const D = [], L = [], N2 = [];
    for (let i = 0; i < n; i++) {
      const a = P[i], b = P[(i + 1) % n];
      L[i] = dist(a, b);
      D[i] = norm(sub(b, a));
      N2[i] = ccw ? [D[i][1], -D[i][0]] : [-D[i][1], D[i][0]]; // outward normal
    }

    // fillet arcs at vertices
    const startTrim = new Array(n).fill(0), endTrim = new Array(n).fill(0);
    const arcs = {};
    for (const key of Object.keys(solid.fillets)) {
      const k = Number(key);
      const { r, feature, line } = solid.fillets[k];
      const prev = (k - 1 + n) % n;
      const a = mul(D[prev], -1), b = D[k];
      const phi = Math.acos(Math.max(-1, Math.min(1, dot(a, b))));
      if (phi > Math.PI - 1e-6 || phi < 1e-6) throw new BuildError('E0502', { s1: sk.segNames[prev], s2: sk.segNames[k], feature }, line);
      const half = phi / 2;
      const d = r / Math.tan(half);
      const center = add(P[k], mul(norm(add(a, b)), r / Math.sin(half)));
      arcs[k] = { r, d, center, T1: add(P[k], mul(a, d)), T2: add(P[k], mul(b, d)), feature, line, half };
      startTrim[k] = d;
      endTrim[prev] = d;
    }
    for (const key of Object.keys(arcs)) {
      const k = Number(key);
      const prev = (k - 1 + n) % n;
      const arc = arcs[k];
      const availPrev = L[prev] - startTrim[prev];
      const availNext = L[k] - endTrim[k];
      if (arc.d > availPrev + 1e-6 || arc.d > availNext + 1e-6) {
        const dmax = Math.min(availPrev, availNext);
        const max = Math.floor(dmax * Math.tan(arc.half) * 10) / 10;
        throw new BuildError('E0507', { r: fmtNum(arc.r), max: fmtNum(max), feature: arc.feature }, arc.line);
      }
    }

    function arcPoints(arc) {
      const a1 = Math.atan2(arc.T1[1] - arc.center[1], arc.T1[0] - arc.center[0]);
      const a2 = Math.atan2(arc.T2[1] - arc.center[1], arc.T2[0] - arc.center[0]);
      let sweep = a2 - a1;
      while (sweep > Math.PI) sweep -= 2 * Math.PI;
      while (sweep <= -Math.PI) sweep += 2 * Math.PI;
      const steps = Math.max(6, Math.ceil(Math.abs(sweep) / (Math.PI / 40)));
      const out = [];
      for (let s = 0; s <= steps; s++) {
        const t = a1 + sweep * (s / steps);
        out.push([arc.center[0] + arc.r * Math.cos(t), arc.center[1] + arc.r * Math.sin(t)]);
      }
      return out;
    }

    // outline of the profile (for start / end faces and the area)
    const outline = [];
    const arcPts = {};
    for (let k = 0; k < n; k++) {
      if (arcs[k]) { arcPts[k] = arcPoints(arcs[k]); outline.push(...arcPts[k]); }
      else outline.push(P[k]);
    }
    const profileArea = Math.abs(shoelace(outline));
    const width = solid.n1 - solid.n0;
    const nMid = (solid.n0 + solid.n1) / 2;
    const faces = [];

    // side faces (planar), with hole circles
    const sideHoles = Array.from({ length: n }, () => []);
    const bores = [];
    let minWall = null;
    const noteWall = (w, what) => { if (minWall === null || w < minWall.value) minWall = { value: w, what }; };

    for (const h of solid.holes) {
      const i = h.seg;
      const r = h.d / 2;
      const s0 = startTrim[i], s1 = L[i] - endTrim[i];
      // u is measured from the middle of the segment (stable when fillets change)
      const uAbs = L[i] / 2 + h.u;
      const c = [uAbs, nMid + h.v];
      if (c[0] - r < s0 - 1e-6 || c[0] + r > s1 + 1e-6 || c[1] - r < solid.n0 - 1e-6 || c[1] + r > solid.n1 + 1e-6) {
        throw new BuildError('E0702', { index: h.index + 1, u: fmtNum(h.u), v: fmtNum(h.v), face: `${solid.name}.side(${sk.segNames[i]})`, feature: h.feature }, h.line);
      }
      noteWall(Math.min(c[0] - r - s0, s1 - c[0] - r, c[1] - r - solid.n0, solid.n1 - c[1] - r), `${h.feature} to edge`);
      sideHoles[i].push({ c, r });
      // find the exit face for a through hole: antiparallel segment hit by the axis
      const Q = add(P[i], mul(D[i], uAbs));
      let best = null;
      for (let j = 0; j < n; j++) {
        if (j === i || dot(N2[i], N2[j]) > -0.999) continue;
        const t = -dot(sub(Q, P[j]), N2[j]);
        if (t <= 1e-6) continue;
        const H = add(Q, mul(N2[j], t));
        const sj = dot(sub(H, P[j]), D[j]);
        if (sj - r < startTrim[j] - 1e-6 || sj + r > L[j] - endTrim[j] + 1e-6) continue;
        if (!best || t < best.t) best = { j, t, sj };
      }
      let depth = typeof h.depth === 'number' ? h.depth : (best ? best.t : 0);
      if (best && typeof h.depth === 'string') sideHoles[best.j].push({ c: [best.sj, nMid + h.v], r });
      if (best && typeof h.depth === 'number' && h.depth >= best.t) { depth = best.t; sideHoles[best.j].push({ c: [best.sj, nMid + h.v], r }); }
      const inward = mul(N2[i], -1);
      const mid2 = add(Q, mul(inward, depth / 2));
      bores.push({
        name: `${h.feature}.bore[${h.index}]`, feature: h.feature, r, depth,
        center: map(mid2, nMid + h.v), axis: mapDir(inward),
      });
    }
    // wall between holes of the same face
    for (const list of sideHoles) {
      for (let a = 0; a < list.length; a++) for (let b = a + 1; b < list.length; b++) {
        noteWall(dist(list[a].c, list[b].c) - list[a].r - list[b].r, 'between holes');
      }
    }

    for (let i = 0; i < n; i++) {
      const s0 = startTrim[i], s1 = L[i] - endTrim[i];
      if (s1 - s0 < 1e-6) continue;
      const Pi = P[i], Di = D[i];
      const to3 = (s, h) => map(add(Pi, mul(Di, s)), h);
      const outer = [[s0, solid.n0], [s1, solid.n0], [s1, solid.n1], [s0, solid.n1]];
      const holes = sideHoles[i].map(hh => circlePts(hh.c, hh.r, 40));
      const area = (s1 - s0) * width - sideHoles[i].reduce((a, hh) => a + Math.PI * hh.r * hh.r, 0);
      faces.push({
        name: `${solid.name}.side(${sk.segNames[i]})`, feature: solid.name, solid: solid.name,
        type: 'plane', outer, holes, to3, normal: mapDir(N2[i]), area,
        point: to3(s0, solid.n0), segment: sk.segNames[i], segComment: sk.segComments[i],
        samples: outer.map(([s, h]) => to3(s, h)),
      });
    }

    // fillet faces (cylindrical strips)
    for (const key of Object.keys(arcs)) {
      const k = Number(key);
      const arc = arcs[k];
      const pts = arcPts[k];
      const rows = [], normals = [];
      for (let q = 0; q < pts.length; q++) {
        const prev = pts[Math.max(0, q - 1)], next = pts[Math.min(pts.length - 1, q + 1)];
        const tdir = norm(sub(next, prev));
        const nrm = ccw ? [tdir[1], -tdir[0]] : [-tdir[1], tdir[0]];
        rows.push([map(pts[q], solid.n0), map(pts[q], solid.n1)]);
        normals.push(mapDir(nrm));
      }
      let arcLen = 0;
      for (let q = 1; q < pts.length; q++) arcLen += dist(pts[q - 1], pts[q]);
      faces.push({
        name: `${arc.feature}.face`, feature: arc.feature, solid: solid.name,
        type: 'cyl', rows, normals, radius: arc.r, area: arcLen * width,
        axis: plane.N.slice(), center: map(arc.center, nMid),
        samples: rows.flat(),
      });
    }

    // start / end faces
    for (const [which, h, sign] of [['start', solid.n0, -1], ['end', solid.n1, 1]]) {
      const to3 = (a, b) => map([a, b], h);
      faces.push({
        name: `${solid.name}.${which}`, feature: solid.name, solid: solid.name,
        type: 'plane', outer: outline, holes: [], to3, normal: plane.N.map(v => v * sign), area: profileArea,
        point: to3(outline[0][0], outline[0][1]),
        samples: outline.map(([a, b]) => to3(a, b)),
      });
    }

    // bores (cylinders)
    for (const b of bores) {
      faces.push({
        name: b.name, feature: b.feature, solid: solid.name, type: 'bore',
        center: b.center, axis: b.axis, radius: b.r, length: b.depth, area: 2 * Math.PI * b.r * b.depth,
        samples: [b.center],
      });
    }

    for (const fc of faces) if (solid.consumed) fc.consumed = true;
    solid.volume = profileArea * width - bores.reduce((a, b) => a + Math.PI * b.r * b.r * b.depth, 0);
    solid.outlineEdges = outline.length;
    if (minWall && !solid.consumed && (res.minWall === null || minWall.value < res.minWall.value)) res.minWall = minWall;
    res.faces.push(...faces);
  }

  function fmtNum(v, digits) {
    const d = digits == null ? 2 : digits;
    const r = Math.round(v * Math.pow(10, d)) / Math.pow(10, d);
    return String(digits == null ? r : r.toFixed(d));
  }

  // Raw report, as the AI reads it (ETUDE-ARCHITECTURE.md §2.7). English, stable.
  function reportText(m) {
    const out = [];
    if (!m.ok) {
      out.push(`build failed — ${m.errors.length} error${m.errors.length > 1 ? 's' : ''} — ${m.name || '?'} (${m.fileName}, revision ${m.revision})`);
      for (const e of m.errors) {
        out.push(`error ${e.code} at ${m.fileName}:${e.line + 1}${e.feature && e.feature[0] !== '@' ? ` (${featureKindOf(m, e.feature)} ${e.feature})` : ''}`);
        out.push(`  ${e.text}`);
        if (e.hint) out.push(`  hint: ${e.hint}`);
      }
      return out.join('\n');
    }
    out.push(`build ok in ${(m.time / 1000).toFixed(3)} s — ${m.name} (${m.fileName}, revision ${m.revision})`);
    const bodyText = m.bodies.map(b => `[${b.name}] volume ${fmtNum(b.volume / 1000, 2)} cm3, mass ${fmtNum(b.mass, 1)} g`).join('; ');
    out.push(`bodies: ${m.bodies.length}  ${bodyText}${m.bodies.length ? ` (${m.material} ${m.density} g/cm3)` : ''}`);
    if (m.bbox) out.push(`bbox: ${m.bbox.size.map(v => v.toFixed(1)).join(' x ')} mm  (X x Y x Z)`);
    out.push('features:');
    const w = Math.max(12, ...m.features.map(f => f.name.length + 2));
    for (const f of m.features) out.push(`  ${f.name.padEnd(w)}${f.status.padEnd(6)}${f.summary}`);
    out.push('checks:');
    out.push(`  ${'watertight'.padEnd(w)}yes`);
    if (m.minWall) out.push(`  ${'min wall'.padEnd(w)}${m.minWall.value.toFixed(1)} mm (${m.minWall.what})   [>= ${MIN_WALL} ${m.minWall.value >= MIN_WALL ? 'ok' : 'TOO THIN'}]`);
    if (!m.warnings.length) out.push('warnings: none');
    else {
      out.push('warnings:');
      for (const wn of m.warnings) out.push(`  ${wn.code} ${wn.feature || ''}: ${wn.text}`);
    }
    return out.join('\n');
  }

  function featureKindOf(m, name) {
    const f = m.features.find(x => x.name === name);
    return f ? f.kind : 'feature';
  }

  return { build, reportText, message, hint, HOLE_TABLE, MATERIALS, MIN_WALL, fmtNum };
})();
