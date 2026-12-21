// Oxcad mock-up v3 — user interface logic.
//
// The part text stays the file format and the door for the AI, but it is
// never shown: every value, face, edge and feature is displayed in plain
// words ("Congé 1", "Rayon : 6 mm", "Face latérale 3 de Extrusion 1").
// Code and identifiers in English; every displayed string goes through t()
// (see i18n.js). After each edit the text is parsed again and the tree,
// panel, 3D view and status bar are derived from it.
//
// v3 layout: feature tree on the left (vertical, can be folded), 3D view in
// the middle, tool rail on the right (always visible). The settings panel
// (#panel) only exists while something is edited, and is moved into one of
// four hosts depending on the layout chosen in the Mock-up menu (S.layout):
// r1 band above the view, r2 band below, r3 in place of the tree, r4 floating.
'use strict';

// ------------------------------------------------------------------ data

const BRACKET_TEXT = `// bracket.part — L bracket, 2 x M5 holes per leg
part "Équerre" {
    units: mm
    material: PETG

    params {
        t = 4          // Épaisseur
        w = 30         // Largeur
        leg = 50       // Longueur des ailes
        inner_r = 6    // Rayon intérieur
    }

    // L profile drawn in the side plane (XZ), extruded along Y
    sketch profile {
        plane: XZ
        path {
            start (0, 0)
            line a to (leg, 0)        // underside of horizontal leg
            line b to (leg, t)        // end of horizontal leg
            line c to (t, t)          // top of horizontal leg
            line d to (t, leg)        // inner face of vertical leg
            line e to (0, leg)        // top end of vertical leg
            line f close              // back of vertical leg
        }
    }

    extrude base {
        profile: profile
        distance: w
        direction: symmetric
    }

    fillet inner_round {
        edges: edge_between(base.side(c), base.side(d))
        radius: inner_r
    }

    fillet outer_round {
        edges: edge_between(base.side(a), base.side(f))
        radius: inner_r + t
    }

    // Two holes per leg, in the face frame:
    // u along the segment from its middle, v across the width (0 = mid-plane)
    hole leg_holes {
        face: base.side(c)
        at: [(0, -8), (0, 8)]
        size: M5
        fit: clearance
        depth: through
    }

    hole wall_holes {
        face: base.side(d)
        at: [(0, -8), (0, 8)]
        size: M5
        fit: clearance
        depth: through
    }

    chamfer soft_edges {
        edges: base.edges(start) + base.edges(end)
        distance: 0.6
    }
}`;

function ribBlock(separate) {
  return [
    separate ? '// Gusset printed as its own body' : '// Gusset proposed by the agent: stiffens the corner',
    'sketch rib_profile {',
    '    plane: XZ',
    '    path {',
    '        start (t, t)',
    '        line a to (t + 22, t)        // along the horizontal leg',
    '        line b to (t, t + 22)        // slanted edge',
    '        line c close                 // along the vertical leg',
    '    }',
    '}',
    '',
    'extrude rib {',
    '    profile: rib_profile',
    '    distance: 4',
    '    direction: symmetric',
    separate ? '    body: new "Renfort"' : '    body: auto',
    '}',
  ];
}

const PROJECTS = [
  { id: 'bracket', name: 'Équerre de fixation', day: 0, time: '21:40', files: [{ name: 'Équerre', file: 'bracket.part', open: true }] },
  { id: 'enclosure', name: 'Boîtier électronique', day: 1, time: '18:05', files: [{ name: 'Boîte', file: 'box.part' }, { name: 'Couvercle', file: 'lid.part' }, { name: 'Boîtier complet', file: 'enclosure.assembly', assembly: true }] },
  { id: 'spool', name: 'Support de bobine', date: '2026-12-12', files: [{ name: 'Support de bobine', file: 'spool_holder.part' }] },
  { id: 'untitled', name: 'Sans titre', date: '2026-12-03', files: [{ name: 'Pièce1', file: 'piece1.part' }] },
];
const PROJECTS_DIR = '~/Oxcad/Projets';

// Fields of each feature kind, grouped like a SolidWorks dialog.
// `key` is the field name in the text (never displayed); the label is t('field.' + key).
const SCHEMAS = {
  sketch: [{ group: 'grp.placement', fields: [{ key: 'plane', type: 'plane', def: 'XY' }] }],
  extrude: [
    { group: 'grp.from', fields: [{ key: 'profile', type: 'sketchref' }] },
    { group: 'grp.direction', fields: [
      { key: 'distance', type: 'length', def: '10' },
      { key: 'direction', type: 'enum', options: ['one_side', 'symmetric', 'two_sides'], def: 'one_side', optional: true },
    ] },
    { group: 'grp.body', fields: [{ key: 'body', type: 'body', def: 'auto', optional: true }] },
  ],
  cut: [
    { group: 'grp.from', fields: [{ key: 'profile', type: 'sketchref' }] },
    { group: 'grp.depth', fields: [{ key: 'depth', type: 'depth', def: 'through' }] },
  ],
  revolve: [
    { group: 'grp.from', fields: [{ key: 'profile', type: 'sketchref' }] },
    { group: 'grp.axis', fields: [{ key: 'axis', type: 'enum', options: ['X', 'Y', 'Z'], def: 'Z' }, { key: 'angle', type: 'angle', def: '360' }] },
    { group: 'grp.body', fields: [{ key: 'body', type: 'body', def: 'auto', optional: true }] },
  ],
  fillet: [
    { group: 'grp.edges', fields: [{ key: 'edges', type: 'edges' }] },
    { group: 'grp.fillet', fields: [{ key: 'radius', type: 'length', def: '2' }] },
  ],
  chamfer: [
    { group: 'grp.edges', fields: [{ key: 'edges', type: 'edges' }] },
    { group: 'grp.chamfer', fields: [{ key: 'distance', type: 'length', def: '0.5' }] },
  ],
  hole: [
    { group: 'grp.position', fields: [{ key: 'face', type: 'face' }, { key: 'at', type: 'points', def: '[(0, 0)]' }] },
    { group: 'grp.holeType', fields: [
      { key: 'size', type: 'enum', options: ['M2', 'M2.5', 'M3', 'M4', 'M5', 'M6', 'M8'], def: 'M3' },
      { key: 'fit', type: 'enum', options: ['clearance', 'tap', 'heat_insert'], def: 'clearance' },
      { key: 'diameter', type: 'length', optional: true },
    ] },
    { group: 'grp.depth', fields: [{ key: 'depth', type: 'depth', def: 'through' }] },
  ],
  combine: [
    { group: 'grp.op', fields: [{ key: 'op', type: 'enum', options: ['union', 'subtract', 'intersect'], def: 'union' }] },
    { group: 'grp.bodies', fields: [{ key: 'target', type: 'bodyref' }, { key: 'tools', type: 'bodylist' }] },
  ],
  shell: [],
  pattern: [],
};

const TOOLBAR = {
  sketch: [
    { id: 'sketch', icon: 'sketch', act: 'mock' },
    { sep: true },
    { id: 'line', icon: 'line', act: 'mock' },
    { id: 'rect', icon: 'rect', act: 'mock' },
    { id: 'circle', icon: 'circle', act: 'mock' },
    { id: 'arc', icon: 'arc', act: 'mock' },
    { sep: true },
    { id: 'dim', icon: 'dim', act: 'mock' },
    { id: 'constraints', icon: 'constraint', act: 'mock' },
  ],
  features: [
    { id: 'extrude', icon: 'extrude', act: 'create' },
    { id: 'cut', icon: 'cut', act: 'create' },
    { id: 'revolve', icon: 'revolve', act: 'create' },
    { sep: true },
    { id: 'fillet', icon: 'fillet', act: 'create' },
    { id: 'chamfer', icon: 'chamfer', act: 'create' },
    { id: 'hole', icon: 'hole', act: 'create' },
    { sep: true },
    { id: 'shell', icon: 'shell', act: 'later' },
    { id: 'pattern', icon: 'pattern', act: 'later' },
  ],
  bodies: [
    { id: 'union', icon: 'union', act: 'combine' },
    { id: 'subtract', icon: 'subtract', act: 'combine' },
    { id: 'intersect', icon: 'intersect', act: 'combine' },
  ],
  evaluate: [
    { id: 'measure', icon: 'measure', act: 'measure' },
    { id: 'props', icon: 'mass', act: 'props' },
    { sep: true },
    { id: 'printability', icon: 'print', act: 'later' },
    { id: 'section', icon: 'section', act: 'later' },
  ],
  export: [
    { id: 'stl', icon: 'export', act: 'export' },
    { id: '3mf', icon: 'export', act: 'export' },
    { sep: true },
    { id: 'step', icon: 'export', act: 'later' },
  ],
};

const ICONS = {
  part: '<path d="M12 3 4 7.5v9L12 21l8-4.5v-9L12 3Z"/><path d="M4 7.5 12 12l8-4.5M12 12v9"/>',
  sketch: '<path d="M4 20h16"/><path d="M6 16 15.5 6.5a2.1 2.1 0 0 1 3 3L9 19H6v-3Z"/>',
  extrude: '<rect x="4" y="12" width="12" height="8" rx="1"/><path d="M10 9V3M7 6l3-3 3 3"/>',
  cut: '<rect x="4" y="11" width="16" height="9" rx="1"/><path d="M12 3v10M9 10l3 3 3-3"/>',
  revolve: '<path d="M12 3v18" stroke-dasharray="2 2.5"/><path d="M7 8a5 3.5 0 1 0 10 0"/><path d="m15 5 2 3-3 1"/>',
  fillet: '<path d="M5 20v-9a6 6 0 0 1 6-6h9"/>',
  chamfer: '<path d="M5 20v-9l6-6h9"/>',
  hole: '<circle cx="12" cy="12" r="5"/><path d="M12 3v4M12 17v4M3 12h4M17 12h4"/>',
  shell: '<rect x="4" y="5" width="16" height="15" rx="1"/><path d="M7 5v12h10V5"/>',
  pattern: '<rect x="4" y="4" width="6" height="6"/><rect x="14" y="4" width="6" height="6"/><rect x="4" y="14" width="6" height="6"/><rect x="14" y="14" width="6" height="6"/>',
  union: '<path d="M4 4h10v6h6v10H10v-6H4z"/>',
  subtract: '<path d="M4 4h10v6h-4v4H4z"/><path d="M14 10h6v10H10v-6" stroke-dasharray="2 2"/>',
  intersect: '<rect x="4" y="4" width="10" height="10" stroke-dasharray="2 2"/><rect x="10" y="10" width="10" height="10" stroke-dasharray="2 2"/><rect x="10" y="10" width="4" height="4" fill="currentColor"/>',
  measure: '<path d="M3 17 17 3l4 4L7 21z"/><path d="m7 13 2 2M10 10l2 2M13 7l2 2"/>',
  mass: '<path d="M6 9h12l2 11H4z"/><circle cx="12" cy="5.5" r="2.2"/>',
  print: '<path d="M4 20h16M7 16h10l-2-8H9z"/><path d="M12 4v4"/>',
  section: '<rect x="4" y="4" width="16" height="16"/><path d="m4 20 16-16"/>',
  export: '<path d="M12 15V3M8 7l4-4 4 4"/><path d="M5 13v7h14v-7"/>',
  params: '<path d="M17 4H7l6 8-6 8h10"/>',
  bodies: '<path d="m3 8 5-3 5 3v6l-5 3-5-3z"/><path d="m11 13 5-3 5 3v6l-5 3-5-3z"/>',
  body: '<path d="M12 3 4 7.5v9L12 21l8-4.5v-9L12 3Z"/>',
  origin: '<circle cx="12" cy="12" r="2"/><path d="M12 3v6M12 15v6M3 12h6M15 12h6"/>',
  line: '<path d="M5 19 19 5"/><circle cx="5" cy="19" r="1.5"/><circle cx="19" cy="5" r="1.5"/>',
  rect: '<rect x="4" y="6" width="16" height="12"/>',
  circle: '<circle cx="12" cy="12" r="8"/>',
  arc: '<path d="M4 18a8 8 0 0 1 16 0"/>',
  dim: '<path d="M4 8v8M20 8v8M4 12h16M7 9l-3 3 3 3M17 9l3 3-3 3"/>',
  constraint: '<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1"/><path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>',
  moon: '<path d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z"/>',
  agent: '<rect x="5" y="7" width="14" height="11" rx="3"/><path d="M12 3v4M9.5 12.5h.01M14.5 12.5h.01"/>',
  warn: '<path d="M12 3 2 20h20z"/><path d="M12 10v4M12 17h.01"/>',
  error: '<circle cx="12" cy="12" r="9"/><path d="m9 9 6 6M15 9l-6 6"/>',
  ok: '<path d="m5 12 5 5L20 7"/>',
  folder: '<path d="M3 6h6l2 2h10v11H3z"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  minus: '<path d="M5 12h14"/>',
  chevron: '<path d="m9 6 6 6-6 6"/>',
  close: '<path d="M6 6l12 12M18 6 6 18"/>',
  target: '<circle cx="12" cy="12" r="7"/><circle cx="12" cy="12" r="2"/>',
  link: '<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1"/><path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>',
  file: '<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/>',
  check: '<path d="m5 12 5 5L20 7"/>',
};

function icon(name, cls) {
  return `<svg class="ic ${cls || ''}" viewBox="0 0 24 24" aria-hidden="true">${ICONS[name] || ICONS.part}</svg>`;
}
const KIND_ICON = { sketch: 'sketch', extrude: 'extrude', cut: 'cut', revolve: 'revolve', fillet: 'fillet', chamfer: 'chamfer', hole: 'hole', combine: 'union', shell: 'shell', pattern: 'pattern' };
const COMBINE_BASE = { union: 'merge', subtract: 'carve', intersect: 'common' };

// ------------------------------------------------------------------ state

const S = {
  lang: 'fr',
  theme: 'dark',
  screen: 'home',
  projectName: '',
  fileName: 'bracket.part',
  text: '',          // the part text: file format, never displayed
  doc: null,
  model: null,
  lastGood: null,
  history: [],
  future: [],
  layout: 'r1',        // where the settings go while editing: r1 | r2 | r3 | r4 (see applyLayout)
  railIcons: false,    // tool rail: icons only (true) or icons with a short label
  treeCollapsed: false,
  editStart: null,     // text when the current edit was opened (✗ goes back to it)
  revertedAt: 0,       // time of the last ✗: a number typed just before is then dropped
  floatPos: null,      // floating window position (layout r4), in pixels in the centre area
  floatKey: null,      // what the floating window was placed for
  selectedFeature: null, // internal name, or @part / @params / @bodies / @body:<name>
  panelMode: 'none', // none | feature | create | measure | props ("none" = at rest, no settings shown)
  creating: null,
  choice: null,
  activeSel: null, // field key waiting for a click in the 3D view
  pendingEdge: [],
  selectedFaces: [],
  expanded: new Set(['@bodies']),
  renaming: null,
  renamingProject: false,
  openProject: null,
  agentConnected: true,
  proposal: null,
  viewerReady: false,
  viewerInit: false,
};

// ------------------------------------------------------------------ helpers

const $ = (sel, root) => (root || document).querySelector(sel);
const $$ = (sel, root) => Array.from((root || document).querySelectorAll(sel));
const esc = s => String(s == null ? '' : s).replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

function t(key, vars) {
  const table = I18N[S.lang] || I18N.fr;
  let s = table[key];
  if (s === undefined) s = I18N.fr[key];
  if (s === undefined) return key;
  if (vars) s = s.replace(/\{(\w+)\}/g, (m, k) => (vars[k] !== undefined ? vars[k] : m));
  return s;
}

function fmt(v, digits) {
  if (v === null || v === undefined || Number.isNaN(v)) return '—';
  return Number(v).toLocaleString(S.lang === 'fr' ? 'fr-FR' : 'en-GB', { maximumFractionDigits: digits == null ? 2 : digits, minimumFractionDigits: 0 });
}
function fmtFixed(v, digits) {
  return Number(v).toLocaleString(S.lang === 'fr' ? 'fr-FR' : 'en-GB', { maximumFractionDigits: digits, minimumFractionDigits: digits });
}
// Number shown inside an input: local decimal sign, no thousands separator.
function fmtIn(v) {
  return Number(v).toLocaleString(S.lang === 'fr' ? 'fr-FR' : 'en-GB', { maximumFractionDigits: 4, useGrouping: false });
}
// Number written back into the text: dot decimal, no float noise.
function numText(v) {
  return String(Math.round(Number(v) * 10000) / 10000);
}
// Number typed by the user: "6", "0,6", "-8". Returns null if not a number.
function parseUserNumber(s) {
  const v = String(s || '').replace(/\s/g, '').replace(',', '.');
  return PartDoc.isPlainNumber(v) ? parseFloat(v) : null;
}

function slug(name) {
  return name.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_|_$/g, '') || 'piece';
}

function featureByName(name) {
  return S.doc ? S.doc.features.find(f => f.name === name) : null;
}

function fieldSchema(kind, key) {
  for (const g of SCHEMAS[kind] || []) for (const f of g.fields) if (f.key === key) return f;
  return null;
}

function shownModel() {
  return S.model && S.model.ok ? S.model : S.lastGood;
}
function scope() {
  const m = S.model || S.lastGood;
  return m ? m.scope : {};
}
function evalNum(raw) {
  try { return PartDoc.evalExpr(raw, scope()); } catch (e) { return null; }
}

// ------------------------------------------------------------------ plain-word names
// Everything the user reads about the part goes through these functions:
// they turn internal names and references into words.

function kindLabel(kind, op) {
  if (kind === 'combine') return t('enum.op.' + (op || 'union'));
  return t('kind.' + kind);
}

// "Congé 1", "Trous 2", or the name the user chose (field `label`).
function displayName(f) {
  if (!f) return t('ref.missing');
  if (f.fields.label) return PartDoc.unquote(f.fields.label);
  return autoName(f.kind, S.doc.features.filter(x => x.kind === f.kind).indexOf(f) + 1, (f.fields.op || '').trim());
}
function autoName(kind, n, op) {
  return t(kind === 'combine' ? 'auto.combine.' + (op || 'union') : 'auto.' + kind, { n });
}
function featName(name) {
  return displayName(featureByName(name));
}

function bodyLabel(name) {
  if (name === 'main') return t('body.main');
  return name;
}

function paramByName(name) {
  return S.doc ? S.doc.params.find(p => p.name === name) : null;
}
function paramLabel(p) {
  if (!p) return t('ref.missing');
  return p.comment ? p.comment : t('param.unnamed', { n: S.doc.params.indexOf(p) + 1 });
}

// "inner_r + t" -> "Rayon intérieur + Épaisseur"
function humanExpr(raw) {
  const out = [];
  const re = /([A-Za-z_]\w*)|(\d+(?:\.\d+)?|\.\d+)|(\S)/g;
  let m;
  while ((m = re.exec(String(raw)))) {
    if (m[1]) {
      if (m[1] === 'mm') continue;
      const p = paramByName(m[1]);
      out.push(p ? paramLabel(p) : '?');
    } else if (m[2]) out.push(fmt(parseFloat(m[2]), 4));
    else out.push({ '*': '×', '/': '÷', '-': '−' }[m[3]] || m[3]);
  }
  return out.join(' ').replace(/\( /g, '(').replace(/ \)/g, ')');
}

function segmentIndex(solidName, seg) {
  const ex = featureByName(solidName);
  const sk = ex ? featureByName((ex.fields.profile || '').trim()) : null;
  return sk ? sk.segments.findIndex(s => s.name === seg) : -1;
}

// Face reference -> words. Works on references from the text and on
// face names of the model (they are the same stable names).
function refLabel(ref) {
  const r = String(ref || '').trim();
  let m;
  if ((m = /^(\w+)\.side\((\w+)\)$/.exec(r))) {
    const i = segmentIndex(m[1], m[2]);
    return i < 0 ? t('ref.missing') : t('face.side', { n: i + 1, feat: featName(m[1]) });
  }
  if ((m = /^(\w+)\.(start|end)$/.exec(r))) return t('face.' + m[2], { feat: featName(m[1]) });
  if ((m = /^(\w+)\.face$/.exec(r))) return t('face.round', { feat: featName(m[1]) });
  if ((m = /^(\w+)\.bore\[(\d+)\]$/.exec(r))) return t('face.bore', { n: Number(m[2]) + 1, feat: featName(m[1]) });
  if (featureByName(r)) return featName(r);
  return t('ref.missing');
}

function edgesLabel(raw) {
  const r = String(raw || '').trim();
  let m;
  if ((m = /^edge_between\(\s*(\w+)\.side\((\w+)\)\s*,\s*(\w+)\.side\((\w+)\)\s*\)$/.exec(r))) {
    if (m[1] === m[3]) {
      const a = segmentIndex(m[1], m[2]) + 1, b = segmentIndex(m[1], m[4]) + 1;
      if (a > 0 && b > 0) return t('edge.between', { a: Math.min(a, b), b: Math.max(a, b), feat: featName(m[1]) });
    }
    return t('edge.betweenFaces', { a: refLabel(m[1] + '.side(' + m[2] + ')'), b: refLabel(m[3] + '.side(' + m[4] + ')') });
  }
  const parts = r.split('+').map(s => /^\s*(\w+)\.edges\((start|end)\)\s*$/.exec(s));
  if (parts.length && parts.every(Boolean)) {
    const bySolid = {};
    for (const p of parts) (bySolid[p[1]] = bySolid[p[1]] || new Set()).add(p[2]);
    return Object.keys(bySolid).map(s => {
      const w = bySolid[s];
      return t(w.size === 2 ? 'edge.bothEnds' : 'edge.oneEnd.' + [...w][0], { feat: featName(s) });
    }).join(' ; ');
  }
  return t('ref.missing');
}

function planeLabel(p) {
  return t('plane.' + p) === 'plane.' + p ? p : t('plane.' + p);
}

function faceTypeLabel(f) {
  if (f.type === 'plane') return t('facetype.plane', { a: fmt(f.area, 0) });
  if (f.type === 'cyl') return t('facetype.round', { r: fmt(f.radius) });
  return t('facetype.bore', { d: fmt(f.radius * 2) });
}

function enumLabel(key, v) {
  const k = 'enum.' + key + '.' + v;
  const s = t(k);
  return s === k ? v : s;
}

// Error arguments turned into words before the message is translated.
function humanArgs(a) {
  const out = Object.assign({}, a);
  if (a.ref) out.ref = refLabel(a.ref);
  if (a.face) out.face = refLabel(a.face);
  if (a.field) out.field = t('field.' + a.field);
  if (a.name) out.name = bodyLabel(a.name);
  for (const k of ['r', 'max', 'u', 'v', 'value']) if (a[k] !== undefined && !isNaN(Number(a[k]))) out[k] = fmt(Number(a[k]));
  return out;
}
function errorText(e) {
  const key = 'err.' + e.code;
  const s = t(key, humanArgs(e.args || {}));
  return s === key ? t('err.generic') : s;
}
function hintText(e) {
  const key = 'hint.' + e.code;
  const s = t(key, humanArgs(e.args || {}));
  return s === key ? '' : s;
}

// ------------------------------------------------------------------ text & rebuild

function setText(next, opts) {
  const o = opts || {};
  if (next === S.text && !o.force) return;
  if (o.history !== false && S.text) {
    S.history.push(S.text);
    if (S.history.length > 300) S.history.shift();
    S.future = [];
  }
  S.text = next;
  S.choice = null;
  S.proposal = null; // a proposal is based on the text it was made for
  rebuild();
}

function apply(result) {
  if (!result || result.text === S.text) { renderPanel(); return; }
  setText(result.text);
}

function rebuild() {
  S.doc = PartDoc.parse(S.text);
  S.model = PartModel.build(S.doc, { fileName: S.fileName });
  if (S.model.ok) S.lastGood = S.model;
  if (S.selectedFeature && S.selectedFeature[0] !== '@' && !featureByName(S.selectedFeature)) {
    S.selectedFeature = null;
    if (S.panelMode === 'feature') S.panelMode = 'none';
  }
  const shown = shownModel();
  if (shown) {
    const names = new Set(shown.faces.map(f => f.name));
    S.selectedFaces = S.selectedFaces.filter(n => names.has(n));
  }
  renderAll();
}

function renderAll() {
  updateViewer();
  renderTopbar();
  renderTree();
  renderPanel();
  renderStatus();
  renderSelCard();
}

function updateViewer() {
  if (S.screen !== 'work') return;
  const banner = $('#view-banner');
  const empty = $('#view-empty');
  let shown = shownModel();
  let ghost = [];
  if (S.proposal) {
    const pm = PartModel.build(PartDoc.parse(S.proposal.text), { fileName: S.fileName });
    if (pm.ok) { shown = pm; ghost = S.proposal.features; }
  }
  if (S.viewerReady && shown) {
    Viewer.setModel(shown, { ghostFeatures: ghost });
    Viewer.setSelection(S.selectedFaces);
    Viewer.setFeatureFaces(featureFaceNames());
  }
  let bannerHtml = '';
  if (S.proposal) {
    bannerHtml = `${icon('agent', 'tiny')}<span>${esc(t('prop.banner', { title: S.proposal.title }))}</span>
      <button class="btn small primary" data-action="prop-accept">${esc(t('prop.accept'))}</button>
      <button class="btn small" data-action="prop-reject">${esc(t('prop.reject'))}</button>`;
  } else if (S.model && !S.model.ok) {
    bannerHtml = `${icon('error', 'err')}<span>${esc(t('view.stale'))}</span>
      <button class="btn small" data-action="undo">${esc(t('view.undo'))}</button>`;
  }
  banner.innerHTML = bannerHtml;
  banner.classList.toggle('hidden', !bannerHtml);
  banner.classList.toggle('is-error', !S.proposal && !!bannerHtml);
  const isEmpty = S.model && S.model.ok && S.model.faces.length === 0 && !S.proposal;
  empty.classList.toggle('hidden', !isEmpty);
  if (isEmpty) {
    empty.innerHTML = `<div class="empty-box">${icon('sketch', 'big')}<h3>${esc(t('view.emptyTitle'))}</h3><p>${esc(t('view.emptyText'))}</p>
      <button class="btn" data-action="mock-load-bracket">${esc(t('view.loadExample'))}</button></div>`;
  }
  $('#view-nogl').classList.toggle('hidden', S.viewerReady);
}

// Faces lit in light blue: the ones made by the selected feature.
function featureFaceNames() {
  const m = shownModel();
  if (!m || !S.selectedFeature) return [];
  const sel = S.selectedFeature;
  if (sel.startsWith('@body:')) {
    const b = sel.slice(6);
    return m.faces.filter(f => f.body === b).map(f => f.name);
  }
  const f = featureByName(sel);
  if (!f) return [];
  if (f.kind === 'sketch') {
    const users = S.doc.features.filter(x => ['extrude', 'cut', 'revolve'].includes(x.kind) && (x.fields.profile || '').trim() === f.name).map(x => x.name);
    return m.faces.filter(fc => users.includes(fc.solid) && fc.name.includes('.side(')).map(fc => fc.name);
  }
  if (f.kind === 'combine') {
    const tools = (f.fields.tools || '').replace(/[[\]]/g, '').split(',').map(s => s.trim());
    return m.faces.filter(fc => tools.includes(fc.body) || tools.includes(fc.solid)).map(fc => fc.name);
  }
  if (f.kind === 'chamfer') return [];
  return m.faces.filter(fc => fc.feature === sel).map(fc => fc.name);
}

// ------------------------------------------------------------------ history (and automatic save)

function undo() {
  if (!S.history.length) { toast(t('toast.nothingToUndo')); return; }
  S.future.push(S.text);
  setText(S.history.pop(), { history: false, force: true });
}
function redo() {
  if (!S.future.length) { toast(t('toast.nothingToRedo')); return; }
  S.history.push(S.text);
  setText(S.future.pop(), { history: false, force: true });
}

// ------------------------------------------------------------------ screens

function showScreen(name) {
  S.screen = name;
  $('#home').classList.toggle('hidden', name !== 'home');
  $('#work').classList.toggle('hidden', name !== 'work');
  if (name === 'work' && !S.viewerInit) {
    S.viewerInit = true;
    S.viewerReady = Viewer.init($('#viewport'), {
      onHover,
      onPick,
      onDoubleClick: face => selectFeature(face.feature),
    });
  }
  if (name === 'home') renderHome();
}

function openDocument(projectName, fileName, text) {
  S.projectName = projectName;
  S.fileName = fileName;
  S.text = '';
  S.history = [];
  S.future = [];
  S.lastGood = null;
  S.selectedFeature = null;
  S.selectedFaces = [];
  S.panelMode = 'none';
  S.creating = null;
  S.activeSel = null;
  S.proposal = null;
  showScreen('work');
  setText(text, { history: false });
  if (S.viewerReady) Viewer.setView('iso');
}

function openBracket() {
  openDocument('Équerre de fixation', 'bracket.part', BRACKET_TEXT);
}

function emptyPartText(partName, fileName) {
  return `// ${fileName}
part "${partName.replace(/"/g, "'")}" {
    units: mm
    material: PLA

    params {
    }
}`;
}

// ------------------------------------------------------------------ home

function fmtProjectDate(p) {
  if (p.day === 0) return t('date.today', { time: p.time });
  if (p.day === 1) return t('date.yesterday', { time: p.time });
  return new Date(p.date + 'T12:00:00').toLocaleDateString(S.lang === 'fr' ? 'fr-FR' : 'en-GB', { day: 'numeric', month: 'long', year: 'numeric' });
}

function renderHome() {
  $('#recent-list').innerHTML = PROJECTS.map(p => `
    <div class="recent ${S.openProject === p.id ? 'open' : ''}">
      <button class="recent-row" data-action="toggle-project" data-id="${p.id}">
        ${icon('folder')}
        <span class="recent-name">${esc(p.name)}</span>
        <span class="recent-count">${esc(t('home.partsCount', { n: p.files.length }))}</span>
        <span class="recent-date">${esc(fmtProjectDate(p))}</span>
        ${icon('chevron', 'chev')}
      </button>
      <div class="recent-files">
        ${p.files.map(f => `<button class="recent-file" data-action="open-file-item" data-id="${p.id}" data-file="${esc(f.file)}">
          ${icon(f.assembly ? 'bodies' : 'part')}<span>${esc(f.name)}</span>
          <span class="muted">${esc(f.assembly ? t('home.assembly') : t('home.part'))}</span></button>`).join('')}
      </div>
    </div>`).join('');
  $('#home-dir').textContent = PROJECTS_DIR;
}

function openNewPartDialog() {
  const existing = PROJECTS.map(p => `<option value="${esc(p.name)}">${esc(p.name)}</option>`).join('');
  openModal(`
    <h2>${esc(t('new.title'))}</h2>
    <label class="mfield"><span>${esc(t('new.partName'))}</span><input id="np-name" value="${esc(t('new.defaultPart'))}"></label>
    <div class="mgroup-title">${esc(t('new.where'))}</div>
    <label class="choice"><input type="radio" name="np-where" value="new" checked>
      <div><b>${esc(t('new.createProject'))}</b><input id="np-project" placeholder="${esc(t('new.projectPlaceholder'))}"></div></label>
    <label class="choice"><input type="radio" name="np-where" value="attach">
      <div><b>${esc(t('new.attach'))}</b><select id="np-existing">${existing}</select></div></label>
    <p class="muted small">${esc(t('new.projectExplain'))}</p>
    <div class="modal-actions">
      <button class="btn ghost" data-action="np-skip">${esc(t('new.skip'))}</button>
      <span class="spacer"></span>
      <button class="btn" data-action="modal-close">${esc(t('common.cancel'))}</button>
      <button class="btn primary" data-action="np-create">${esc(t('new.create'))}</button>
    </div>`, 'modal-new');
  setTimeout(() => { const i = $('#np-name'); if (i) { i.focus(); i.select(); } }, 30);
}

function createPart(skip) {
  const partName = ($('#np-name').value || t('new.defaultPart')).trim();
  let project;
  if (skip) {
    project = t('new.untitled');
    let k = 2;
    while (PROJECTS.some(p => p.name === project)) project = t('new.untitled') + ' ' + k++;
  } else {
    const where = ($$('input[name="np-where"]').find(r => r.checked) || {}).value;
    if (where === 'attach') project = $('#np-existing').value;
    else {
      project = ($('#np-project').value || '').trim();
      if (!project) { $('#np-project').classList.add('invalid'); $('#np-project').focus(); return; }
    }
  }
  closeModal();
  const fileName = slug(partName) + '.part';
  openDocument(project, fileName, emptyPartText(partName, fileName));
  toast(skip ? t('new.createdUntitled', { project }) : t('new.created', { part: partName, project }), 'ok');
}

// ------------------------------------------------------------------ top bar & status bar

function renderTopbar() {
  if (S.screen !== 'work') return;
  $('#crumbs').innerHTML = `
    ${S.renamingProject
      ? `<input id="project-rename" class="crumb-input" value="${esc(S.projectName)}">`
      : `<button class="crumb" data-action="rename-project" title="${esc(t('top.renameProject'))}">${icon('folder')}${esc(S.projectName)}</button>`}
    <span class="crumb-sep">›</span>
    <button class="crumb crumb-part" data-action="tree-select" data-id="@part">${icon('part')}<span>${esc(S.doc && S.doc.name ? S.doc.name : '')}</span></button>`;
  $('#btn-undo').disabled = !S.history.length;
  $('#btn-redo').disabled = !S.future.length;
  if (S.renamingProject) {
    const inp = $('#project-rename');
    inp.focus();
    inp.select();
  }
}

function renderStatus() {
  if (S.screen !== 'work') return;
  const m = S.model;
  let build = '';
  if (m && m.ok) {
    build = `<button class="sb-btn ok" data-action="open-props" title="${esc(t('status.rebuiltTip'))}">${icon('check', 'tiny')}${esc(t('status.rebuilt'))}${m.warnings.length ? ` <span class="sb-warn">· ${esc(t('status.warnings', { n: m.warnings.length }))}</span>` : ''}</button>`;
  } else if (m) {
    const e = m.errors[0];
    const where = e && e.feature && e.feature[0] !== '@' ? featName(e.feature) + ' : ' : '';
    build = `<button class="sb-btn err" data-action="goto-error">${icon('error', 'tiny')}${esc(where + errorText(e))}</button>`;
  }
  let sel = '';
  const shown = shownModel();
  if (S.selectedFaces.length === 1 && shown) {
    const f = shown.faces.find(x => x.name === S.selectedFaces[0]);
    if (f) sel = refLabel(f.name);
  } else if (S.selectedFaces.length > 1) sel = t('status.nSelected', { n: S.selectedFaces.length });
  $('#statusbar').innerHTML = `${build}
    ${sel ? `<span class="sb-sel">${esc(sel)}</span>` : ''}
    <span class="spacer"></span>
    <span class="sb-mouse">${esc(t('status.mouse'))}</span>
    <span>${esc((S.doc && S.doc.props.material) || '—')}</span>
    <span title="${esc(t('status.autosavedTip'))}">${esc(t('status.autosaved'))}</span>
    <span class="agent-ind ${S.agentConnected ? 'on' : 'off'}" title="${esc(t(S.agentConnected ? 'agent.onTip' : 'agent.offTip'))}"><span class="dot"></span>${esc(t(S.agentConnected ? 'agent.on' : 'agent.off'))}</span>`;
}

// ------------------------------------------------------------------ tool rail (right, always visible)

// Short label under the icon; the full name and the explanation are in the tooltip.
function toolShort(id) {
  const k = 'tool.' + id + '.short';
  const s = t(k);
  return s === k ? t('tool.' + id) : s;
}

// The tool whose settings are open, lit in the rail.
function activeTool() {
  if (S.panelMode === 'create' && S.creating) return S.creating.kind === 'combine' ? (S.creating.values.op || 'union') : S.creating.kind;
  if (S.panelMode === 'measure') return 'measure';
  if (S.panelMode === 'props') return 'props';
  return null;
}

function renderRail() {
  const act = activeTool();
  $('#tool-rail').innerHTML = Object.keys(TOOLBAR).map(k =>
    `<div class="rail-group"><div class="rail-title">${esc(t('tab.' + k))}</div><div class="rail-tools">` +
    TOOLBAR[k].filter(b => !b.sep).map(b => {
      const later = b.act === 'later';
      const fmtBtn = b.icon === 'export'; // STL / 3MF / STEP: same icon, the label tells them apart
      const tip = t('tool.' + b.id) + ' — ' + t('tool.' + b.id + '.tip') + (later ? ' (' + t('common.later') + ')' : '');
      return `<button class="tool ${later ? 'later' : ''} ${fmtBtn ? 'fmt' : ''} ${b.id === act ? 'active' : ''}" data-action="tool" data-tool="${b.id}" data-act="${b.act}" title="${esc(tip)}">
        ${icon(b.icon)}<span>${esc(toolShort(b.id))}</span></button>`;
    }).join('') + '</div></div>').join('');
}

function onTool(btn) {
  const id = btn.dataset.tool, act = btn.dataset.act;
  if (act === 'later') { toast(t('toast.later', { tool: t('tool.' + id) })); return; }
  if (act === 'mock') { toast(t('toast.notInMockup', { tool: t('tool.' + id) })); return; }
  // second click on Measure / Part properties: closes them
  if ((act === 'measure' || act === 'props') && activeTool() === id) { ACTIONS['panel-close'](); return; }
  if (act === 'create') startCreate(id);
  else if (act === 'combine') startCreate('combine', { op: id });
  else if (act === 'measure') { S.panelMode = 'measure'; S.creating = null; S.activeSel = null; renderPanel(); }
  else if (act === 'props') openProps();
  else if (act === 'export') openExport(id === 'stl' ? 'STL' : '3MF');
}

function openProps() {
  S.panelMode = 'props';
  S.creating = null;
  S.activeSel = null;
  renderPanel();
}

// ------------------------------------------------------------------ tree

function featureSummary(f) {
  const info = S.model && S.model.info[f.name];
  const d = (info && info.data) || {};
  switch (f.kind) {
    case 'sketch': return d.segments ? t('sum.sketch', { n: d.segments }) : '';
    case 'extrude': return d.distance != null ? `${fmt(d.distance)} mm` : '';
    case 'fillet': return d.radius != null ? `R ${fmt(d.radius)}` : '';
    case 'chamfer': return d.distance != null ? `${fmt(d.distance)} mm` : '';
    case 'hole': return d.count ? `${d.count} × ${d.size}` : '';
    default: return '';
  }
}

function renderTree() {
  if (S.screen !== 'work') return;
  const d = S.doc, m = S.model;
  const shown = shownModel();
  const bodies = shown ? shown.bodies : [];
  const sel = S.selectedFeature;
  const ownerOfSel = new Set();
  if (shown) for (const n of S.selectedFaces) { const fc = shown.faces.find(x => x.name === n); if (fc) ownerOfSel.add(fc.feature); }
  const row = (id, ic, label, sub, o) => {
    o = o || {};
    return `<div class="tree-row ${sel === id ? 'selected' : ''} ${o.cls || ''}" data-action="tree-select" data-id="${esc(id)}" ${o.ctx ? `data-ctx="${esc(id)}"` : ''} style="--lvl:${o.lvl || 0}" title="${esc(o.title || '')}">
      ${o.exp !== undefined ? `<span class="twisty ${o.exp ? 'open' : ''}" data-action="tree-toggle" data-id="${esc(id)}">${icon('chevron')}</span>` : '<span class="twisty none"></span>'}
      ${icon(ic)}${label}${sub ? `<span class="tree-sub">${esc(sub)}</span>` : ''}${o.status || ''}</div>`;
  };
  let html = '';
  html += row('@part', 'part', `<span class="tree-name">${esc(d && d.name ? d.name : '')}</span>`, (d && d.props.material) || '', { cls: 'root' });
  const bExp = S.expanded.has('@bodies');
  html += row('@bodies', 'bodies', `<span class="tree-label">${esc(t('tree.bodies', { n: bodies.length }))}</span>`, '', { exp: bExp, lvl: 1 });
  if (bExp) for (const b of bodies) {
    html += row('@body:' + b.name, 'body', `<span class="swatch c${b.color % 4}"></span><span class="tree-name">${esc(bodyLabel(b.name))}</span>`, '', { lvl: 2 });
  }
  html += row('@params', 'params', `<span class="tree-label">${esc(t('tree.params', { n: d ? d.params.length : 0 }))}</span>`, '', { lvl: 1 });
  html += `<div class="tree-row static" style="--lvl:1"><span class="twisty none"></span>${icon('origin')}<span class="tree-label muted">${esc(t('tree.origin'))}</span></div>`;
  html += '<div class="tree-sep"></div>';
  for (const f of (d ? d.features : [])) {
    const info = m && m.info[f.name];
    const err = m ? m.errors.find(e => e.feature === f.name) : null;
    let label;
    if (S.renaming === f.name) label = `<input class="tree-rename" id="tree-rename" value="${esc(displayName(f))}" data-old="${esc(f.name)}">`;
    else label = `<span class="tree-name">${esc(displayName(f))}</span>`;
    const status = info && info.status === 'error' ? icon('error', 'st-err') : info && info.status === 'warn' ? icon('warn', 'st-warn') : '';
    html += row(f.name, KIND_ICON[f.kind] || 'part', label, f.fields.label ? kindLabel(f.kind, (f.fields.op || '').trim()) : featureSummary(f), {
      lvl: 1, ctx: true, title: err ? errorText(err) : '', status,
      cls: (ownerOfSel.has(f.name) ? 'owner ' : '') + (info && info.status === 'error' ? 'has-error' : ''),
    });
  }
  html += `<div class="tree-end">${esc(t('tree.end'))}</div>`;
  if (d && d.errors.length) html = `<div class="tree-warn">${icon('error')}${esc(t('tree.unreadable'))}</div>` + html;
  $('#tree').innerHTML = html;
  const ren = $('#tree-rename');
  if (ren) { ren.focus(); ren.select(); }
}

// Opens the settings of a feature (or of @part / @params / @bodies);
// selectFeature(null) closes the settings: back to rest.
function selectFeature(name) {
  S.selectedFeature = name;
  S.panelMode = name ? 'feature' : 'none';
  S.editStart = name ? S.text : null;
  S.creating = null;
  S.choice = null;
  S.activeSel = null;
  S.pendingEdge = [];
  if (S.viewerReady) Viewer.setFeatureFaces(featureFaceNames());
  renderTree();
  renderPanel();
}

function startRename(name) {
  if (!featureByName(name)) return;
  S.renaming = name;
  renderTree();
}

// The displayed name is stored in the text as `label: "..."`; the internal
// name (used by references) never changes.
function commitRename(input) {
  const f = featureByName(input.dataset.old);
  const next = input.value.trim();
  S.renaming = null;
  if (!f || !next || next === displayName(f)) { renderTree(); return; }
  const auto = autoName(f.kind, S.doc.features.filter(x => x.kind === f.kind).indexOf(f) + 1, (f.fields.op || '').trim());
  if (next === auto) apply(PartDoc.removeField(S.text, f.name, 'label'));
  else apply(PartDoc.setField(S.text, f.name, 'label', PartDoc.quoteLabel(next)));
}

function deleteFeature(name) {
  const f = featureByName(name);
  if (!f) return;
  const label = displayName(f);
  const deps = PartDoc.dependents(S.doc, name);
  if (deps.length) {
    openModal(`<h2>${esc(t('del.refusedTitle', { name: label }))}</h2>
      <p>${esc(t('del.refused', { name: label }))}</p>
      <ul class="dep-list">${deps.map(dn => `<li>${esc(featName(dn))}</li>`).join('')}</ul>
      <p class="muted small">${esc(t('del.refusedHint'))}</p>
      <div class="modal-actions"><span class="spacer"></span><button class="btn primary" data-action="modal-close">${esc(t('common.ok'))}</button></div>`);
    return;
  }
  const res = PartDoc.removeFeature(S.text, name);
  if (S.selectedFeature === name) { S.selectedFeature = null; S.panelMode = 'none'; }
  setText(res.text);
  toast(t('del.done', { name: label }), 'ok');
}

function showContextMenu(id, x, y) {
  const menu = $('#ctx-menu');
  menu.innerHTML = `
    <button data-action="ctx-edit" data-id="${esc(id)}">${esc(t('ctx.edit'))}</button>
    <button data-action="ctx-rename" data-id="${esc(id)}">${esc(t('ctx.rename'))}<kbd>F2</kbd></button>
    <div class="menu-sep"></div>
    <button data-action="ctx-delete" data-id="${esc(id)}" class="danger">${esc(t('ctx.delete'))}<kbd>${esc(t('key.delete'))}</kbd></button>`;
  menu.style.left = x + 'px';
  menu.style.top = y + 'px';
  menu.classList.remove('hidden');
}

// ------------------------------------------------------------------ panel: field controls

// Small line under a number: where the value comes from, in words.
function valueSource(raw) {
  const v = String(raw || '').trim();
  if (!v || PartDoc.isPlainNumber(v)) return '';
  if (evalNum(v) === null) return `<div class="field-hint err">${esc(t('field.badValue'))}</div>`;
  const p = PartDoc.isIdentifier(v) ? paramByName(v) : null;
  if (p) return `<div class="field-hint link">${icon('link', 'tiny')}${esc(t('field.linked', { p: paramLabel(p) }))}</div>`;
  return `<div class="field-hint link">${icon('link', 'tiny')}${esc(t('field.computed', { expr: humanExpr(v) }))}</div>`;
}

function shownValue(raw) {
  if (raw == null || String(raw).trim() === '') return '';
  const n = evalNum(raw);
  return n === null ? '' : fmtIn(n);
}

function fieldControl(schema, raw, ctx) {
  const k = schema.key;
  const dk = `field:${k}`;
  const v = raw == null ? '' : String(raw).trim();
  const opt = (val, label, cur) => `<option value="${esc(val)}" ${val === cur ? 'selected' : ''}>${esc(label)}</option>`;
  const shown = shownModel();
  switch (schema.type) {
    case 'enum': {
      const cur = v || schema.def || '';
      let opts = schema.options.map(o => opt(o, enumLabel(k, o), cur)).join('');
      if (cur && !schema.options.includes(cur)) opts += opt(cur, t('field.other'), cur);
      return `<select data-key="${dk}">${opts}</select>`;
    }
    case 'plane': {
      const cur = v || schema.def;
      return `<select data-key="${dk}">${['XY', 'XZ', 'YZ'].map(p => opt(p, planeLabel(p), cur)).join('')}</select>`;
    }
    case 'sketchref': {
      const sketches = S.doc.features.filter(f => f.kind === 'sketch');
      return `<select data-key="${dk}">${v ? '' : opt('', '—', '')}${sketches.map(s => opt(s.name, displayName(s), v)).join('')}</select>`;
    }
    case 'body': {
      const cur = v || 'auto';
      const names = shown ? shown.bodies.map(b => b.name) : [];
      let opts = opt('auto', t('enum.body.auto'), cur);
      if (/^new/.test(cur)) opts += opt(cur, t('enum.body.newNamed', { name: PartDoc.unquote(cur.replace(/^new\s*/, '')) || ctx.label }), cur);
      for (const n of names) if (!cur.includes('"' + n + '"')) opts += opt(n, t('enum.body.existing', { name: bodyLabel(n) }), cur);
      opts += opt('__new', t('enum.body.new'), cur);
      return `<select data-key="${dk}">${opts}</select>`;
    }
    case 'bodyref': {
      const names = shown ? shown.bodies.map(b => b.name) : [];
      return `<select data-key="${dk}">${v ? '' : opt('', '—', '')}${names.map(n => opt(n, bodyLabel(n), v)).join('')}</select>`;
    }
    case 'bodylist': {
      const target = ctx.values.target ? ctx.values.target.trim() : '';
      const chosen = v.replace(/[[\]]/g, '').split(',').map(s => s.trim()).filter(Boolean);
      const names = (shown ? shown.bodies.map(b => b.name) : []).filter(n => n !== target);
      if (!names.length) return `<span class="muted small">${esc(t('bodies.noOther'))}</span>`;
      return `<div class="chk-list">${names.map(n => `<label class="chk"><input type="checkbox" data-key="tools:${esc(n)}" ${chosen.includes(n) ? 'checked' : ''}>${esc(bodyLabel(n))}</label>`).join('')}</div>`;
    }
    case 'depth': {
      const special = ['through', 'through_next'];
      const isSpecial = !v || special.includes(v);
      const cur = isSpecial ? (v || schema.def) : '__value';
      const sel = `<select data-key="depthmode:${k}">${special.map(s => opt(s, t('enum.depth.' + s), cur)).join('')}${opt('__value', t('enum.depth.value'), cur)}</select>`;
      return isSpecial ? sel : `${sel}<input data-key="${dk}" data-type="length" class="num short" value="${esc(shownValue(v))}"><span class="unit">mm</span>`;
    }
    case 'face':
    case 'edges': {
      const active = S.activeSel === k;
      const text = v ? (k === 'face' ? refLabel(v) : edgesLabel(v)) : t(k === 'face' ? 'sel.placeholderFace' : 'sel.placeholderEdges');
      return `<button class="selbox ${active ? 'active' : ''} ${v ? '' : 'empty'}" data-action="activate-sel" data-key="${k}" title="${esc(t('sel.pickInView'))}">
        ${icon('target')}<span>${esc(text)}</span></button>`;
    }
    case 'points': {
      let pts;
      try { pts = PartDoc.evalPointList(v || '[]', scope()); } catch (e) { pts = null; }
      if (!pts) return `<div class="field-hint err">${esc(t('field.badValue'))}</div><button class="btn small" data-action="pt-reset">${esc(t('points.reset'))}</button>`;
      return `<table class="pt-table"><thead><tr><th></th><th>${esc(t('points.along'))}</th><th>${esc(t('points.across'))}</th><th></th></tr></thead><tbody>
        ${pts.map((p, i) => `<tr><td class="muted">${i + 1}</td>
          <td><input class="num" data-key="pt:${i}:0" data-type="length" value="${esc(fmtIn(p[0]))}"></td>
          <td><input class="num" data-key="pt:${i}:1" data-type="length" value="${esc(fmtIn(p[1]))}"></td>
          <td><button class="icon-btn small-ic" data-action="pt-del" data-i="${i}" title="${esc(t('points.remove'))}">${icon('minus')}</button></td></tr>`).join('')}
        </tbody></table>
        <button class="btn small" data-action="pt-add">${icon('plus', 'tiny')}${esc(t('points.add'))}</button>`;
    }
    case 'length':
    case 'angle': {
      const val = S.choice && S.choice.key === k && ctx.mode === 'feature' ? fmtIn(S.choice.val) : shownValue(v);
      return `<input data-key="${dk}" data-type="length" class="num" value="${esc(val)}" placeholder="${esc(schema.optional ? t('field.auto') : '')}"><span class="unit">${schema.type === 'angle' ? '°' : 'mm'}</span>`;
    }
    default:
      return `<input data-key="${dk}" value="${esc(v)}">`;
  }
}

function fieldRow(schema, raw, ctx) {
  const k = schema.key;
  let extra = '';
  if (schema.type === 'length' || schema.type === 'angle') extra += valueSource(raw);
  if (schema.type === 'face' && S.activeSel === k) extra += `<div class="field-hint active">${esc(t('sel.hintFace'))}</div>`;
  if (schema.type === 'edges' && S.activeSel === k) {
    extra += `<div class="field-hint active">${esc(S.pendingEdge.length ? t('sel.hintEdges2', { face: refLabel(S.pendingEdge[0]) }) : t('sel.hintEdges'))}</div>`;
  }
  if (k === 'at') extra += `<div class="field-hint">${esc(t('points.hint'))}</div>`;
  if (ctx.mode === 'feature' && S.model) {
    const f = featureByName(ctx.name);
    const line = f ? f.fieldLines[k] : undefined;
    const err = line !== undefined ? S.model.errors.find(e => e.line === line) : null;
    if (err) extra += `<div class="field-hint err">${icon('error', 'tiny')}${esc(errorText(err))}${hintText(err) ? ' — ' + esc(hintText(err)) : ''}</div>`;
  }
  // a number typed over a value linked to a parameter or computed (study §2.8.3)
  if (S.choice && S.choice.key === k && ctx.mode === 'feature') {
    const c = S.choice;
    const p = PartDoc.isIdentifier(c.old) ? paramByName(c.old.trim()) : null;
    const label = t('field.' + k);
    if (p) {
      const users = PartDoc.paramUsers(S.doc, p.name).features.filter(n => n !== ctx.name).map(featName);
      extra += `<div class="choice-box">
        <p>${esc(t('choice.linked', { field: label, p: paramLabel(p) }))}${users.length ? ' ' + esc(t('choice.alsoUsed', { list: users.join(', ') })) : ''}</p>
        <div class="choice-actions">
          <button class="btn small primary" data-action="choice-param">${esc(t('choice.setParam', { p: paramLabel(p), v: fmt(c.val, 4) }))}</button>
          <button class="btn small" data-action="choice-fixed">${esc(t('choice.fixed', { v: fmt(c.val, 4) }))}</button>
          <button class="btn small ghost" data-action="choice-cancel">${esc(t('common.cancel'))}</button></div></div>`;
    } else {
      extra += `<div class="choice-box">
        <p>${esc(t('choice.expr', { field: label, expr: humanExpr(c.old) }))}</p>
        <div class="choice-actions">
          <button class="btn small primary" data-action="choice-fixed">${esc(t('choice.replace', { v: fmt(c.val, 4) }))}</button>
          <button class="btn small ghost" data-action="choice-cancel">${esc(t('common.cancel'))}</button></div></div>`;
    }
  }
  const wide = ['points', 'bodylist', 'face', 'edges'].includes(schema.type);
  return `<div class="field ${wide ? 'wide' : ''}">
    <label class="field-label">${esc(t('field.' + k))}</label>
    <div class="field-input">${fieldControl(schema, raw, ctx)}</div>${extra}</div>`;
}

function holeInfo(values) {
  const size = (values.size || 'M3').trim(), fit = (values.fit || 'clearance').trim();
  const row = PartModel.HOLE_TABLE[size];
  if (!row || row[fit] === undefined) return '';
  const forced = (values.diameter || '').trim();
  return `<div class="info-row">${icon('hole', 'tiny')}${esc(forced ? t('hole.forced', { d: shownValue(forced) }) : t('hole.table', { d: fmt(row[fit]), fit: enumLabel('fit', fit) }))}</div>`;
}

// ------------------------------------------------------------------ layout of the settings (v3)

const LAYOUTS = ['r1', 'r2', 'r3', 'r4'];
const HOSTS = { r1: '#host-top', r2: '#host-bottom', r3: '#host-left', r4: '#host-float' };

// "Editing" = some settings are open. At rest only the tree, the 3D view
// and the tool rail are visible.
function isEditing() {
  return S.panelMode !== 'none';
}

// Classes read by the CSS, and the panel moved into the host of the layout.
function applyLayout() {
  const work = $('#work');
  const editing = isEditing();
  work.dataset.layout = S.layout;
  work.classList.toggle('editing', editing);
  work.classList.toggle('tree-collapsed', S.treeCollapsed);
  work.classList.toggle('rail-icons', S.railIcons);
  $('#btn-tree').classList.toggle('active', !S.treeCollapsed);
  const host = $(HOSTS[S.layout] || HOSTS.r1);
  const panel = $('#panel');
  if (panel.parentNode !== host) host.appendChild(panel);
  if (!editing) S.floatKey = null;
}

function setLayout(id) {
  if (!LAYOUTS.includes(id)) return;
  S.layout = id;
  S.floatKey = null;
  try { localStorage.setItem('oxcad-mock-layout', id); } catch (e) { /* ignore */ }
  renderPanel();
  toast(t('layout.changed', { name: t('layout.' + id) }) + (isEditing() ? '' : ' ' + t('layout.openOne')));
}

function setRailIcons(on) {
  S.railIcons = on;
  try { localStorage.setItem('oxcad-mock-rail', on ? 'icons' : 'labels'); } catch (e) { /* ignore */ }
  applyLayout();
}

function toggleTree() {
  S.treeCollapsed = !S.treeCollapsed;
  try { localStorage.setItem('oxcad-mock-tree', S.treeCollapsed ? 'folded' : 'open'); } catch (e) { /* ignore */ }
  applyLayout();
}

// --- floating window (r4): opened next to what is edited, then movable

function editKey() {
  if (S.panelMode === 'create' && S.creating) return 'create:' + S.creating.name;
  return S.panelMode + ':' + (S.selectedFeature || '');
}

function floatTargetFaces() {
  if (S.panelMode === 'create' && S.creating) {
    const v = S.creating.values;
    if (v.face) return [v.face.trim()];
    const m = /^edge_between\(\s*(\w+\.side\(\w+\))\s*,\s*(\w+\.side\(\w+\))\s*\)$/.exec((v.edges || '').trim());
    if (m) return [m[1], m[2]];
    return S.selectedFaces;
  }
  if (S.panelMode === 'feature') {
    const own = featureFaceNames();
    if (own.length) return own;
  }
  return S.selectedFaces;
}

function placeFloat() {
  if (S.layout !== 'r4' || !isEditing()) return;
  const host = $('#host-float'), center = $('#center');
  const W = center.clientWidth || 1000, H = center.clientHeight || 700;
  const w = host.offsetWidth || 340, h = host.offsetHeight || 320;
  const key = editKey();
  if (key !== S.floatKey || !S.floatPos) {
    // a new edit: next to its faces (right of them if there is room, else left)
    S.floatKey = key;
    const p = S.viewerReady ? Viewer.screenPos(floatTargetFaces()) : null;
    let x = 16, y = 56;
    if (p) {
      x = p.x + 70 + w <= W - 8 ? p.x + 70 : p.x - 70 - w;
      y = p.y - h / 3;
    }
    S.floatPos = { x, y };
  }
  const x = Math.max(8, Math.min(S.floatPos.x, W - w - 8));
  const y = Math.max(8, Math.min(S.floatPos.y, H - h - 8));
  host.style.left = Math.round(x) + 'px';
  host.style.top = Math.round(y) + 'px';
}

// ------------------------------------------------------------------ panel: render

function renderPanel() {
  if (S.screen !== 'work') return;
  applyLayout();
  renderRail();
  const el = $('#panel');
  const active = document.activeElement;
  const focusKey = active && el.contains(active) && active.dataset ? active.dataset.key : null;
  let html;
  switch (S.panelMode) {
    case 'feature': html = panelForSelection(); break;
    case 'create': html = panelCreate(); break;
    case 'measure': html = panelMeasure(); break;
    case 'props': html = panelProps(); break;
    default: html = ''; // at rest: no settings
  }
  el.innerHTML = html;
  placeFloat();
  if (focusKey) {
    const inp = el.querySelector(`[data-key="${CSS.escape(focusKey)}"]`);
    if (inp) inp.focus();
  }
}

// Top of the panel: icon, title, then the ✓ ✗ buttons. In the horizontal
// bands (r1, r2) the CSS puts the ✓ ✗ at the far end of the band.
function panelHeader(ic, title, sub, chipHtml, okHtml) {
  return `<div class="panel-top"><div class="panel-head">${icon(ic, 'head-ic')}<div class="panel-title"><div class="panel-kind">${esc(title)}</div>
    ${sub ? `<div class="panel-sub">${esc(sub)}</div>` : ''}</div>${chipHtml || ''}</div>${okHtml || ''}</div>`;
}

// create: ✓ add / ✗ drop.  edit: ✓ done / ✗ undo the changes made since opening.
// close: only ✕ (pages that change nothing: Bodies, Measure, Part properties).
function okBar(kind) {
  if (kind === 'create') {
    return `<div class="panel-ok"><button class="icon-btn ok" data-action="create-ok" title="${esc(t('create.ok'))}">${icon('check')}</button>
      <button class="icon-btn cancel" data-action="create-cancel" title="${esc(t('create.cancel'))}">${icon('close')}</button></div>`;
  }
  if (kind === 'edit') {
    const changed = S.editStart !== null && S.editStart !== S.text;
    return `<div class="panel-ok"><button class="icon-btn ok" data-action="edit-done" title="${esc(t('edit.done'))}">${icon('check')}</button>
      <button class="icon-btn cancel" data-action="edit-revert" title="${esc(t(changed ? 'edit.revert' : 'edit.nothing'))}">${icon('close')}</button></div>`;
  }
  return `<div class="panel-ok"><button class="icon-btn" data-action="panel-close" title="${esc(t('common.close'))}">${icon('close')}</button></div>`;
}

// ------------------------------------------------------------------ panel: pages

function panelEmpty() {
  return `${panelHeader('part', t('panel.title'), '', '', okBar('close'))}
    <div class="panel-body empty">
      <p>${esc(t('panel.emptyText'))}</p>
      <ul class="tips">
        <li>${esc(t('panel.tip1'))}</li>
        <li>${esc(t('panel.tip2'))}</li>
        <li>${esc(t('panel.tip3'))}</li>
      </ul></div>`;
}

function panelForSelection() {
  const sel = S.selectedFeature;
  if (sel === '@params') return panelParams();
  if (sel === '@part') return panelPart();
  if (sel === '@bodies' || (sel && sel.startsWith('@body:'))) return panelBodies();
  const f = featureByName(sel);
  if (!f) return panelEmpty();
  const info = S.model && S.model.info[f.name];
  const chip = info && info.status === 'error' ? `<span class="chip err">${esc(t('chip.error'))}</span>` : info && info.status === 'warn' ? `<span class="chip warn">${esc(t('chip.warn'))}</span>` : '';
  let html = panelHeader(KIND_ICON[f.kind] || 'part', displayName(f), f.fields.label ? kindLabel(f.kind, (f.fields.op || '').trim()) : '', chip, okBar('edit'));
  html += `<div class="panel-actions">
    <button class="btn small" data-action="ctx-rename" data-id="${esc(f.name)}">${esc(t('ctx.rename'))}</button>
    <button class="btn small" data-action="ctx-delete" data-id="${esc(f.name)}">${esc(t('ctx.delete'))}</button>
    <span class="spacer"></span><span class="muted small" title="${esc(t('panel.liveTip'))}">${esc(t('panel.live'))}</span></div>`;
  html += '<div class="panel-body">';
  // errors that do not belong to one field
  const ferr = S.model ? S.model.errors.filter(e => e.feature === f.name && !Object.values(f.fieldLines).includes(e.line)) : [];
  for (const e of ferr) html += `<div class="err-box">${icon('error', 'tiny')}${esc(errorText(e))}${hintText(e) ? `<div>${esc(hintText(e))}</div>` : ''}</div>`;
  if (info && info.status === 'warn') html += `<div class="warn-box">${icon('warn', 'tiny')}${esc(t('panel.notSimulated'))}</div>`;
  const ctx = { mode: 'feature', name: f.name, label: displayName(f), values: f.fields };
  for (const g of SCHEMAS[f.kind] || []) {
    html += `<fieldset class="grp"><legend>${esc(t(g.group))}</legend>`;
    for (const fs of g.fields) html += fieldRow(fs, f.fields[fs.key], ctx);
    if (f.kind === 'hole' && g.group === 'grp.holeType') html += holeInfo(f.fields);
    html += '</fieldset>';
  }
  if (f.kind === 'sketch') {
    const d = (info && info.data) || {};
    html += `<div class="info-row">${icon('sketch', 'tiny')}${esc(t('sketch.info', { n: d.segments || f.segments.length }))}</div>
      <button class="btn small sketch-edit" data-action="tool" data-tool="sketch" data-act="mock">${esc(t('sketch.edit'))}</button>`;
  }
  return html + '</div>';
}

function panelParams() {
  const d = S.doc;
  let html = panelHeader('params', t('params.title'), '', '', okBar('edit'));
  html += `<div class="panel-body"><p class="muted small">${esc(t('params.explain'))}</p><div class="param-list">`;
  for (const p of d.params) {
    const users = PartDoc.paramUsers(d, p.name);
    const val = S.model && S.model.params[p.name] !== undefined ? S.model.params[p.name] : null;
    const err = S.model ? S.model.errors.find(e => e.line === p.line) : null;
    const usedBy = users.features.map(featName).concat(users.params.map(n => paramLabel(paramByName(n))));
    html += `<div class="param">
      <div class="param-row">
        <input class="param-name" data-key="pname:${esc(p.name)}" value="${esc(paramLabel(p))}" title="${esc(t('params.renameTip'))}">
        <span class="param-eq">=</span>
        <input class="num param-val" data-key="param:${esc(p.name)}" data-type="length" value="${esc(val === null ? '' : fmtIn(val))}"><span class="unit">mm</span>
      </div>
      ${!PartDoc.isPlainNumber(p.expr) && val !== null ? `<div class="field-hint link">${icon('link', 'tiny')}${esc(t('field.computed', { expr: humanExpr(p.expr) }))}</div>` : ''}
      ${err ? `<div class="field-hint err">${esc(errorText(err))}</div>` : ''}
      <div class="param-users muted small">${usedBy.length ? esc(t('params.usedBy', { list: usedBy.join(', ') })) : esc(t('params.unused'))}</div>
    </div>`;
  }
  if (!d.params.length) html += `<p class="muted">${esc(t('params.none'))}</p>`;
  html += `</div><button class="btn small" data-action="add-param">${icon('plus', 'tiny')}${esc(t('params.add'))}</button>`;
  return html + '</div>';
}

function panelPart() {
  const d = S.doc;
  const mat = (d.props.material || 'PLA').trim();
  const exp = (d.props.export_bodies || 'ask').trim();
  const opt = (v, cur, label) => `<option value="${esc(v)}" ${v === cur ? 'selected' : ''}>${esc(label)}</option>`;
  let html = panelHeader('part', t('part.title'), d.name || '', '', okBar('edit'));
  html += `<div class="panel-body"><fieldset class="grp"><legend>${esc(t('grp.part'))}</legend>
    <div class="field"><label class="field-label">${esc(t('part.name'))}</label><div class="field-input"><input data-key="partname" value="${esc(d.name || '')}"></div></div>
    <div class="field"><label class="field-label">${esc(t('part.material'))}</label><div class="field-input"><select data-key="prop:material">${Object.keys(PartModel.MATERIALS).map(k => opt(k, mat, `${k} (${fmt(PartModel.MATERIALS[k])} g/cm³)`)).join('')}</select></div></div>
    <div class="field"><label class="field-label">${esc(t('part.exportBodies'))}</label><div class="field-input"><select data-key="prop:export_bodies">
      ${opt('ask', exp, t('export.mode.ask'))}${opt('merge', exp, t('export.mode.merge'))}${opt('separate', exp, t('export.mode.separate'))}</select></div>
      <div class="field-hint">${esc(t('part.exportHint'))}</div></div>
    </fieldset>
    <fieldset class="grp"><legend>${esc(t('grp.file'))}</legend>
      <div class="kv"><span>${esc(t('part.project'))}</span><span>${esc(S.projectName)}</span></div>
      <div class="kv"><span>${esc(t('part.folder'))}</span><span class="small">${esc(PROJECTS_DIR + '/' + S.projectName)}</span></div>
      <div class="kv"><span>${esc(t('part.saving'))}</span><span>${esc(t('part.savingAuto'))}</span></div>
    </fieldset></div>`;
  return html;
}

function panelBodies() {
  const shown = shownModel();
  const bodies = shown ? shown.bodies : [];
  let html = panelHeader('bodies', t('bodies.title'), '', '', okBar('close'));
  html += `<div class="panel-body"><p class="muted small">${esc(t('bodies.explain'))}</p>`;
  for (const b of bodies) {
    html += `<div class="body-card ${S.selectedFeature === '@body:' + b.name ? 'selected' : ''}" data-action="tree-select" data-id="@body:${esc(b.name)}">
      <span class="swatch c${b.color % 4}"></span><b>${esc(bodyLabel(b.name))}</b>
      <span class="muted">${esc(fmt(b.volume / 1000, 2))} cm³ · ${esc(fmt(b.mass, 1))} g</span>
      <div class="muted small">${esc(t('bodies.from', { list: b.solids.map(featName).join(', ') }))}</div></div>`;
  }
  if (bodies.length > 1) html += `<div class="info-row">${icon('union', 'tiny')}${esc(t('bodies.manyHint'))}</div>`;
  return html + '</div>';
}

// --- new feature: nothing is written before ✓ (like a SolidWorks PropertyManager)

function edgeBetween(a, b) {
  const ma = /^(\w+)\.side\((\w+)\)$/.exec(a), mb = /^(\w+)\.side\((\w+)\)$/.exec(b);
  if (!ma || !mb || ma[1] !== mb[1]) return null;
  return `edge_between(${ma[1]}.side(${ma[2]}), ${mb[1]}.side(${mb[2]}))`;
}

function startCreate(kind, preset) {
  if (!S.doc || S.doc.errors.length) { toast(t('create.fixFirst'), 'err'); return; }
  const shown = shownModel();
  const bodies = shown ? shown.bodies.map(b => b.name) : [];
  if (kind === 'combine' && bodies.length < 2) { toast(t('bodies.needTwo'), 'err'); return; }
  const values = {};
  for (const g of SCHEMAS[kind]) for (const f of g.fields) if (f.def !== undefined) values[f.key] = f.def;
  const lastSketch = S.doc.features.slice().reverse().find(f => f.kind === 'sketch');
  if (fieldSchema(kind, 'profile') && lastSketch) values.profile = lastSketch.name;
  const faces = S.selectedFaces;
  if (kind === 'hole' && faces.length === 1 && /\.side\(/.test(faces[0])) values.face = faces[0];
  if ((kind === 'fillet' || kind === 'chamfer') && faces.length === 2) {
    const e = edgeBetween(faces[0], faces[1]);
    if (e) values.edges = e;
  }
  if (kind === 'combine') {
    values.op = (preset && preset.op) || 'union';
    values.target = bodies[0];
    values.tools = '[' + bodies.slice(1).join(', ') + ']';
  }
  const base = kind === 'combine' ? COMBINE_BASE[values.op] : kind;
  S.creating = { kind, name: PartDoc.uniqueName(S.doc, base), values, error: null };
  S.panelMode = 'create';
  S.selectedFeature = null;
  S.choice = null;
  S.pendingEdge = [];
  S.activeSel = null;
  for (const g of SCHEMAS[kind]) for (const f of g.fields) if ((f.type === 'face' || f.type === 'edges') && !values[f.key] && !S.activeSel) S.activeSel = f.key;
  if (S.viewerReady) Viewer.setFeatureFaces([]);
  renderTree();
  renderPanel();
}

function blockFor(c) {
  const lines = [`${c.kind} ${c.name} {`];
  for (const g of SCHEMAS[c.kind]) for (const f of g.fields) {
    const v = (c.values[f.key] || '').trim();
    if (!v) continue;
    if (f.optional && v === f.def) continue;
    lines.push(`    ${f.key}: ${v}`);
  }
  lines.push('}');
  return lines;
}

function creatingLabel(c) {
  const op = c.kind === 'combine' ? c.values.op : '';
  const n = S.doc.features.filter(x => x.kind === c.kind).length + 1;
  return autoName(c.kind, n, op);
}

function panelCreate() {
  const c = S.creating;
  let html = panelHeader(KIND_ICON[c.kind] || 'part', creatingLabel(c), t('create.sub'), '', okBar('create'));
  html += `<div class="panel-body"><p class="muted small">${esc(t('create.explain'))}</p>`;
  if (c.error) html += `<div class="err-box">${icon('error', 'tiny')}${esc(c.error)}</div>`;
  if (c.kind === 'combine') html += `<p class="muted small">${esc(t('create.combineExplain.' + c.values.op))}</p>`;
  if (!['fillet', 'chamfer', 'hole', 'combine', 'extrude'].includes(c.kind)) html += `<div class="warn-box">${icon('warn', 'tiny')}${esc(t('create.noGeometry'))}</div>`;
  const ctx = { mode: 'create', name: c.name, label: creatingLabel(c), values: c.values };
  for (const g of SCHEMAS[c.kind]) {
    html += `<fieldset class="grp"><legend>${esc(t(g.group))}</legend>`;
    for (const fs of g.fields) html += fieldRow(fs, c.values[fs.key], ctx);
    if (c.kind === 'hole' && g.group === 'grp.holeType') html += holeInfo(c.values);
    html += '</fieldset>';
  }
  return html + '</div>';
}

function createOk() {
  const c = S.creating;
  if (!c) return;
  for (const g of SCHEMAS[c.kind]) for (const f of g.fields) {
    const v = (c.values[f.key] || '').trim();
    if (!f.optional && (!v || (f.type === 'bodylist' && v === '[]'))) {
      c.error = t('create.required', { field: t('field.' + f.key) });
      renderPanel();
      return;
    }
  }
  const res = PartDoc.insertBlock(S.text, blockFor(c));
  const name = c.name, label = creatingLabel(c);
  S.creating = null;
  S.activeSel = null;
  S.panelMode = 'none';
  setText(res.text);
  selectFeature(name);
  toast(t('create.done', { name: label }), 'ok');
}

function cancelCreate() {
  S.creating = null;
  S.activeSel = null;
  S.pendingEdge = [];
  S.panelMode = S.selectedFeature ? 'feature' : 'none';
  renderPanel();
}

// --- measure & part properties (shown only on request)

const vdot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const vsub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const vlen = a => Math.hypot(a[0], a[1], a[2]);
const vnorm = a => { const l = vlen(a) || 1; return [a[0] / l, a[1] / l, a[2] / l]; };

function measureFaces(a, b) {
  const isPlane = f => f.type === 'plane';
  const isAxis = f => f.type === 'bore' || f.type === 'cyl';
  if (isPlane(a) && isPlane(b)) {
    const na = vnorm(a.normal), nb = vnorm(b.normal);
    const c = Math.abs(vdot(na, nb));
    if (c > 0.9999) return t('measure.distance', { d: fmt(Math.abs(vdot(vsub(b.point, a.point), na)), 2) });
    return t('measure.angle', { a: fmt(Math.acos(Math.min(1, c)) * 180 / Math.PI, 1) });
  }
  if ((isPlane(a) && isAxis(b)) || (isAxis(a) && isPlane(b))) {
    const p = isPlane(a) ? a : b, c = isPlane(a) ? b : a;
    const n = vnorm(p.normal);
    if (Math.abs(vdot(n, vnorm(c.axis))) < 1e-4) return t('measure.axisPlane', { d: fmt(Math.abs(vdot(vsub(c.center, p.point), n)), 2) });
    return t('measure.none');
  }
  if (isAxis(a) && isAxis(b)) {
    const ax = vnorm(a.axis);
    if (Math.abs(Math.abs(vdot(ax, vnorm(b.axis))) - 1) < 1e-4) {
      const d = vsub(b.center, a.center);
      const along = vdot(d, ax);
      return t('measure.axes', { d: fmt(vlen([d[0] - ax[0] * along, d[1] - ax[1] * along, d[2] - ax[2] * along]), 2) });
    }
  }
  return t('measure.none');
}

function panelMeasure() {
  const shown = shownModel();
  const faces = S.selectedFaces.map(n => shown && shown.faces.find(f => f.name === n)).filter(Boolean);
  let html = panelHeader('measure', t('measure.title'), '', '', okBar('close'));
  html += `<div class="panel-body"><p class="muted small">${esc(t('measure.explain'))}</p>`;
  for (const f of faces) html += `<div class="measure-face"><b>${esc(refLabel(f.name))}</b><div class="muted small">${esc(faceTypeLabel(f))}</div></div>`;
  if (faces.length === 2) html += `<div class="measure-result">${esc(measureFaces(faces[0], faces[1]))}</div>`;
  if (!faces.length) html += `<div class="info-row">${esc(t('measure.pick'))}</div>`;
  return html + '</div>';
}

function panelProps() {
  const m = shownModel();
  let html = panelHeader('mass', t('props.title'), S.doc && S.doc.name ? S.doc.name : '', '', okBar('close'));
  html += '<div class="panel-body">';
  if (!m) return html + '</div>';
  const mass = m.bodies.reduce((a, b) => a + b.mass, 0);
  if (S.model && !S.model.ok) html += `<div class="warn-box">${icon('warn', 'tiny')}${esc(t('props.stale'))}</div>`;
  html += `<fieldset class="grp"><legend>${esc(t('props.grpMass'))}</legend>
    <div class="kv"><span>${esc(t('props.material'))}</span><span>${esc(m.material)} · ${esc(fmt(m.density))} g/cm³</span></div>
    <div class="kv"><span>${esc(t('props.volume'))}</span><b>${esc(fmt(m.volume / 1000, 2))} cm³</b></div>
    <div class="kv"><span>${esc(t('props.mass'))}</span><b>${esc(fmt(mass, 1))} g</b></div>
    <div class="kv"><span>${esc(t('props.area'))}</span><span>${esc(fmt(m.area / 100, 1))} cm²</span></div>
    ${m.bbox ? `<div class="kv"><span>${esc(t('props.bbox'))}</span><span>${m.bbox.size.map(v => esc(fmtFixed(v, 1))).join(' × ')} mm</span></div>` : ''}
    <p class="muted small">${esc(t('props.massNote'))}</p></fieldset>`;
  html += `<fieldset class="grp"><legend>${esc(t('props.grpChecks'))}</legend>
    <div class="check">${icon('ok', 'st-ok')}${esc(t('props.watertight'))}</div>
    ${m.minWall ? `<div class="check">${m.minWall.value >= PartModel.MIN_WALL ? icon('ok', 'st-ok') : icon('warn', 'st-warn')}${esc(t('props.minWall', { v: fmt(m.minWall.value, 1), min: fmt(PartModel.MIN_WALL, 1) }))}</div>` : ''}
    <div class="check">${icon('bodies', 'tiny')}${esc(t('props.bodies', { n: m.bodies.length }))}</div>
    ${m.warnings.map(w => `<div class="check">${icon('warn', 'st-warn')}${esc(t('warn.' + w.code, { feature: w.feature ? featName(w.feature) : '', op: w.args && w.args.op ? enumLabel('op', w.args.op) : '', value: w.args && w.args.value !== undefined ? fmt(Number(w.args.value), 1) : '', min: fmt(PartModel.MIN_WALL, 1) }))}</div>`).join('')}
    </fieldset>`;
  return html + '</div>';
}

// --- panel events

// Central write of one field: kept in memory for a new feature, written to
// the text (live, Ctrl+Z) for an existing one.
function setFieldValue(key, raw) {
  if (S.panelMode === 'create' && S.creating) {
    S.creating.values[key] = raw;
    S.creating.error = null;
    renderPanel();
    return;
  }
  const f = featureByName(S.selectedFeature);
  if (!f) return;
  if (raw === '') { apply(PartDoc.removeField(S.text, f.name, key)); return; }
  apply(PartDoc.setField(S.text, f.name, key, raw));
}

function currentValues() {
  if (S.panelMode === 'create' && S.creating) return S.creating.values;
  const f = featureByName(S.selectedFeature);
  return f ? f.fields : {};
}

// featureOverride: write to this feature instead of the selected one
// (a number typed just before the selection changed).
function commitPanelInput(el, featureOverride) {
  const key = el.dataset.key;
  if (!key) return;
  const val = el.value.trim();
  if (key === 'partname') {
    if (val && val !== S.doc.name) apply(PartDoc.setPartName(S.text, val));
    return;
  }
  const colon = key.indexOf(':');
  const kind = key.slice(0, colon), name = key.slice(colon + 1);
  if (kind === 'pname') {
    const p = paramByName(name);
    if (p && val && val !== paramLabel(p)) apply(PartDoc.setParamComment(S.text, name, val));
    else if (!val) renderPanel(); // emptied: show the name again
    return;
  }
  if (kind === 'param') {
    const p = paramByName(name);
    if (!p) return;
    const n = parseUserNumber(val);
    if (n === null) { if (val) toast(t('field.needNumber'), 'err'); renderPanel(); return; }
    const old = S.model ? S.model.params[name] : undefined;
    if (old !== undefined && Math.abs(old - n) < 1e-9) return;
    apply(PartDoc.setParam(S.text, name, numText(n)));
    return;
  }
  if (kind === 'prop') {
    if (name === 'export_bodies') {
      if (val === 'ask') apply(PartDoc.removeProp(S.text, name));
      else if ((S.doc.props[name] || '').trim() !== val) apply(PartDoc.setProp(S.text, name, val));
      return;
    }
    if ((S.doc.props[name] || '').trim() !== val) apply(PartDoc.setProp(S.text, name, val));
    return;
  }
  if (kind === 'depthmode') {
    // depth select: "given depth" shows a number input (own key, see fieldControl)
    setFieldValue(name, val === '__value' ? '10' : val);
    return;
  }
  if (kind === 'tools') {
    const list = $$('#panel input[type="checkbox"]').filter(c => c.checked).map(c => c.dataset.key.slice(6));
    setFieldValue('tools', '[' + list.join(', ') + ']');
    return;
  }
  if (kind === 'pt') {
    const [i, j] = name.split(':').map(Number);
    const n = parseUserNumber(val);
    const values = currentValues();
    let pts;
    try { pts = PartDoc.evalPointList(values.at || '[]', scope()); } catch (e) { return; }
    if (n === null) { toast(t('field.needNumber'), 'err'); renderPanel(); return; }
    if (!pts[i] || Math.abs(pts[i][j] - n) < 1e-9) return;
    pts[i][j] = n;
    setFieldValue('at', pointsText(pts));
    return;
  }
  if (kind !== 'field') return;
  if (el.tagName === 'SELECT') {
    if (val === '__new') {
      askBodyName(v => setFieldValue(name, v));
      return;
    }
    if (S.panelMode === 'create' && S.creating && name === 'op') {
      S.creating.name = PartDoc.uniqueName(S.doc, COMBINE_BASE[val] || 'combine');
    }
    const schema = fieldSchema(S.panelMode === 'create' && S.creating ? S.creating.kind : (featureByName(S.selectedFeature) || {}).kind, name);
    if (S.panelMode !== 'create' && schema && schema.optional && val === schema.def) {
      const f = featureByName(S.selectedFeature);
      if (f && f.fields[name] !== undefined) { setFieldValue(name, ''); return; }
      if (f) return;
    }
    setFieldValue(name, val);
    return;
  }
  // number fields
  const n = parseUserNumber(val);
  if (!featureOverride && S.panelMode === 'create' && S.creating) {
    if (val === '') { setFieldValue(name, ''); return; }
    if (n === null) { toast(t('field.needNumber'), 'err'); renderPanel(); return; }
    setFieldValue(name, numText(n));
    return;
  }
  const f = featureByName(featureOverride || S.selectedFeature);
  if (!f) return;
  commitNumber(f, name, val, n);
}

function commitNumber(f, key, typed, n) {
  const schema = fieldSchema(f.kind, key) || {};
  const old = f.fields[key];
  if (typed === '') {
    if (schema.optional && old !== undefined) apply(PartDoc.removeField(S.text, f.name, key));
    else renderPanel();
    return;
  }
  if (n === null) { toast(t('field.needNumber'), 'err'); renderPanel(); return; }
  const oldNum = old !== undefined ? evalNum(old) : null;
  if (oldNum !== null && Math.abs(oldNum - n) < 1e-9) return;
  if (old !== undefined && !PartDoc.isPlainNumber(old) && oldNum !== null) {
    // linked value: never overwritten without asking; the question needs the panel open
    if (f.name !== S.selectedFeature) { toast(t('field.notApplied', { name: displayName(f) })); return; }
    S.choice = { feature: f.name, key, val: n, old: old.trim() };
    renderPanel();
    return;
  }
  apply(PartDoc.setField(S.text, f.name, key, numText(n)));
}

function pointsText(pts) {
  return '[' + pts.map(p => `(${numText(p[0])}, ${numText(p[1])})`).join(', ') + ']';
}

function stepInput(el, dir, e) {
  const n = parseUserNumber(el.value);
  if (n === null) return false;
  const step = e.shiftKey ? 10 : e.altKey ? 0.1 : 1;
  let next = Math.round((n + dir * step) * 1000) / 1000;
  const key = el.dataset.key || '';
  if (next < 0 && !/^(pt|param):/.test(key)) next = 0;
  el.value = fmtIn(next);
  commitPanelInput(el);
  return true;
}

function askBodyName(done) {
  openModal(`<h2>${esc(t('body.newTitle'))}</h2>
    <label class="mfield"><span>${esc(t('body.newName'))}</span><input id="body-name" value="${esc(t('body.defaultName'))}"></label>
    <p class="muted small">${esc(t('body.newExplain'))}</p>
    <div class="modal-actions"><span class="spacer"></span><button class="btn" data-action="modal-close">${esc(t('common.cancel'))}</button>
    <button class="btn primary" data-action="body-name-ok">${esc(t('common.ok'))}</button></div>`);
  S.onBodyName = done;
  setTimeout(() => { const i = $('#body-name'); if (i) { i.focus(); i.select(); } }, 30);
}

// ------------------------------------------------------------------ 3D selection

function onHover(face, x, y) {
  const tip = $('#hover-tip');
  if (!face) { tip.classList.add('hidden'); return; }
  tip.innerHTML = `<b>${esc(refLabel(face.name))}</b><span>${esc(faceTypeLabel(face))}</span>`;
  tip.style.left = (x + 14) + 'px';
  tip.style.top = (y + 14) + 'px';
  tip.classList.remove('hidden');
}

function onPick(face, opts) {
  // a selection box of the panel is waiting for a face
  if (S.activeSel && face) {
    const key = S.activeSel;
    const kind = S.panelMode === 'create' && S.creating ? S.creating.kind : (featureByName(S.selectedFeature) || {}).kind;
    const schema = kind ? fieldSchema(kind, key) : null;
    const isSide = /\.side\(/.test(face.name);
    if (schema && schema.type === 'face') {
      if (!isSide) { toast(t('sel.needSide'), 'err'); return; }
      S.activeSel = null;
      S.selectedFaces = [face.name];
      setFieldValue(key, face.name);
    } else if (schema && schema.type === 'edges') {
      if (!isSide) { toast(t('sel.needSide'), 'err'); return; }
      S.pendingEdge.push(face.name);
      S.selectedFaces = S.pendingEdge.slice();
      if (S.pendingEdge.length === 2) {
        const e = edgeBetween(S.pendingEdge[0], S.pendingEdge[1]);
        S.pendingEdge = [];
        if (!e) { toast(t('sel.sameFeature'), 'err'); S.selectedFaces = []; renderPanel(); }
        else { S.activeSel = null; setFieldValue(key, e); }
      } else renderPanel();
    }
    if (S.viewerReady) Viewer.setSelection(S.selectedFaces);
    renderSelCard();
    renderStatus();
    return;
  }
  if (!face) S.selectedFaces = [];
  else if (S.panelMode === 'measure') {
    if (S.selectedFaces.includes(face.name)) S.selectedFaces = S.selectedFaces.filter(n => n !== face.name);
    else S.selectedFaces = S.selectedFaces.concat(face.name).slice(-2);
  } else if (opts && opts.add) {
    S.selectedFaces = S.selectedFaces.includes(face.name) ? S.selectedFaces.filter(n => n !== face.name) : S.selectedFaces.concat(face.name);
  } else S.selectedFaces = [face.name];
  if (S.viewerReady) Viewer.setSelection(S.selectedFaces);
  renderSelCard();
  renderStatus();
  renderTree();
  if (S.panelMode === 'measure') renderPanel();
}

function renderSelCard() {
  if (S.screen !== 'work') return;
  const card = $('#sel-card');
  const shown = shownModel();
  const faces = S.selectedFaces.map(n => shown && shown.faces.find(f => f.name === n)).filter(Boolean);
  if (!faces.length) { card.classList.add('hidden'); return; }
  card.innerHTML = `<div class="sel-head"><span>${esc(t('sel.title', { n: faces.length }))}</span>
      <button class="icon-btn" data-action="clear-selection" title="${esc(t('sel.clear'))}">${icon('close')}</button></div>` +
    faces.map(f => `<div class="sel-item"><div class="sel-name">${esc(refLabel(f.name))}</div>
      <div class="muted small">${esc(faceTypeLabel(f))} · ${esc(t('sel.createdBy'))} <a href="#" data-action="tree-select" data-id="${esc(f.feature)}">${esc(featName(f.feature))}</a></div></div>`).join('') +
    (faces.length === 2 ? `<div class="sel-measure">${esc(measureFaces(faces[0], faces[1]))}</div>` : '');
  card.classList.remove('hidden');
}

// ------------------------------------------------------------------ simulated agent proposal

function proposeRib() {
  if (!S.agentConnected) { toast(t('prop.needAgent'), 'err'); return; }
  if (!S.doc || !featureByName('base')) { toast(t('mock.needBracket'), 'err'); return; }
  if (featureByName('rib')) { toast(t('prop.already')); return; }
  const res = PartDoc.insertBlock(S.text, ribBlock(false));
  S.proposal = { title: t('prop.ribTitle'), text: res.text, features: ['rib_profile', 'rib'] };
  renderAll();
}

function acceptProposal() {
  if (!S.proposal) return;
  S.proposal = null;
  setText(PartDoc.insertBlock(S.text, ribBlock(false)).text);
  toast(t('prop.acceptedToast'), 'ok');
}

function rejectProposal() {
  S.proposal = null;
  renderAll();
}

// ------------------------------------------------------------------ export

// The choice merge / separate is kept in the part (export_bodies), so the
// question is asked only once per part. Changeable in the Part panel.
function openExport(format, opts) {
  const o = opts || {};
  const m = S.model;
  if (!m || !m.ok) { toast(t('export.fixFirst'), 'err'); return; }
  if (!m.bodies.length) { toast(t('export.empty'), 'err'); return; }
  const remembered = (S.doc.props.export_bodies || '').trim();
  if (m.bodies.length === 1 || (!o.ask && (remembered === 'merge' || remembered === 'separate'))) {
    doExport(format, m.bodies.length === 1 ? 'merge' : remembered, m.bodies.length > 1);
    return;
  }
  const cur = remembered === 'separate' ? 'separate' : 'merge';
  const list = m.bodies.map(b => `<li><span class="swatch c${b.color % 4}"></span>${esc(bodyLabel(b.name))} <span class="muted">${esc(fmt(b.volume / 1000, 2))} cm³</span></li>`).join('');
  const base = S.doc.name || 'piece';
  openModal(`
    <h2>${esc(t('export.title', { fmt: format }))}</h2>
    <p>${esc(t('export.many', { name: base, n: m.bodies.length }))}</p>
    <ul class="body-list">${list}</ul>
    <div class="mgroup-title">${esc(t('export.question'))}</div>
    <label class="choice"><input type="radio" name="exp-mode" value="merge" ${cur === 'merge' ? 'checked' : ''}>
      <div><b>${esc(t('export.merge'))}</b><span class="muted small">${esc(t('export.mergeExplain'))}</span></div></label>
    <label class="choice"><input type="radio" name="exp-mode" value="separate" ${cur === 'separate' ? 'checked' : ''}>
      <div><b>${esc(t('export.separate'))}</b><span class="muted small">${esc(t(format === '3MF' ? 'export.separateExplain3mf' : 'export.separateExplain'))}</span></div></label>
    <div class="mgroup-title">${esc(t('export.files'))}</div>
    <ul class="file-list" id="exp-files"></ul>
    <label class="mfield inline"><span>${esc(t('export.quality'))}</span><select id="exp-quality">
      <option>${esc(t('export.q.fine'))}</option><option selected>${esc(t('export.q.normal'))}</option><option>${esc(t('export.q.coarse'))}</option></select></label>
    <p class="muted small">${esc(t('export.remembered'))}</p>
    <div class="modal-actions"><span class="spacer"></span>
      <button class="btn" data-action="modal-close">${esc(t('common.cancel'))}</button>
      <button class="btn primary" data-action="export-go" data-fmt="${format}">${esc(t('export.go'))}</button></div>`, 'modal-export');
  updateExportFiles(format);
}

function exportFiles(format, mode) {
  const base = slug(S.doc.name || 'piece');
  const ext = format.toLowerCase();
  if (mode === 'merge') return [base + '.' + ext];
  if (format === '3MF') return [base + '.' + ext + ' — ' + t('export.objects', { n: S.model.bodies.length }), base + '.assembly'];
  return S.model.bodies.map(b => base + '-' + slug(bodyLabel(b.name)) + '.' + ext).concat([base + '.assembly']);
}

function updateExportFiles(format) {
  const ul = $('#exp-files');
  if (!ul) return;
  const mode = ($$('input[name="exp-mode"]').find(r => r.checked) || {}).value || 'merge';
  ul.innerHTML = exportFiles(format, mode).map(f => `<li>${icon('file', 'tiny')}${esc(f)}</li>`).join('');
}

function doExport(format, mode, remembered) {
  const files = exportFiles(format, mode);
  toast(t('export.done', { files: files.join(', '), dir: PROJECTS_DIR + '/' + S.projectName + '/exports' }) + (remembered ? ' ' + t('export.usedRemembered', { mode: t('export.mode.' + mode) }) : ''), 'ok');
}

// ------------------------------------------------------------------ modal, toast, menus

function openModal(html, cls) {
  const root = $('#modal-root');
  root.innerHTML = `<div class="modal ${cls || ''}" role="dialog">${html}</div>`;
  root.classList.remove('hidden');
}
function closeModal() {
  $('#modal-root').classList.add('hidden');
  $('#modal-root').innerHTML = '';
}
function isModalOpen() { return !$('#modal-root').classList.contains('hidden'); }

function toast(msg, kind) {
  const el = document.createElement('div');
  el.className = 'toast ' + (kind || '');
  el.textContent = msg;
  $('#toasts').appendChild(el);
  setTimeout(() => el.classList.add('out'), 4200);
  setTimeout(() => el.remove(), 4600);
}

const MENUS = {
  file: () => [
    ['menu-new', t('menu.new'), 'Ctrl+N'],
    ['menu-open', t('menu.open'), 'Ctrl+O'],
    null,
    ['menu-export-stl', t('menu.exportStl')],
    ['menu-export-3mf', t('menu.export3mf')],
    null,
    ['open-part', t('menu.partProps')],
    null,
    ['go-home', t('menu.close')],
  ],
  mock: () => [
    ['mock-propose', t('mock.propose')],
    ['mock-separate', t('mock.separate')],
    ['mock-error', t('mock.error')],
    ['agent-toggle', S.agentConnected ? t('mock.agentOff') : t('mock.agentOn')],
    null,
    ['mock-load-bracket', t('mock.reset')],
    null,
    { head: t('layout.title') },
    ...LAYOUTS.map(id => ['layout-' + id, t('layout.' + id), '', S.layout === id]),
    null,
    { head: t('rail.title') },
    ['rail-labels', t('rail.labels'), '', !S.railIcons],
    ['rail-icons', t('rail.icons'), '', S.railIcons],
  ],
};

function toggleMenu(btn) {
  const menu = $('#drop-menu');
  const name = btn.dataset.menu;
  if (!menu.classList.contains('hidden') && menu.dataset.menu === name) { closeMenus(); return; }
  menu.dataset.menu = name;
  // item: [action, label, shortcut, checked?] · { head } = small title · null = separator
  menu.innerHTML = (name === 'mock' ? `<div class="menu-note">${esc(t('mock.note'))}</div>` : '') + MENUS[name]().map(it => {
    if (!it) return '<div class="menu-sep"></div>';
    if (it.head) return `<div class="menu-head">${esc(it.head)}</div>`;
    const check = it.length > 3 ? `<span class="menu-check">${it[3] ? icon('check', 'tiny') : ''}</span>` : '';
    return `<button data-action="${it[0]}"><span class="menu-label">${check}${esc(it[1])}</span>${it[2] ? `<kbd>${esc(it[2])}</kbd>` : ''}</button>`;
  }).join('');
  const r = btn.getBoundingClientRect();
  menu.style.top = (r.bottom + 4) + 'px';
  if (name === 'mock') { menu.style.left = 'auto'; menu.style.right = (window.innerWidth - r.right) + 'px'; }
  else { menu.style.right = 'auto'; menu.style.left = r.left + 'px'; }
  menu.classList.remove('hidden');
}
function closeMenus() {
  $('#drop-menu').classList.add('hidden');
  $('#ctx-menu').classList.add('hidden');
}

// ------------------------------------------------------------------ theme & language

function setTheme(theme) {
  S.theme = theme;
  document.body.dataset.theme = theme;
  try { localStorage.setItem('oxcad-mock-theme', theme); } catch (e) { /* file:// may refuse */ }
  $$('.theme-btn').forEach(b => { b.innerHTML = icon(theme === 'dark' ? 'sun' : 'moon'); b.title = t(theme === 'dark' ? 'top.light' : 'top.dark'); });
}

function setLang(lang) {
  S.lang = lang;
  document.documentElement.lang = lang;
  try { localStorage.setItem('oxcad-mock-lang', lang); } catch (e) { /* ignore */ }
  $$('[data-i18n]').forEach(el => { el.textContent = t(el.dataset.i18n); });
  $$('[data-i18n-title]').forEach(el => { el.title = t(el.dataset.i18nTitle); });
  $$('.lang-btn').forEach(b => { b.textContent = lang === 'fr' ? 'EN' : 'FR'; b.title = t('top.lang'); });
  setTheme(S.theme);
  if (S.screen === 'home') renderHome();
  else renderAll();
}

// ------------------------------------------------------------------ actions (event delegation)

const ACTIONS = {
  'new-part': () => openNewPartDialog(),
  'menu-new': () => openNewPartDialog(),
  'open-file': () => toast(t('toast.openDialog')),
  'menu-open': () => toast(t('toast.openDialog')),
  'change-dir': () => toast(t('toast.changeDir')),
  'open-dir': () => toast(t('toast.openDir', { dir: PROJECTS_DIR })),
  'toggle-project': el => { S.openProject = S.openProject === el.dataset.id ? null : el.dataset.id; renderHome(); },
  'open-file-item': el => {
    if (el.dataset.file === 'bracket.part') openBracket();
    else toast(t('home.onlyBracket'));
  },
  'np-create': () => createPart(false),
  'np-skip': () => createPart(true),
  'modal-close': () => {
    closeModal();
    // "New body…" cancelled: put the select back on the real value
    if (S.onBodyName) { S.onBodyName = null; renderPanel(); }
  },
  'body-name-ok': () => {
    const v = ($('#body-name').value || '').trim().replace(/"/g, '');
    closeModal();
    if (v && S.onBodyName) S.onBodyName(`new "${v}"`);
    else renderPanel();
    S.onBodyName = null;
  },
  'go-home': () => { closeMenus(); showScreen('home'); },
  'undo': () => undo(),
  'redo': () => redo(),
  'theme': () => setTheme(S.theme === 'dark' ? 'light' : 'dark'),
  'lang': () => setLang(S.lang === 'fr' ? 'en' : 'fr'),
  'menu': el => toggleMenu(el),
  'tree-collapse': () => toggleTree(),
  'layout-r1': () => setLayout('r1'),
  'layout-r2': () => setLayout('r2'),
  'layout-r3': () => setLayout('r3'),
  'layout-r4': () => setLayout('r4'),
  'rail-labels': () => setRailIcons(false),
  'rail-icons': () => setRailIcons(true),
  // ✓ of an existing feature: the changes are already applied, just close
  'edit-done': () => selectFeature(null),
  // ✗ of an existing feature: back to the text it had when opened (Ctrl+Z brings the changes back)
  'edit-revert': () => {
    const back = S.editStart;
    S.revertedAt = performance.now();
    if (back !== null && back !== S.text) {
      setText(back);
      toast(t('edit.reverted'), 'ok');
    }
    selectFeature(null);
  },
  'tool': el => onTool(el),
  'tree-select': (el, e) => {
    e.preventDefault();
    const id = el.dataset.id;
    // already selected: do not re-render, so a double click (rename) reaches the row
    if (id === S.selectedFeature && S.panelMode === 'feature' && id !== '@bodies') return;
    if (id === '@bodies') { if (S.expanded.has(id)) S.expanded.delete(id); else S.expanded.add(id); }
    selectFeature(id);
  },
  'tree-toggle': (el, e) => {
    e.stopPropagation();
    const id = el.dataset.id;
    if (S.expanded.has(id)) S.expanded.delete(id); else S.expanded.add(id);
    renderTree();
  },
  'clear-selection': () => { S.selectedFaces = []; if (S.viewerReady) Viewer.setSelection([]); renderSelCard(); renderStatus(); renderTree(); },
  'ctx-edit': el => { closeMenus(); selectFeature(el.dataset.id); },
  'ctx-rename': el => { closeMenus(); startRename(el.dataset.id); },
  'ctx-delete': el => { closeMenus(); deleteFeature(el.dataset.id); },
  'activate-sel': el => {
    const k = el.dataset.key;
    S.activeSel = S.activeSel === k ? null : k;
    S.pendingEdge = [];
    renderPanel();
  },
  'pt-add': () => {
    let pts;
    try { pts = PartDoc.evalPointList(currentValues().at || '[]', scope()); } catch (e) { pts = []; }
    const last = pts[pts.length - 1];
    pts.push(last ? [last[0] + 10, last[1]] : [0, 0]);
    setFieldValue('at', pointsText(pts));
  },
  'pt-del': el => {
    let pts;
    try { pts = PartDoc.evalPointList(currentValues().at || '[]', scope()); } catch (e) { return; }
    if (pts.length <= 1) { toast(t('points.keepOne')); return; }
    pts.splice(Number(el.dataset.i), 1);
    setFieldValue('at', pointsText(pts));
  },
  'pt-reset': () => setFieldValue('at', '[(0, 0)]'),
  'choice-param': () => { const c = S.choice; S.choice = null; apply(PartDoc.setParam(S.text, c.old.trim(), numText(c.val))); },
  'choice-fixed': () => { const c = S.choice; S.choice = null; apply(PartDoc.setField(S.text, c.feature, c.key, numText(c.val))); },
  'choice-cancel': () => { S.choice = null; renderPanel(); },
  'add-param': () => {
    let k = 1;
    while (S.doc.params.some(p => p.name === 'p' + k)) k++;
    apply(PartDoc.insertParam(S.text, 'p' + k, '10', t('param.newName', { n: S.doc.params.length + 1 })));
  },
  'create-ok': () => createOk(),
  'create-cancel': () => cancelCreate(),
  'panel-close': () => { S.panelMode = S.selectedFeature ? 'feature' : 'none'; renderPanel(); },
  'open-props': () => openProps(),
  'open-part': () => { closeMenus(); selectFeature('@part'); },
  'goto-error': () => {
    const e = S.model && S.model.errors[0];
    if (!e) return;
    if (e.feature && e.feature[0] !== '@' && featureByName(e.feature)) selectFeature(e.feature);
    else if (e.feature === '@params') selectFeature('@params');
  },
  'view': el => {
    const v = el.dataset.view;
    if (!S.viewerReady) return;
    if (v === 'fit') Viewer.fit();
    else if (v === 'edges') { Viewer.setEdges(!Viewer.getEdges()); el.classList.toggle('active', Viewer.getEdges()); }
    else Viewer.setView(v);
  },
  'agent-toggle': () => {
    closeMenus();
    S.agentConnected = !S.agentConnected;
    if (!S.agentConnected) S.proposal = null;
    renderAll();
  },
  'prop-accept': () => acceptProposal(),
  'prop-reject': () => rejectProposal(),
  'mock-propose': () => { closeMenus(); proposeRib(); },
  'mock-separate': () => {
    closeMenus();
    if (!featureByName('base')) { toast(t('mock.needBracket'), 'err'); return; }
    S.proposal = null;
    if (!featureByName('rib')) setText(PartDoc.insertBlock(S.text, ribBlock(true)).text);
    else apply(PartDoc.setField(S.text, 'rib', 'body', 'new "Renfort"'));
    openExport('STL', { ask: true });
  },
  'mock-error': () => {
    closeMenus();
    if (!featureByName('inner_round')) { toast(t('mock.needBracket'), 'err'); return; }
    S.selectedFeature = 'inner_round';
    S.panelMode = 'feature';
    S.editStart = S.text;
    apply(PartDoc.setField(S.text, 'inner_round', 'radius', '50'));
  },
  'mock-load-bracket': () => { closeMenus(); openBracket(); },
  'menu-export-stl': () => { closeMenus(); openExport('STL'); },
  'menu-export-3mf': () => { closeMenus(); openExport('3MF'); },
  'export-go': el => {
    const mode = ($$('input[name="exp-mode"]').find(r => r.checked) || {}).value || 'merge';
    const format = el.dataset.fmt;
    closeModal();
    // the choice is kept in the part, the question is not asked again
    if ((S.doc.props.export_bodies || '').trim() !== mode) apply(PartDoc.setProp(S.text, 'export_bodies', mode));
    doExport(format, mode, false);
  },
  'rename-project': () => { S.renamingProject = true; renderTopbar(); },
};

function bindEvents() {
  document.addEventListener('click', e => {
    const el = e.target.closest('[data-action]');
    if (!e.target.closest('.drop-menu') && !e.target.closest('[data-action="menu"]')) closeMenus();
    if (!el) return;
    const fn = ACTIONS[el.dataset.action];
    if (!fn) return;
    if (el.closest('.drop-menu')) closeMenus();
    fn(el, e);
  });

  // tree: right click, double click (rename), rename input
  $('#tree').addEventListener('contextmenu', e => {
    const row = e.target.closest('[data-ctx]');
    if (!row) return;
    e.preventDefault();
    selectFeature(row.dataset.ctx);
    showContextMenu(row.dataset.ctx, e.clientX, e.clientY);
  });
  $('#tree').addEventListener('dblclick', e => {
    const row = e.target.closest('[data-ctx]');
    if (row && !e.target.closest('input')) startRename(row.dataset.ctx);
  });
  $('#tree').addEventListener('keydown', e => {
    if (e.target.id !== 'tree-rename') return;
    if (e.key === 'Enter') commitRename(e.target);
    if (e.key === 'Escape') { S.renaming = null; renderTree(); }
  });
  $('#tree').addEventListener('focusout', e => {
    if (e.target.id === 'tree-rename' && S.renaming) commitRename(e.target);
  });

  // project rename in the breadcrumb
  $('#crumbs').addEventListener('keydown', e => {
    if (e.target.id !== 'project-rename') return;
    if (e.key === 'Enter') e.target.blur();
    if (e.key === 'Escape') { S.renamingProject = false; renderTopbar(); }
  });
  $('#crumbs').addEventListener('focusout', e => {
    if (e.target.id !== 'project-rename' || !S.renamingProject) return;
    const v = e.target.value.trim();
    S.renamingProject = false;
    if (v && v !== S.projectName) {
      const old = S.projectName;
      S.projectName = v;
      toast(t('top.projectRenamed', { old, name: v }), 'ok');
    }
    renderTopbar();
  });

  // field panel
  const panel = $('#panel');
  panel.addEventListener('change', e => {
    const el = e.target;
    if (el.tagName === 'SELECT' || el.type === 'checkbox') commitPanelInput(el);
  });
  panel.addEventListener('keydown', e => {
    const el = e.target;
    if (el.tagName !== 'INPUT' || !el.dataset.key) return;
    if (e.key === 'Enter') { e.preventDefault(); commitPanelInput(el); }
    else if (e.key === 'Escape') { e.stopPropagation(); S.choice = null; renderPanel(); }
    else if ((e.key === 'ArrowUp' || e.key === 'ArrowDown') && el.classList.contains('num')) {
      if (stepInput(el, e.key === 'ArrowUp' ? 1 : -1, e)) e.preventDefault();
    }
  });
  panel.addEventListener('focusout', e => {
    const el = e.target;
    if (el.tagName !== 'INPUT' || el.type === 'checkbox' || !el.dataset.key || !el.isConnected) return;
    // keep a typed number of a new feature right away (the ✓ may be the next click)...
    if (S.panelMode === 'create' && S.creating && el.dataset.key.startsWith('field:')) {
      const n = parseUserNumber(el.value);
      if (n !== null) S.creating.values[el.dataset.key.slice(6)] = numText(n);
    }
    // ...but re-render later, so the clicked button still exists when the click lands.
    // If the panel was redrawn meanwhile (click on another row), the typed
    // number is still written, to the feature it was typed for.
    const feat = S.panelMode === 'feature' ? S.selectedFeature : null;
    const key = el.dataset.key;
    const typedAt = performance.now();
    setTimeout(() => {
      if (el.isConnected) { commitPanelInput(el); return; }
      // the panel was closed with ✗ just after typing: the typed number is dropped too
      if (S.revertedAt >= typedAt) return;
      const copy = { dataset: { key }, value: el.value, tagName: 'INPUT' };
      if (/^(param|pname):/.test(key)) commitPanelInput(copy);
      else if (feat && key.startsWith('field:') && featureByName(feat)) commitPanelInput(copy, feat);
    }, 120);
  });

  // floating settings window (layout r4): dragged by its title
  const floatHost = $('#host-float');
  floatHost.addEventListener('pointerdown', e => {
    if (e.button !== 0 || !e.target.closest('.panel-top') || e.target.closest('button, input, select, a')) return;
    e.preventDefault();
    const start = { mx: e.clientX, my: e.clientY, x: floatHost.offsetLeft, y: floatHost.offsetTop };
    const move = ev => {
      S.floatPos = { x: start.x + ev.clientX - start.mx, y: start.y + ev.clientY - start.my };
      placeFloat();
    };
    const up = () => {
      document.removeEventListener('pointermove', move);
      document.removeEventListener('pointerup', up);
      floatHost.classList.remove('dragging');
    };
    floatHost.classList.add('dragging');
    document.addEventListener('pointermove', move);
    document.addEventListener('pointerup', up);
  });

  // export dialog radio buttons, new part dialog
  document.addEventListener('change', e => {
    if (e.target.name === 'exp-mode') {
      const b = $('[data-action="export-go"]');
      if (b) updateExportFiles(b.dataset.fmt);
    }
    if (e.target.name === 'np-where') {
      const p = $('#np-project');
      if (p) p.classList.remove('invalid');
    }
  });

  document.addEventListener('keydown', e => {
    const tag = (e.target.tagName || '').toLowerCase();
    const inField = tag === 'input' || tag === 'select' || tag === 'textarea';
    const mod = e.ctrlKey || e.metaKey;
    if (e.key === 'Escape') {
      if (isModalOpen()) { ACTIONS['modal-close'](); return; }
      closeMenus();
      if (S.activeSel) { S.activeSel = null; S.pendingEdge = []; renderPanel(); return; }
      if (S.panelMode === 'create') { cancelCreate(); return; }
      if (inField) return;
      // first the faces selected in the view, then the open settings (= ✓)
      if (S.selectedFaces.length) ACTIONS['clear-selection']();
      else if (S.panelMode !== 'none') selectFeature(null);
      return;
    }
    if (isModalOpen()) {
      if (e.key === 'Enter' && tag !== 'select') {
        const primary = $('#modal-root .btn.primary');
        if (primary) { e.preventDefault(); primary.click(); }
      }
      return;
    }
    if (S.screen !== 'work') {
      if (mod && e.key.toLowerCase() === 'n') { e.preventDefault(); openNewPartDialog(); }
      return;
    }
    if (mod && !e.shiftKey && e.key.toLowerCase() === 'z' && !inField) { e.preventDefault(); undo(); return; }
    if (mod && (e.key.toLowerCase() === 'y' || (e.shiftKey && e.key.toLowerCase() === 'z')) && !inField) { e.preventDefault(); redo(); return; }
    if (mod && e.key.toLowerCase() === 's') { e.preventDefault(); toast(t('toast.autosave')); return; }
    if (mod && e.key.toLowerCase() === 'n') { e.preventDefault(); openNewPartDialog(); return; }
    if (inField || mod) return;
    if (e.key === 'Enter' && S.panelMode === 'create') { e.preventDefault(); createOk(); }
    else if (e.key === 'f' || e.key === 'F') { if (S.viewerReady) Viewer.fit(); }
    else if (e.key === 'Delete' && S.selectedFeature && S.selectedFeature[0] !== '@') deleteFeature(S.selectedFeature);
    else if (e.key === 'F2' && S.selectedFeature && S.selectedFeature[0] !== '@') { e.preventDefault(); startRename(S.selectedFeature); }
  });
}

// ------------------------------------------------------------------ start

function start() {
  try {
    const th = localStorage.getItem('oxcad-mock-theme');
    if (th === 'light' || th === 'dark') S.theme = th;
    const lg = localStorage.getItem('oxcad-mock-lang');
    if (lg === 'fr' || lg === 'en') S.lang = lg;
    const ly = localStorage.getItem('oxcad-mock-layout');
    if (LAYOUTS.includes(ly)) S.layout = ly;
    S.railIcons = localStorage.getItem('oxcad-mock-rail') === 'icons';
    S.treeCollapsed = localStorage.getItem('oxcad-mock-tree') === 'folded';
  } catch (e) { /* ignore */ }
  bindEvents();
  setLang(S.lang);
  showScreen('home');
  // direct link to the modelling screen: index.html#bracket
  if (location.hash === '#bracket') openBracket();
}

document.addEventListener('DOMContentLoaded', start);
