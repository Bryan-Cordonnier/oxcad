// Oxcad mock-up v4 — user interface logic.
//
// The part text stays the file format and the door for the AI, but it is
// never shown: every value, face, edge and feature is displayed in plain
// words ("Congé 1", "Rayon : 6 mm", "Face latérale 3 de Extrusion 1").
// Code and identifiers in English; every displayed string goes through t()
// (see i18n.js). After each edit the text is parsed again and the tree,
// panel, 3D view and status bar are derived from it.
//
// v4 layout, "one thing at a time":
// - thin top bar (File, settings, undo/redo, breadcrumb, language, theme);
// - left column of the part: the tree on top, the assistant below it
//   (folded until used, height set by a splitter; "chat" or "follow" mode);
// - right: the action bar, one level at a time (barLevel()):
//     home   = categories and tools,
//     sketch = only the sketch tools and "Finish sketch",
//     stool  = the settings of one sketch tool,
//     edit   = the settings (#panel) of one feature / tool, ✓ ✗ at the bottom;
//   a back link at its top ("← Tools", "← Sketch"); Escape goes up one level.
// - "/" or Ctrl+K: a palette to call any tool without going back up.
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

// Home level of the action bar. The drawing tools only show inside a sketch (SKETCH_TOOLS).
const TOOLBAR = {
  sketch: [
    { id: 'sketch', icon: 'sketch', act: 'sketch' },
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

// Sketch level of the action bar: only these, and "Finish sketch".
const SKETCH_TOOLS = [
  { id: 'line', icon: 'line', act: 'stool' },
  { id: 'rect', icon: 'rect', act: 'stool' },
  { id: 'circle', icon: 'circle', act: 'stool' },
  { id: 'arc', icon: 'arc', act: 'stool' },
  { sep: true },
  { id: 'dim', icon: 'dim', act: 'stool' },
  { id: 'constraints', icon: 'constraint', act: 'stool' },
];
const SKETCH_RELATIONS = ['horizontal', 'vertical', 'coincident', 'tangent', 'equal', 'parallel'];
const ALL_TOOLS = Object.values(TOOLBAR).flat().concat(SKETCH_TOOLS).filter(b => !b.sep);
const toolDef = id => ALL_TOOLS.find(b => b.id === id);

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
  back: '<path d="M19 12H5M11 6l-6 6 6 6"/>',
  search: '<circle cx="11" cy="11" r="6"/><path d="m20 20-4.5-4.5"/>',
  send: '<path d="M4 12 20 4l-6 16-3-7z"/>',
  material: '<path d="M12 3c3 4 6 7 6 11a6 6 0 0 1-12 0c0-4 3-7 6-11z"/>',
  stop: '<rect x="6" y="6" width="12" height="12" rx="1"/>',
  play: '<path d="M7 5v14l12-7z"/>',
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
  treeCollapsed: false, // the whole left column (tree + assistant) folded to a thin strip
  editStart: null,     // text when the current edit was opened (✗ goes back to it)
  revertedAt: 0,       // time of the last ✗: a number typed just before is then dropped
  sketch: null,        // sketch mode: { feature: internal name or null (new), plane, tool: null | 'line'… }
  // assistant under the tree. mode: 'chat' (talk to it) or 'follow' (what the
  // external agent does, short lines); the choice is not made yet (Mock-up menu).
  assist: { open: false, mode: 'none', h: 300, msgs: [], log: [], busy: false, draft: '' },
  palette: null,       // tool search: { q, idx } while open
  returnTo: null,      // feature being edited when Measure / Part properties were opened over it
  flash: null,         // feature just added by the assistant, lit for a moment in the tree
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
    if (S.panelMode === 'feature') { S.panelMode = 'none'; S.activeSel = null; S.pendingEdge = []; }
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
  renderAssist();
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
      // while a selection box waits for faces, the two clicks of a double click
      // fill it: they must not also open another feature
      onDoubleClick: face => { if (!S.activeSel) selectFeature(face.feature); },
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
  S.sketch = null;
  S.palette = null;
  S.flash = null;
  S.assist.msgs = [];
  S.assist.busy = false;
  S.assist.log = [];
  showScreen('work');
  setText(text, { history: false });
  if (S.agentConnected) { assistLog('connected'); assistLog('read', { part: S.doc && S.doc.name ? S.doc.name : '' }); }
  renderAssist();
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
    <button class="sb-btn agent-ind ${S.agentConnected ? 'on' : 'off'}" data-action="assist-open" title="${esc(t(S.agentConnected ? 'agent.onTip' : 'agent.offTip'))}"><span class="dot"></span>${esc(t(S.agentConnected ? 'agent.on' : 'agent.off'))}</button>`;
}

// ------------------------------------------------------------------ action bar (right): one level at a time

// "Editing" = the settings of one feature / tool are open (#panel).
function isEditing() {
  return S.panelMode !== 'none';
}

// home: categories and tools · sketch: sketch tools · stool: settings of one
// sketch tool · edit: settings of a feature or tool (#panel)
function barLevel() {
  if (isEditing()) return 'edit';
  if (S.sketch && S.sketch.tool) return 'stool';
  if (S.sketch) return 'sketch';
  return 'home';
}

// The level the back link (and Escape) goes to.
function barParent() {
  const lv = barLevel();
  if (lv === 'stool') return 'sketch';
  if (lv === 'edit') {
    // Measure / Properties opened over a feature being edited: back to that feature
    if ((S.panelMode === 'measure' || S.panelMode === 'props') && S.returnTo) return 'feature';
    return S.sketch ? 'sketch' : 'home';
  }
  if (lv === 'sketch') return 'home';
  return null;
}

// Goes up one level (back link, Escape). Same effect as ✗ for a new feature,
// as ✓ for an existing one (its changes are already applied).
function barBack() {
  const lv = barLevel();
  if (lv === 'edit') {
    if (S.panelMode === 'create') cancelCreate();
    else if (S.panelMode === 'measure' || S.panelMode === 'props') ACTIONS['panel-close']();
    else selectFeature(null);
  } else if (lv === 'stool') { S.sketch.tool = null; renderBar(); }
  else if (lv === 'sketch') finishSketch();
}

// Name of what is open in the settings: a feature, or the pages of the tree.
function selectionLabel(id) {
  if (id === '@params') return t('params.title');
  if (id === '@part') return t('part.title');
  if (id === '@bodies' || (id && id.startsWith('@body:'))) return t('bodies.title');
  return featName(id);
}

// The tool whose settings are open, lit in the bar and in the palette.
function activeTool() {
  if (S.panelMode === 'create' && S.creating) return S.creating.kind === 'combine' ? (S.creating.values.op || 'union') : S.creating.kind;
  if (S.panelMode === 'measure') return 'measure';
  if (S.panelMode === 'props') return 'props';
  if (!isEditing() && S.sketch) return S.sketch.tool;
  return null;
}

function toolButton(b, act) {
  const later = b.act === 'later';
  const tip = t('tool.' + b.id + '.tip') + (later ? ' (' + t('common.later') + ')' : '');
  return `<button class="tool ${later ? 'later' : ''} ${b.id === act ? 'active' : ''}" data-action="tool" data-tool="${b.id}" title="${esc(tip)}">
    ${icon(b.icon)}<span>${esc(t('tool.' + b.id))}</span></button>`;
}

function renderBar() {
  if (S.screen !== 'work') return;
  const work = $('#work');
  const lv = barLevel();
  work.dataset.bar = lv;
  work.classList.toggle('editing', lv === 'edit');
  work.classList.toggle('tree-collapsed', S.treeCollapsed);
  work.classList.toggle('assist-open', S.assist.open);
  work.classList.toggle('assist-none', S.assist.mode === 'none'); // décision C du 21/12 : pas de zone en v1
  // back link at the top of the bar
  const parent = barParent();
  let nav;
  if (!parent) {
    nav = `<span class="bar-title">${esc(t('bar.tools'))}</span><span class="spacer"></span>
      <button class="bar-search" data-action="palette-open" title="${esc(t('palette.tip'))}">${icon('search', 'tiny')}<span>${esc(t('palette.button'))}</span><kbd>/</kbd></button>`;
  } else {
    const label = parent === 'feature' ? selectionLabel(S.returnTo) : t('bar.' + parent);
    nav = `<button class="bar-back" data-action="bar-back" title="${esc(t('bar.backTip'))}">${icon('back', 'tiny')}<span>${esc(label)}</span></button>
      <span class="spacer"></span><button class="icon-btn small-ic" data-action="palette-open" title="${esc(t('palette.tip'))}">${icon('search')}</button>`;
  }
  $('#bar-nav').innerHTML = nav;
  const act = activeTool();
  let html = '';
  if (lv === 'home') {
    html = Object.keys(TOOLBAR).map(k =>
      `<div class="bar-group"><div class="bar-group-title">${esc(t('tab.' + k))}</div><div class="bar-grid">` +
      TOOLBAR[k].filter(b => !b.sep).map(b => toolButton(b, act)).join('') + '</div></div>').join('') +
      `<p class="bar-hint">${esc(t('bar.homeHint'))}</p>`;
  } else if (lv === 'sketch') {
    html = sketchLevelHtml(act);
  } else if (lv === 'stool') {
    html = sketchToolHtml();
  }
  $('#bar-tools').innerHTML = html;
}

// Runs a tool by its id (bar button, palette).
function runTool(id) {
  const b = toolDef(id);
  if (!b) return;
  const act = b.act;
  if (act === 'later') { toast(t('toast.later', { tool: t('tool.' + id) })); return; }
  if (act === 'sketch') { startSketch(null); return; }
  if (act === 'stool') {
    if (!S.sketch) startSketch(null);
    if (isEditing()) closeEditing();
    S.sketch.tool = S.sketch.tool === id ? null : id;
    renderTree();
    renderPanel();
    return;
  }
  // second click on Measure / Part properties: closes them
  if ((act === 'measure' || act === 'props') && activeTool() === id) { ACTIONS['panel-close'](); return; }
  if (act === 'create') startCreate(id);
  else if (act === 'combine') startCreate('combine', { op: id });
  else if (act === 'measure') openMeasure();
  else if (act === 'props') openProps();
  else if (act === 'export') openExport(id === 'stl' ? 'STL' : '3MF');
}

// Measure / Part properties can open over a feature being edited: closing them goes back to it.
function openOver(mode) {
  if (S.panelMode === 'feature') S.returnTo = S.selectedFeature;
  else if (S.panelMode !== 'measure' && S.panelMode !== 'props') S.returnTo = null;
  S.panelMode = mode;
  S.creating = null;
  S.activeSel = null;
  S.pendingEdge = [];
  if (S.sketch) S.sketch.tool = null;
  renderPanel();
}
function openMeasure() { openOver('measure'); }

function onTool(btn) {
  runTool(btn.dataset.tool);
}

// Closes whatever settings are open, without asking (a new feature is dropped).
function closeEditing() {
  S.creating = null;
  S.activeSel = null;
  S.pendingEdge = [];
  S.choice = null;
  S.panelMode = 'none';
  S.selectedFeature = null;
  S.editStart = null;
  if (S.viewerReady) Viewer.setFeatureFaces([]);
}

// --- sketch mode (drawing is not simulated: the levels and the tools are)

function startSketch(featureName) {
  if (isEditing()) closeEditing();
  const f = featureName ? featureByName(featureName) : null;
  S.sketch = { feature: f ? f.name : null, plane: f ? (f.fields.plane || 'XY').trim() : 'XZ', tool: null, opts: {} };
  renderTree();
  renderPanel();
}

function finishSketch() {
  if (!S.sketch) return;
  const wasNew = !S.sketch.feature;
  S.sketch = null;
  renderPanel();
  toast(t(wasNew ? 'sk.finishedNew' : 'sk.finished'));
}

function sketchLevelHtml(act) {
  const sk = S.sketch;
  const f = sk.feature ? featureByName(sk.feature) : null;
  const title = f ? displayName(f) : t('sk.new');
  const planeCtl = f
    ? `<div class="kv"><span>${esc(t('field.plane'))}</span><span>${esc(planeLabel(sk.plane))}</span></div>`
    : `<label class="bar-field"><span>${esc(t('field.plane'))}</span><select data-sk="plane">${['XY', 'XZ', 'YZ'].map(p => `<option value="${p}" ${p === sk.plane ? 'selected' : ''}>${esc(planeLabel(p))}</option>`).join('')}</select></label>`;
  let html = `<div class="bar-head">${icon('sketch', 'head-ic')}<div class="panel-title"><div class="panel-kind">${esc(title)}</div><div class="panel-sub">${esc(t('sk.sub'))}</div></div></div>`;
  html += `<div class="bar-section">${planeCtl}</div>`;
  html += `<div class="bar-group"><div class="bar-group-title">${esc(t('sk.draw'))}</div><div class="bar-grid">` +
    SKETCH_TOOLS.slice(0, 4).map(b => toolButton(b, act)).join('') + '</div></div>';
  html += `<div class="bar-group"><div class="bar-group-title">${esc(t('sk.constrain'))}</div><div class="bar-grid">` +
    SKETCH_TOOLS.slice(5).map(b => toolButton(b, act)).join('') + '</div></div>';
  html += `<p class="bar-hint">${esc(t('sk.notSimulated'))}</p>`;
  html += `<div class="bar-foot"><button class="btn primary wide" data-action="sketch-finish">${icon('check', 'tiny')}${esc(t('sk.finish'))}</button></div>`;
  return html;
}

// Settings of one sketch tool: only them, with ✓ ✗ at the bottom.
function sketchToolHtml() {
  const id = S.sketch.tool;
  const b = toolDef(id);
  const o = S.sketch.opts;
  let body = `<p class="muted small">${esc(t('sk.' + id + '.how'))}</p>`;
  if (id === 'line') body += `<label class="chk"><input type="checkbox" data-sk="chain" ${o.chain !== false ? 'checked' : ''}>${esc(t('sk.line.chain'))}</label>`;
  if (id === 'rect') body += `<label class="bar-field"><span>${esc(t('sk.rect.corner'))}</span><span class="field-input"><input class="num" data-sk="corner" value="${esc(o.corner || '0')}"><span class="unit">mm</span></span></label>`;
  if (id === 'circle') body += `<label class="bar-field"><span>${esc(t('sk.circle.diameter'))}</span><span class="field-input"><input class="num" data-sk="diameter" placeholder="${esc(t('sk.circle.free'))}" value="${esc(o.diameter || '')}"><span class="unit">mm</span></span></label>`;
  if (id === 'arc') body += `<label class="bar-field"><span>${esc(t('sk.arc.mode'))}</span><select data-sk="arcmode"><option value="tangent">${esc(t('sk.arc.tangent'))}</option><option value="three" ${o.arcmode === 'three' ? 'selected' : ''}>${esc(t('sk.arc.three'))}</option></select></label>`;
  if (id === 'constraints') {
    body += `<div class="bar-grid">${SKETCH_RELATIONS.map(r => `<button class="tool ${o.relation === r ? 'active' : ''}" data-action="sketch-relation" data-rel="${r}"><span>${esc(t('sk.rel.' + r))}</span></button>`).join('')}</div>`;
  }
  return `<div class="bar-head">${icon(b ? b.icon : 'sketch', 'head-ic')}<div class="panel-title"><div class="panel-kind">${esc(t('tool.' + id))}</div><div class="panel-sub">${esc(t('sk.inSketch'))}</div></div></div>
    <div class="bar-section">${body}</div>
    <div class="panel-ok bar-ok"><button class="btn primary" data-action="stool-ok" title="${esc(t('sk.toolOk'))}">${icon('check', 'tiny')}${esc(t('common.ok'))}</button>
      <button class="btn" data-action="stool-cancel" title="${esc(t('sk.toolCancel'))}">${icon('close', 'tiny')}${esc(t('common.cancel'))}</button></div>`;
}

function openProps() {
  openOver('props');
}

// Closes Measure / Part properties: back to the feature they were opened over, if any.
function closeOver() {
  const back = S.returnTo && (S.returnTo[0] === '@' || featureByName(S.returnTo)) ? S.returnTo : null;
  S.returnTo = null;
  if (back) { selectFeature(back); return; }
  S.panelMode = 'none';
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
  html += row('@part', 'part', `<span class="tree-name">${esc(d && d.name ? d.name : '')}</span>`, '', { cls: 'root' });
  // the material of the part is changed here (small menu)
  const mat = (d && d.props.material ? d.props.material : '').trim();
  html += `<div class="tree-row" data-action="material-menu" style="--lvl:1" title="${esc(t('tree.materialTip'))}"><span class="twisty none"></span>${icon('material')}<span class="tree-label">${esc(t('tree.material'))}</span><span class="tree-sub tree-mat">${esc(mat || '—')}</span></div>`;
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
    const isFlash = S.flash === f.name;
    if (S.renaming === f.name) label = `<input class="tree-rename" id="tree-rename" value="${esc(displayName(f))}" data-old="${esc(f.name)}">`;
    else label = `<span class="tree-name">${esc(displayName(f))}</span>`;
    const status = info && info.status === 'error' ? icon('error', 'st-err') : info && info.status === 'warn' ? icon('warn', 'st-warn') : '';
    html += row(f.name, KIND_ICON[f.kind] || 'part', label, f.fields.label ? kindLabel(f.kind, (f.fields.op || '').trim()) : featureSummary(f), {
      lvl: 1, ctx: true, title: err ? errorText(err) : t('tree.rowTip'), status,
      cls: (ownerOfSel.has(f.name) ? 'owner ' : '') + (info && info.status === 'error' ? 'has-error ' : '') + (isFlash ? 'flash' : ''),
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
  S.pendingEdge = [];
  // the selection box of the feature (face, edges) is active at once: a click
  // in the 3D view fills it
  const f = name ? featureByName(name) : null;
  S.activeSel = f ? firstSelField(f.kind) : null;
  if (S.viewerReady) Viewer.setFeatureFaces(featureFaceNames());
  renderTree();
  renderPanel();
}

function firstSelField(kind) {
  for (const g of SCHEMAS[kind] || []) for (const fs of g.fields) if (fs.type === 'face' || fs.type === 'edges') return fs.key;
  return null;
}

// Small menu under the "Material" row of the tree.
function showMaterialMenu(el) {
  const menu = $('#ctx-menu');
  const cur = ((S.doc && S.doc.props.material) || '').trim();
  menu.innerHTML = `<div class="menu-head">${esc(t('tree.material'))}</div>` + Object.keys(PartModel.MATERIALS).map(k =>
    `<button data-action="set-material" data-mat="${esc(k)}"><span class="menu-label"><span class="menu-check">${k === cur ? icon('check', 'tiny') : ''}</span>${esc(k)}</span><kbd>${esc(fmt(PartModel.MATERIALS[k]))} g/cm³</kbd></button>`).join('');
  const r = el.getBoundingClientRect();
  menu.style.left = (r.left + 24) + 'px';
  menu.style.top = r.bottom + 'px';
  menu.classList.remove('hidden');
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

// ------------------------------------------------------------------ left column: folding

function toggleTree() {
  S.treeCollapsed = !S.treeCollapsed;
  try { localStorage.setItem('oxcad-mock-tree', S.treeCollapsed ? 'folded' : 'open'); } catch (e) { /* ignore */ }
  renderBar();
}

// ------------------------------------------------------------------ panel: render
// The settings live in the action bar, below its back link; ✓ ✗ at the bottom.

let panelFoot = ''; // ✓ ✗ of the page being drawn (set by panelHeader, drawn at the bottom)

function renderPanel() {
  if (S.screen !== 'work') return;
  renderBar();
  const el = $('#panel');
  const active = document.activeElement;
  const focusKey = active && el.contains(active) && active.dataset ? active.dataset.key : null;
  let html;
  panelFoot = '';
  switch (S.panelMode) {
    case 'feature': html = panelForSelection(); break;
    case 'create': html = panelCreate(); break;
    case 'measure': html = panelMeasure(); break;
    case 'props': html = panelProps(); break;
    default: html = ''; // not editing: the bar shows the tools instead
  }
  el.innerHTML = html ? html + panelFoot : '';
  if (focusKey) {
    const inp = el.querySelector(`[data-key="${CSS.escape(focusKey)}"]`);
    if (inp) inp.focus();
  }
}

// Top of the panel: icon and title. The ✓ ✗ buttons (okHtml) are kept for
// the bottom of the bar (see renderPanel).
function panelHeader(ic, title, sub, chipHtml, okHtml) {
  panelFoot = okHtml || '';
  return `<div class="panel-top"><div class="panel-head">${icon(ic, 'head-ic')}<div class="panel-title"><div class="panel-kind">${esc(title)}</div>
    ${sub ? `<div class="panel-sub">${esc(sub)}</div>` : ''}</div>${chipHtml || ''}</div></div>`;
}

// create: ✓ add / ✗ drop.  edit: ✓ done / ✗ undo the changes made since opening.
// close: only "Close" (pages that change nothing: Bodies, Measure, Part properties).
function okBar(kind) {
  if (kind === 'create') {
    return `<div class="panel-ok"><button class="btn primary ok" data-action="create-ok" title="${esc(t('create.ok'))}">${icon('check', 'tiny')}${esc(t('ok.add'))}</button>
      <button class="btn cancel" data-action="create-cancel" title="${esc(t('create.cancel'))}">${icon('close', 'tiny')}${esc(t('common.cancel'))}</button></div>`;
  }
  if (kind === 'edit') {
    const changed = S.editStart !== null && S.editStart !== S.text;
    return `<div class="panel-ok"><button class="btn primary ok" data-action="edit-done" title="${esc(t('edit.done'))}">${icon('check', 'tiny')}${esc(t('ok.done'))}</button>
      <button class="btn cancel" data-action="edit-revert" title="${esc(t(changed ? 'edit.revert' : 'edit.nothing'))}">${icon('close', 'tiny')}${esc(t(changed ? 'ok.revert' : 'common.close'))}</button></div>`;
  }
  return `<div class="panel-ok"><button class="btn" data-action="panel-close" title="${esc(t('common.close'))}">${icon('close', 'tiny')}${esc(t('common.close'))}</button></div>`;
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
      <button class="btn small sketch-edit" data-action="sketch-edit" data-id="${esc(f.name)}">${icon('sketch', 'tiny')}${esc(t('sketch.edit'))}</button>`;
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
  // its selection box is active at once (even if filled from the faces already selected)
  S.activeSel = firstSelField(kind);
  if (S.sketch) S.sketch.tool = null;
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
  S.pendingEdge = [];
  S.panelMode = 'none';
  setText(res.text);
  // one thing at a time: after ✓ the bar goes back to the tools (or the sketch);
  // the new feature stays selected in the tree and lit in the view
  S.selectedFeature = name;
  if (S.viewerReady) Viewer.setFeatureFaces(featureFaceNames());
  renderTree();
  renderPanel();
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
      // the box stays active: another click replaces the face
      S.selectedFaces = [face.name];
      setFieldValue(key, face.name);
    } else if (schema && schema.type === 'edges') {
      if (!isSide) { toast(t('sel.needSide'), 'err'); return; }
      if (S.pendingEdge.includes(face.name)) return; // same face clicked twice (double click)
      S.pendingEdge.push(face.name);
      S.selectedFaces = S.pendingEdge.slice();
      if (S.pendingEdge.length === 2) {
        const e = edgeBetween(S.pendingEdge[0], S.pendingEdge[1]);
        S.pendingEdge = [];
        if (!e) { toast(t('sel.sameFeature'), 'err'); S.selectedFaces = []; renderPanel(); }
        else setFieldValue(key, e); // stays active: two more clicks replace the edge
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

// ------------------------------------------------------------------ assistant (under the tree)
// Two modes, not decided yet (Mock-up menu): "chat" = talk to the built-in
// assistant; "follow" = short lines of what the external agent (MCP) does.
// Simulated scenario: "add a 3 mm fillet on the top edges" -> the assistant
// sees the top face is only 4 mm wide, fillets the outer top edge, and the
// feature appears in the tree.

const TOP_EDGE = 'edge_between(base.side(e), base.side(f))';

function nowTime() {
  const d = new Date();
  return [d.getHours(), d.getMinutes(), d.getSeconds()].map(n => String(n).padStart(2, '0')).join(':');
}

// One line of the "follow" mode: a key and values, put into words when drawn.
function assistLog(key, vars, kind) {
  S.assist.log.push({ time: nowTime(), key, vars: vars || {}, kind: kind || '' });
  if (S.assist.log.length > 200) S.assist.log.shift();
}

// Internal names in the values -> words (resolved when drawn, so FR/EN follow).
function assistVars(v) {
  const o = Object.assign({}, v || {});
  if (o.feat) o.feat = featureByName(o.feat) ? featName(o.feat) : (o.featLabel || t('ref.missing'));
  if (o.edge) o.edge = edgesLabel(o.edge);
  if (o.face) o.face = refLabel(o.face);
  if (o.part === '') o.part = t('ref.missing');
  for (const k of ['r', 'max', 'w']) if (o[k] !== undefined) o[k] = fmt(Number(o[k]));
  return o;
}

function setAssistOpen(open) {
  S.assist.open = open;
  try { localStorage.setItem('oxcad-mock-assist', open ? 'open' : 'closed'); } catch (e) { /* ignore */ }
  renderBar();
  renderAssist();
  if (open && S.assist.mode === 'chat') setTimeout(() => { const i = $('#assist-input'); if (i) i.focus(); }, 30);
}

function setAssistMode(mode) {
  S.assist.mode = mode;
  try { localStorage.setItem('oxcad-mock-assist-mode', mode); } catch (e) { /* ignore */ }
  setAssistOpen(mode !== 'none');
}

// A request typed in the chat (or, in "follow" mode, given to the external agent).
function assistSend(raw) {
  const text = String(raw || '').trim();
  if (!text || S.assist.busy) return;
  S.assist.draft = '';
  S.assist.msgs.push({ who: 'user', text });
  if (!S.agentConnected) {
    S.assist.msgs.push({ who: 'bot', key: 'assist.offline' });
    setAssistOpen(true);
    return;
  }
  S.assist.busy = true;
  assistLog('asked', { q: text });
  setAssistOpen(true);
  setTimeout(() => assistAnswer(text), 1100);
}

function isFilletRequest(text) {
  const s = text.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase();
  return /conge|fillet|arrondi|round/.test(s);
}

function assistAnswer(text) {
  if (!S.assist.busy) return; // interrupted
  S.assist.busy = false;
  const say = (key, vars, actions) => S.assist.msgs.push({ who: 'bot', key, vars, actions });
  if (!isFilletRequest(text)) {
    say('assist.onlyExample', { example: t('assist.example') });
    assistLog('answered');
    renderAssist();
    return;
  }
  if (!featureByName('base') || segmentIndex('base', 'e') < 0 || segmentIndex('base', 'f') < 0 || !S.model || !S.model.ok) {
    say('assist.needBracket');
    assistLog('answered');
    renderAssist();
    return;
  }
  const same = S.doc.features.find(f => f.kind === 'fillet' && (f.fields.edges || '').replace(/\s/g, '') === TOP_EDGE.replace(/\s/g, ''));
  if (same) {
    say('assist.already', { feat: same.name }, [{ action: 'tree-select', id: same.name, key: 'assist.openIt' }]);
    assistLog('answered');
    renderAssist();
    return;
  }
  // what the agent does, step by step (shown in "follow" mode)
  assistLog('read', { part: S.doc.name || '' });
  assistLog('looked', { face: 'base.side(e)', w: 4 });
  assistLog('tooBig', { r: 3, max: 2 }, 'warn');
  const name = PartDoc.uniqueName(S.doc, 'fillet');
  const res = PartDoc.insertBlock(S.text, ['fillet ' + name + ' {', '    edges: ' + TOP_EDGE, '    radius: 3', '}']);
  setText(res.text);
  if (!S.model.ok || !featureByName(name)) {
    undo();
    say('assist.failed');
    assistLog('failed', {}, 'err');
    renderAssist();
    return;
  }
  const label = featName(name);
  assistLog('added', { feat: name, featLabel: label, r: 3 }, 'ok');
  assistLog('rebuilt', {}, 'ok');
  say('assist.didFillet', { feat: name, featLabel: label, edge: TOP_EDGE, r: 3, w: 4, max: 2 }, [
    { action: 'tree-select', id: name, key: 'assist.openIt' },
    { action: 'undo', key: 'assist.undoIt' },
  ]);
  // the new feature is lit in the tree (and its faces in the view) without opening it
  S.flash = name;
  if (!isEditing()) {
    S.selectedFeature = name;
    if (S.viewerReady) Viewer.setFeatureFaces(featureFaceNames());
  }
  renderTree();
  renderAssist();
  setTimeout(() => { if (S.flash === name) { S.flash = null; renderTree(); } }, 2600);
}

let assistFootKey = '';

function renderAssist() {
  if (S.screen !== 'work') return;
  const a = S.assist;
  $('#assist-box').style.height = a.open ? a.h + 'px' : '';
  $('#work').classList.toggle('assist-open', a.open);
  const head = $('#assist-head');
  head.innerHTML = `${icon('agent', 'tiny')}<span>${esc(t('assist.title'))}</span><span class="assist-mode">${esc(t(a.mode === 'chat' ? 'assist.modeChat' : 'assist.modeFollow'))}</span>
    <span class="spacer"></span><span class="agent-dot ${S.agentConnected ? 'on' : ''}"></span>${icon('chevron', 'chev' + (a.open ? ' open' : ''))}`;
  head.title = t(a.open ? 'assist.fold' : 'assist.unfold');
  const body = $('#assist-body'), foot = $('#assist-foot');
  if (!a.open) { body.innerHTML = ''; foot.innerHTML = ''; assistFootKey = ''; return; }
  let html = '';
  if (a.mode === 'chat') {
    if (!a.msgs.length) {
      html += `<p class="assist-intro">${esc(t(S.agentConnected ? 'assist.chatIntro' : 'assist.offline'))}</p>`;
      if (S.agentConnected) html += `<button class="assist-suggest" data-action="assist-suggest">${esc(t('assist.example'))}</button>`;
    }
    for (const m of a.msgs) {
      if (m.who === 'user') { html += `<div class="msg user">${esc(m.text)}</div>`; continue; }
      const acts = (m.actions || []).filter(x => x.action !== 'tree-select' || featureByName(x.id));
      html += `<div class="msg bot">${esc(t(m.key, assistVars(m.vars)))}${acts.length ? `<div class="msg-actions">${acts.map(x =>
        `<button class="btn small" data-action="${x.action}" ${x.id ? `data-id="${esc(x.id)}"` : ''}>${esc(t(x.key))}</button>`).join('')}</div>` : ''}</div>`;
    }
    if (a.busy) html += `<div class="msg bot busy">${esc(t('assist.thinking'))}</div>`;
  } else {
    if (!S.agentConnected) html += `<p class="assist-intro">${esc(t('assist.followOff'))}</p>`;
    else if (!a.log.length) html += `<p class="assist-intro">${esc(t('assist.followEmpty'))}</p>`;
    for (const l of a.log) {
      html += `<div class="log-line ${l.kind}"><span class="log-time">${esc(l.time)}</span><span>${esc(t('log.' + l.key, assistVars(l.vars)))}</span></div>`;
    }
    if (a.busy) html += `<div class="log-line busy"><span class="log-time">${esc(nowTime())}</span><span>${esc(t('log.working'))}</span></div>`;
  }
  body.innerHTML = html;
  body.scrollTop = 1e6;
  // the input is redrawn only when needed, so typing is never interrupted
  const key = [a.mode, S.agentConnected, a.busy, S.lang].join('|');
  if (key === assistFootKey) return;
  assistFootKey = key;
  const hadFocus = document.activeElement && document.activeElement.id === 'assist-input';
  if (a.mode === 'chat') {
    foot.innerHTML = `<input id="assist-input" class="assist-input" value="${esc(a.draft)}" placeholder="${esc(t('assist.placeholder'))}" ${a.busy ? 'disabled' : ''}>
      <button class="icon-btn" data-action="assist-send" title="${esc(t('assist.send'))}" ${a.busy ? 'disabled' : ''}>${icon('send')}</button>`;
    if (hadFocus && !a.busy) { const i = $('#assist-input'); if (i) i.focus(); }
  } else {
    foot.innerHTML = `<span class="muted small assist-agent">${esc(t(S.agentConnected ? 'assist.followAgent' : 'agent.off'))}</span><span class="spacer"></span>
      <button class="btn small mock-dashed" data-action="assist-play" title="${esc(t('assist.simulateTip'))}" ${a.busy || !S.agentConnected ? 'disabled' : ''}>${icon('play', 'tiny')}${esc(t('assist.simulate'))}</button>
      <button class="btn small" data-action="assist-stop" ${a.busy ? '' : 'disabled'}>${icon('stop', 'tiny')}${esc(t('assist.stop'))}</button>`;
  }
}

// ------------------------------------------------------------------ tool search ("/" or Ctrl+K)

const normText = s => String(s).normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase();

function paletteAll() {
  const items = [];
  for (const k of Object.keys(TOOLBAR)) {
    for (const b of TOOLBAR[k]) if (!b.sep) items.push({ id: b.id, icon: b.icon, cat: t('tab.' + k), later: b.act === 'later' });
  }
  for (const b of SKETCH_TOOLS) if (!b.sep) items.push({ id: b.id, icon: b.icon, cat: t('tab.sketch') });
  for (const it of items) { it.name = t('tool.' + it.id); it.tip = t('tool.' + it.id + '.tip'); }
  if (S.sketch) items.unshift({ cmd: 'finish', icon: 'check', name: t('sk.finish'), cat: t('tab.sketch'), tip: '' });
  items.push({ cmd: 'params', icon: 'params', name: t('params.title'), cat: t('palette.part'), tip: t('params.explain') });
  items.push({ cmd: 'material', icon: 'material', name: t('tree.material'), cat: t('palette.part'), tip: '' });
  items.push({ cmd: 'part', icon: 'part', name: t('menu.partProps'), cat: t('palette.part'), tip: '' });
  items.push({ cmd: 'assist', icon: 'agent', name: t('assist.title'), cat: t('palette.part'), tip: t('assist.chatIntro') });
  return items;
}

function paletteFilter(q) {
  const words = normText(q).split(/\s+/).filter(Boolean);
  const all = paletteAll();
  if (!words.length) return all;
  const hits = all.filter(it => {
    const hay = normText(it.name + ' ' + it.cat + ' ' + it.tip);
    return words.every(w => hay.includes(w));
  });
  // names starting with the first word first
  const starts = it => normText(it.name).startsWith(words[0]) ? 0 : 1;
  return hits.sort((x, y) => starts(x) - starts(y));
}

function openPalette() {
  if (S.screen !== 'work' || isModalOpen()) return;
  closeMenus();
  S.palette = { q: '', idx: 0, items: [] };
  $('#palette-root').classList.remove('hidden');
  const inp = $('#palette-input');
  inp.value = '';
  inp.placeholder = t('palette.placeholder');
  renderPalette();
  inp.focus();
}

function closePalette() {
  S.palette = null;
  $('#palette-root').classList.add('hidden');
}

function renderPalette() {
  const p = S.palette;
  if (!p) return;
  p.items = paletteFilter(p.q);
  if (p.idx >= p.items.length) p.idx = Math.max(0, p.items.length - 1);
  const act = activeTool();
  $('#palette-list').innerHTML = p.items.length ? p.items.map((it, i) =>
    `<button class="pal-item ${i === p.idx ? 'sel' : ''} ${it.later ? 'later' : ''} ${it.id && it.id === act ? 'active' : ''}" data-action="palette-run" data-i="${i}">
      ${icon(it.icon)}<span class="pal-name">${esc(it.name)}</span><span class="pal-cat">${esc(it.later ? t('common.later') : it.cat)}</span></button>`).join('')
    : `<div class="pal-empty">${esc(t('palette.none'))}</div>`;
}

function runPaletteItem(i) {
  const it = S.palette && S.palette.items[i];
  closePalette();
  if (!it) return;
  if (it.cmd === 'finish') finishSketch();
  else if (it.cmd === 'params') selectFeature('@params');
  else if (it.cmd === 'part') selectFeature('@part');
  else if (it.cmd === 'material') { const row = $('[data-action="material-menu"]'); if (row) showMaterialMenu(row); }
  else if (it.cmd === 'assist') setAssistOpen(true);
  else runTool(it.id);
}

// ------------------------------------------------------------------ settings of Oxcad (top bar)

function openAppSettings() {
  const opt = (v, cur, label) => `<option value="${v}" ${v === cur ? 'selected' : ''}>${esc(label)}</option>`;
  openModal(`<h2>${esc(t('settings.title'))}</h2>
    <label class="mfield inline"><span>${esc(t('settings.lang'))}</span><select id="set-lang">${opt('fr', S.lang, 'Français')}${opt('en', S.lang, 'English')}</select></label>
    <label class="mfield inline"><span>${esc(t('settings.theme'))}</span><select id="set-theme">${opt('dark', S.theme, t('top.dark'))}${opt('light', S.theme, t('top.light'))}</select></label>
    <div class="kv"><span>${esc(t('settings.units'))}</span><span>mm</span></div>
    <div class="kv"><span>${esc(t('settings.mouse'))}</span><span>${esc(t('settings.mouseValue'))}</span></div>
    <div class="kv"><span>${esc(t('settings.agent'))}</span><span>${esc(t(S.agentConnected ? 'agent.on' : 'agent.off'))}</span></div>
    <p class="muted small">${esc(t('settings.note'))}</p>
    <div class="modal-actions"><button class="btn ghost" data-action="open-part">${esc(t('menu.partProps'))}</button><span class="spacer"></span>
      <button class="btn primary" data-action="settings-ok">${esc(t('common.ok'))}</button></div>`);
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
    { head: t('assist.modeTitle') },
    ['assist-none', t('assist.modeNoneLong'), '', S.assist.mode === 'none'],
    ['assist-chat', t('assist.modeChatLong'), '', S.assist.mode === 'chat'],
    ['assist-follow', t('assist.modeFollowLong'), '', S.assist.mode === 'follow'],
    ['assist-play', t('assist.simulateMenu')],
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
  'app-settings': () => { closeMenus(); openAppSettings(); },
  'settings-ok': () => {
    const lang = ($('#set-lang') || {}).value, theme = ($('#set-theme') || {}).value;
    closeModal();
    if (theme && theme !== S.theme) setTheme(theme);
    if (lang && lang !== S.lang) setLang(lang);
  },
  // action bar
  'bar-back': () => barBack(),
  'sketch-edit': el => startSketch(el.dataset.id),
  'sketch-finish': () => finishSketch(),
  'stool-ok': () => { const id = S.sketch && S.sketch.tool; if (!S.sketch) return; S.sketch.tool = null; renderBar(); toast(t('sk.toolNotSimulated', { tool: t('tool.' + id) })); },
  'stool-cancel': () => { if (!S.sketch) return; S.sketch.tool = null; renderBar(); },
  'sketch-relation': el => { if (!S.sketch) return; S.sketch.opts.relation = el.dataset.rel; renderBar(); },
  'palette-open': () => openPalette(),
  'palette-run': el => runPaletteItem(Number(el.dataset.i)),
  // tree: material of the part
  'material-menu': el => showMaterialMenu(el),
  'set-material': el => {
    const v = el.dataset.mat;
    if (v && (S.doc.props.material || '').trim() !== v) {
      apply(PartDoc.setProp(S.text, 'material', v));
      toast(t('tree.materialChanged', { m: v }), 'ok');
    }
  },
  // assistant
  'assist-toggle': () => setAssistOpen(!S.assist.open),
  'assist-open': () => setAssistOpen(true),
  'assist-none': () => setAssistMode('none'),
  'assist-chat': () => setAssistMode('chat'),
  'assist-follow': () => setAssistMode('follow'),
  'assist-suggest': () => assistSend(t('assist.example')),
  'assist-send': () => { const i = $('#assist-input'); assistSend(i ? i.value : S.assist.draft); },
  'assist-play': () => {
    closeMenus();
    if (S.assist.mode === 'chat') assistSend(t('assist.example'));
    else if (!S.assist.busy && S.agentConnected) {
      // follow mode: the request was typed in the external agent, not here
      S.assist.busy = true;
      assistLog('asked', { q: t('assist.example') });
      setAssistOpen(true);
      setTimeout(() => assistAnswer(t('assist.example')), 1100);
    } else if (!S.agentConnected) toast(t('prop.needAgent'), 'err');
  },
  'assist-stop': () => { if (!S.assist.busy) return; S.assist.busy = false; assistLog('stopped', {}, 'warn'); renderAssist(); },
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
    // already open: do not re-render (the second click of a double click lands on the same row)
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
  'panel-close': () => closeOver(),
  'open-props': () => openProps(),
  'open-part': () => { closeMenus(); if (isModalOpen()) closeModal(); selectFeature('@part'); },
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
    if (S.palette && e.target.id === 'palette-root') { closePalette(); return; } // click beside the palette
    const el = e.target.closest('[data-action]');
    if (!e.target.closest('.drop-menu') && !e.target.closest('[data-action="menu"]')) closeMenus();
    if (!el) return;
    const fn = ACTIONS[el.dataset.action];
    if (!fn) return;
    if (el.closest('.drop-menu')) closeMenus();
    fn(el, e);
  });

  // tree: right click (menu: modify, rename, delete), double click = modify
  // (v3 bug: the double click also started the renaming; renaming is F2 or the right-click menu)
  $('#tree').addEventListener('contextmenu', e => {
    const row = e.target.closest('[data-ctx]');
    if (!row) return;
    e.preventDefault();
    selectFeature(row.dataset.ctx);
    showContextMenu(row.dataset.ctx, e.clientX, e.clientY);
  });
  $('#tree').addEventListener('dblclick', e => {
    const row = e.target.closest('[data-ctx]');
    if (!row || e.target.closest('input')) return;
    e.preventDefault();
    const id = row.dataset.ctx;
    if (!(S.selectedFeature === id && S.panelMode === 'feature')) selectFeature(id);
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

  // sketch level and sketch tool settings (not simulated: values only kept for the display)
  $('#bar-tools').addEventListener('change', e => {
    const k = e.target.dataset && e.target.dataset.sk;
    if (!k || !S.sketch) return;
    if (k === 'plane') S.sketch.plane = e.target.value;
    else S.sketch.opts[k] = e.target.type === 'checkbox' ? e.target.checked : e.target.value;
  });

  // splitter between the tree and the assistant: drag to set the assistant height
  const split = $('#assist-split');
  split.addEventListener('pointerdown', e => {
    if (e.button !== 0 || !S.assist.open) return;
    e.preventDefault();
    const col = $('#left-pane').getBoundingClientRect();
    const move = ev => {
      const h = Math.round(col.bottom - ev.clientY);
      S.assist.h = Math.max(120, Math.min(h, col.height - 120));
      $('#assist-box').style.height = S.assist.h + 'px';
    };
    const up = () => {
      document.removeEventListener('pointermove', move);
      document.removeEventListener('pointerup', up);
      split.classList.remove('dragging');
      try { localStorage.setItem('oxcad-mock-assist-h', String(S.assist.h)); } catch (err) { /* ignore */ }
    };
    split.classList.add('dragging');
    document.addEventListener('pointermove', move);
    document.addEventListener('pointerup', up);
  });

  // assistant input: Enter sends, Escape leaves the field
  const assistBox = $('#assist-box');
  assistBox.addEventListener('input', e => { if (e.target.id === 'assist-input') S.assist.draft = e.target.value; });
  assistBox.addEventListener('keydown', e => {
    if (e.target.id !== 'assist-input') return;
    if (e.key === 'Enter') { e.preventDefault(); assistSend(e.target.value); }
    else if (e.key === 'Escape') { e.stopPropagation(); e.target.blur(); }
  });

  // tool search
  const palInput = $('#palette-input');
  palInput.addEventListener('input', () => { if (!S.palette) return; S.palette.q = palInput.value; S.palette.idx = 0; renderPalette(); });
  palInput.addEventListener('keydown', e => {
    if (!S.palette) return;
    if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); closePalette(); }
    else if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); runPaletteItem(S.palette.idx); }
    else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const n = S.palette.items.length;
      if (n) S.palette.idx = (S.palette.idx + (e.key === 'ArrowDown' ? 1 : n - 1)) % n;
      renderPalette();
    }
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
      if (S.palette) { closePalette(); return; }
      closeMenus();
      if (S.screen !== 'work') return;
      // half-picked edge (one face of two): forget that face first
      if (S.pendingEdge.length) {
        S.pendingEdge = [];
        S.selectedFaces = [];
        if (S.viewerReady) Viewer.setSelection([]);
        renderPanel(); renderSelCard(); renderStatus();
        return;
      }
      if (S.panelMode === 'create') { cancelCreate(); return; }
      if (inField) return;
      // up one level of the action bar (settings -> sketch -> tools)
      if (barLevel() !== 'home') { barBack(); return; }
      // at the top: the faces selected in the view, then the feature lit in the tree
      if (S.selectedFaces.length) ACTIONS['clear-selection']();
      else if (S.selectedFeature) {
        S.selectedFeature = null;
        if (S.viewerReady) Viewer.setFeatureFaces([]);
        renderTree();
      }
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
    if (S.palette) return; // the palette input handles its own keys
    // tool search: Ctrl+K anywhere, "/" outside a field
    if (mod && e.key.toLowerCase() === 'k') { e.preventDefault(); openPalette(); return; }
    if (e.key === '/' && !inField && !mod) { e.preventDefault(); openPalette(); return; }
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
    S.treeCollapsed = localStorage.getItem('oxcad-mock-tree') === 'folded';
    S.assist.open = localStorage.getItem('oxcad-mock-assist') === 'open';
    const am = localStorage.getItem('oxcad-mock-assist-mode');
    if (am === 'follow' || am === 'chat') S.assist.mode = am;
    const ah = Number(localStorage.getItem('oxcad-mock-assist-h'));
    if (ah >= 120 && ah <= 2000) S.assist.h = ah;
  } catch (e) { /* ignore */ }
  bindEvents();
  setLang(S.lang);
  showScreen('home');
  // direct link to the modelling screen: index.html#bracket
  if (location.hash === '#bracket') openBracket();
}

document.addEventListener('DOMContentLoaded', start);
