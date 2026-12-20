// Oxcad mock-up — user interface logic.
// Code and identifiers in English; every displayed string goes through t()
// (see i18n.js). The part text is the single source of truth: panels, tree,
// 3D view and report are all derived from it after each edit.
'use strict';

// ------------------------------------------------------------------ data

const BRACKET_TEXT = `// bracket.part — L bracket, 2 x M5 holes per leg
part "Bracket" {
    units: mm
    material: PETG

    params {
        t = 4          // thickness
        w = 30         // width
        leg = 50       // leg length (outside)
        inner_r = 6    // inner fillet radius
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

    // Two holes in the horizontal leg, positioned in the face frame:
    // u runs along segment c, v runs across the width (0 = mid-plane)
    hole leg_holes {
        face: base.side(c)
        at: [(leg / 2 - 8, -8), (leg / 2 - 8, 8)]
        size: M5
        fit: clearance
        depth: through
    }

    hole wall_holes {
        face: base.side(d)
        at: [(leg / 2 - 8, -8), (leg / 2 - 8, 8)]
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
    separate ? '    body: new "rib"' : '    body: auto',
    '}',
  ];
}

const PROJECTS = [
  { id: 'bracket', name: 'Équerre de fixation', day: 0, time: '21:40', files: [{ name: 'bracket.part', open: true }] },
  { id: 'enclosure', name: 'Boîtier électronique', day: 1, time: '18:05', files: [{ name: 'box.part' }, { name: 'lid.part' }, { name: 'enclosure.assembly' }] },
  { id: 'spool', name: 'Support de bobine', date: '2026-12-12', files: [{ name: 'spool_holder.part' }] },
  { id: 'untitled', name: 'Sans titre', date: '2026-12-03', files: [{ name: 'piece1.part' }] },
];
const PROJECTS_DIR = '~/Oxcad/Projets';

// Field blocks: one entry per field of the text block, in the order of the
// SolidWorks-like dialog. `key` is the exact field name in the text.
const SCHEMAS = {
  sketch: [{ group: 'grp.placement', fields: [{ key: 'plane', type: 'enum', options: ['XY', 'XZ', 'YZ'], def: 'XY' }] }],
  extrude: [
    { group: 'grp.from', fields: [{ key: 'profile', type: 'ref' }] },
    { group: 'grp.direction', fields: [
      { key: 'distance', type: 'length', def: '10' },
      { key: 'direction', type: 'enum', options: ['one_side', 'symmetric', 'two_sides'], def: 'one_side', optional: true },
    ] },
    { group: 'grp.body', fields: [{ key: 'body', type: 'body', def: 'auto', optional: true }] },
  ],
  cut: [
    { group: 'grp.from', fields: [{ key: 'profile', type: 'ref' }] },
    { group: 'grp.depth', fields: [{ key: 'depth', type: 'depth', def: 'through' }] },
  ],
  revolve: [
    { group: 'grp.from', fields: [{ key: 'profile', type: 'ref' }] },
    { group: 'grp.axis', fields: [{ key: 'axis', type: 'text', def: 'Z' }, { key: 'angle', type: 'angle', def: '360 deg' }] },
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
    { group: 'grp.position', fields: [{ key: 'face', type: 'face' }, { key: 'at', type: 'points', def: '[(10, 0)]' }] },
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
    { id: 'mass', icon: 'mass', act: 'mass' },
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
  plane: '<path d="M3 17 8 7h13l-5 10z"/>',
  origin: '<circle cx="12" cy="12" r="2"/><path d="M12 3v6M12 15v6M3 12h6M15 12h6"/>',
  line: '<path d="M5 19 19 5"/><circle cx="5" cy="19" r="1.5"/><circle cx="19" cy="5" r="1.5"/>',
  rect: '<rect x="4" y="6" width="16" height="12"/>',
  circle: '<circle cx="12" cy="12" r="8"/>',
  arc: '<path d="M4 18a8 8 0 0 1 16 0"/>',
  dim: '<path d="M4 8v8M20 8v8M4 12h16M7 9l-3 3 3 3M17 9l3 3-3 3"/>',
  constraint: '<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1"/><path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>',
  segment: '<path d="M5 19 19 5"/>',
  undo: '<path d="M9 14 4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>',
  redo: '<path d="m15 14 5-5-5-5"/><path d="M20 9H10a6 6 0 0 0 0 12h3"/>',
  save: '<path d="M5 4h11l3 3v13H5z"/><path d="M8 4v5h7V4M8 20v-6h8v6"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>',
  moon: '<path d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z"/>',
  code: '<path d="m8 7-5 5 5 5M16 7l5 5-5 5"/>',
  agent: '<rect x="5" y="7" width="14" height="11" rx="3"/><path d="M12 3v4M9.5 12.5h.01M14.5 12.5h.01"/>',
  warn: '<path d="M12 3 2 20h20z"/><path d="M12 10v4M12 17h.01"/>',
  error: '<circle cx="12" cy="12" r="9"/><path d="m9 9 6 6M15 9l-6 6"/>',
  ok: '<path d="m5 12 5 5L20 7"/>',
  folder: '<path d="M3 6h6l2 2h10v11H3z"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  chevron: '<path d="m9 6 6 6-6 6"/>',
  close: '<path d="M6 6l12 12M18 6 6 18"/>',
  fit: '<path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"/>',
  front: '<rect x="6" y="6" width="12" height="12"/>',
  top: '<path d="m4 10 8-4 8 4-8 4z"/>',
  right: '<path d="M8 4v12l8 4V8z"/>',
  edges: '<path d="M12 3 4 7.5v9L12 21l8-4.5v-9L12 3Z"/><path d="M4 7.5 12 12l8-4.5M12 12v9" stroke-dasharray="2 2"/>',
  copy: '<rect x="8" y="8" width="12" height="12" rx="1"/><path d="M4 16V4h12"/>',
  target: '<circle cx="12" cy="12" r="7"/><circle cx="12" cy="12" r="2"/>',
  link: '<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1"/><path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>',
  file: '<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/>',
  check: '<path d="m5 12 5 5L20 7"/>',
  home: '<path d="m3 11 9-7 9 7"/><path d="M5 10v10h14V10"/>',
};

function icon(name, cls) {
  return `<svg class="ic ${cls || ''}" viewBox="0 0 24 24" aria-hidden="true">${ICONS[name] || ICONS.part}</svg>`;
}
const KIND_ICON = { sketch: 'sketch', extrude: 'extrude', cut: 'cut', revolve: 'revolve', fillet: 'fillet', chamfer: 'chamfer', hole: 'hole', combine: 'union', shell: 'shell', pattern: 'pattern' };

// ------------------------------------------------------------------ state

const S = {
  lang: 'fr',
  theme: 'dark',
  screen: 'home',
  projectName: '',
  fileName: 'bracket.part',
  text: '',
  doc: null,
  model: null,
  lastGood: null,
  revision: 14,
  savedRevision: 14,
  history: [],
  future: [],
  tab: 'features',
  selectedFeature: null,
  panelMode: 'none', // none | feature | create | measure | mass
  creating: null,
  choice: null,
  activeSel: null, // field key waiting for a click in the 3D view
  pendingEdge: [],
  selectedFaces: [],
  expanded: new Set(['@bodies', 'profile']),
  renaming: null,
  showEditor: true,
  bottomTab: 'report',
  bottomOpen: true,
  reportRaw: false,
  agentConnected: true,
  agentLog: [],
  proposal: null,
  flash: new Set(),
  viewerReady: false,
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

function slug(name) {
  return name.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase().replace(/[^a-z0-9]+/g, '_').replace(/^_|_$/g, '') || 'piece';
}

function nowTime() {
  const d = new Date();
  return String(d.getHours()).padStart(2, '0') + ':' + String(d.getMinutes()).padStart(2, '0');
}

function featureByName(name) {
  return S.doc ? S.doc.features.find(f => f.name === name) : null;
}

function fieldSchema(kind, key) {
  for (const g of SCHEMAS[kind] || []) for (const f of g.fields) if (f.key === key) return f;
  return null;
}

function kindLabel(f) {
  if (f.kind === 'combine') {
    const op = (f.fields.op || 'union').trim();
    return t('enum.op.' + op);
  }
  return t('kind.' + f.kind);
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
  S.revision++;
  S.choice = null;
  if (o.changed) {
    S.flash = new Set(o.changed);
    clearTimeout(setText.flashTimer);
    setText.flashTimer = setTimeout(() => { S.flash = new Set(); Editor.render(); }, 1600);
  }
  if (o.source !== 'editor') Editor.setValue(next, o.changed && o.changed.length ? o.changed[0] : null);
  rebuild();
  if (S.agentConnected && !o.silent && o.source !== 'agent') logAgent('notify', t('agent.log.changed', { rev: S.revision }));
}

function apply(result) {
  if (!result || result.text === S.text) { renderPanel(); return; }
  setText(result.text, { changed: result.changed });
}

function rebuild() {
  S.doc = PartDoc.parse(S.text);
  S.model = PartModel.build(S.doc, { fileName: S.fileName, revision: S.revision });
  if (S.model.ok) S.lastGood = S.model;
  // drop selections that no longer exist
  if (S.selectedFeature && S.selectedFeature[0] !== '@' && !featureByName(S.selectedFeature)) {
    S.selectedFeature = null;
    if (S.panelMode === 'feature') S.panelMode = 'none';
  }
  const shown = S.model.ok ? S.model : S.lastGood;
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
  renderBottom();
  renderStatus();
  renderSelCard();
  Editor.render();
}

function updateViewer() {
  const banner = $('#view-banner');
  const empty = $('#view-empty');
  let shown = S.model && S.model.ok ? S.model : S.lastGood;
  let ghost = [];
  if (S.proposal) {
    const pm = PartModel.build(PartDoc.parse(S.proposal.text), { fileName: S.fileName, revision: S.revision });
    if (pm.ok) { shown = pm; ghost = S.proposal.features; }
  }
  if (S.viewerReady && shown) {
    Viewer.setModel(shown, { ghostFeatures: ghost });
    Viewer.setSelection(S.selectedFaces);
    Viewer.setFeatureFaces(featureFaceNames());
  }
  // banners
  let bannerHtml = '';
  if (S.proposal) {
    bannerHtml = `<span class="dot ok"></span><span>${esc(t('prop.banner', { title: S.proposal.title }))}</span>
      <button class="btn small primary" data-action="prop-accept">${esc(t('prop.accept'))}</button>
      <button class="btn small" data-action="prop-reject">${esc(t('prop.reject'))}</button>
      <button class="btn small ghost" data-action="open-agent">${esc(t('prop.seeDiff'))}</button>`;
  } else if (S.model && !S.model.ok) {
    bannerHtml = `${icon('error', 'err')}<span>${esc(t('view.stale', { rev: S.lastGood ? S.lastGood.revision : '—' }))}</span>
      <button class="btn small" data-action="open-report">${esc(t('view.seeErrors'))}</button>`;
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
  if (!S.viewerReady) {
    $('#view-nogl').classList.remove('hidden');
  }
}

function featureFaceNames() {
  const m = S.model && S.model.ok ? S.model : S.lastGood;
  if (!m || !S.selectedFeature) return [];
  const sel = S.selectedFeature;
  if (sel.startsWith('@body:')) {
    const b = sel.slice(6);
    return m.faces.filter(f => f.body === b).map(f => f.name);
  }
  const f = featureByName(sel);
  if (!f) return [];
  if (f.kind === 'sketch') {
    const users = S.doc.features.filter(x => (x.kind === 'extrude' || x.kind === 'cut' || x.kind === 'revolve') && (x.fields.profile || '').trim() === f.name).map(x => x.name);
    return m.faces.filter(fc => users.includes(fc.solid) && fc.name.includes('.side(')).map(fc => fc.name);
  }
  if (f.kind === 'combine') {
    const tools = (f.fields.tools || '').replace(/[[\]]/g, '').split(',').map(s => s.trim());
    return m.faces.filter(fc => tools.includes(fc.solid)).map(fc => fc.name);
  }
  if (f.kind === 'chamfer') return [];
  return m.faces.filter(fc => fc.feature === sel).map(fc => fc.name);
}

// ------------------------------------------------------------------ history

function undo() {
  if (!S.history.length) { toast(t('toast.nothingToUndo')); return; }
  S.future.push(S.text);
  const prev = S.history.pop();
  setText(prev, { history: false, force: true });
}
function redo() {
  if (!S.future.length) { toast(t('toast.nothingToRedo')); return; }
  S.history.push(S.text);
  const next = S.future.pop();
  setText(next, { history: false, force: true });
}

function save() {
  S.savedRevision = S.revision;
  renderTopbar();
  renderStatus();
  toast(t('toast.saved', { file: S.fileName }), 'ok');
}

// ------------------------------------------------------------------ screens

function showScreen(name) {
  S.screen = name;
  $('#home').classList.toggle('hidden', name !== 'home');
  $('#work').classList.toggle('hidden', name !== 'work');
  if (name === 'work' && !S.viewerInit) {
    S.viewerInit = true;
    S.viewerReady = Viewer.init($('#viewport'), {
      onHover: onHover,
      onPick: onPick,
      onDoubleClick: face => selectFeature(face.feature),
    });
    if (!S.viewerReady) $('#view-nogl').classList.remove('hidden');
  }
  if (name === 'home') renderHome();
}

function openDocument(projectName, fileName, text, revision) {
  S.projectName = projectName;
  S.fileName = fileName;
  S.text = '';
  S.history = [];
  S.future = [];
  S.revision = revision - 1;
  S.lastGood = null;
  S.selectedFeature = null;
  S.selectedFaces = [];
  S.panelMode = 'none';
  S.creating = null;
  S.proposal = null;
  S.agentLog = [];
  showScreen('work');
  setText(text, { history: false, silent: true });
  S.savedRevision = S.revision;
  if (S.agentConnected) {
    logAgent('read_part', `${fileName} (${t('agent.revision')} ${S.revision})`);
  }
  if (S.viewerReady) Viewer.setView('iso');
  renderAll();
}

function openBracket() {
  openDocument('Équerre de fixation', 'bracket.part', BRACKET_TEXT, 14);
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
  const list = $('#recent-list');
  list.innerHTML = PROJECTS.map(p => `
    <div class="recent ${S.openProject === p.id ? 'open' : ''}">
      <button class="recent-row" data-action="toggle-project" data-id="${p.id}">
        ${icon('folder')}
        <span class="recent-name">${esc(p.name)}</span>
        <span class="recent-count">${esc(t('home.partsCount', { n: p.files.length }))}</span>
        <span class="recent-date">${esc(fmtProjectDate(p))}</span>
        ${icon('chevron', 'chev')}
      </button>
      <div class="recent-files">
        ${p.files.map(f => `<button class="recent-file" data-action="open-file-item" data-id="${p.id}" data-file="${esc(f.name)}">
          ${icon(f.name.endsWith('.assembly') ? 'bodies' : 'file')}<code>${esc(f.name)}</code>
          <span class="muted">${esc(f.name.endsWith('.assembly') ? t('home.assembly') : t('home.part'))}</span></button>`).join('')}
        <div class="recent-path muted">${esc(PROJECTS_DIR + '/' + p.name)}</div>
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
    <p class="muted small">${esc(t('new.projectExplain', { dir: PROJECTS_DIR }))}</p>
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
  openDocument(project, fileName, emptyPartText(partName, fileName), 1);
  toast(skip ? t('new.createdUntitled', { project }) : t('new.created', { file: fileName, project }), 'ok');
}

// ------------------------------------------------------------------ top bar & status

function renderTopbar() {
  if (S.screen !== 'work') return;
  const dirty = S.revision !== S.savedRevision;
  $('#crumbs').innerHTML = `
    ${S.renamingProject
      ? `<input id="project-rename" class="crumb-input" value="${esc(S.projectName)}">`
      : `<button class="crumb" data-action="rename-project" title="${esc(t('top.renameProject'))}">${icon('folder')}${esc(S.projectName)}</button>`}
    <span class="crumb-sep">›</span>
    <span class="crumb-file">${icon('file')}<span>${esc(S.fileName)}</span>${dirty ? `<span class="dirty" title="${esc(t('top.unsaved'))}">●</span>` : ''}</span>
    ${S.doc && S.doc.name ? `<span class="crumb-part muted">« ${esc(S.doc.name)} »</span>` : ''}`;
  const pill = $('#agent-pill');
  pill.className = 'agent-pill ' + (S.agentConnected ? 'on' : 'off');
  pill.innerHTML = `<span class="dot"></span>${esc(S.agentConnected ? t('agent.pillOn') : t('agent.pillOff'))}`;
  pill.title = S.agentConnected ? t('agent.pillOnTip') : t('agent.pillOffTip');
  $('#btn-undo').disabled = !S.history.length;
  $('#btn-redo').disabled = !S.future.length;
  $('#btn-editor').classList.toggle('active', S.showEditor);
  if (S.renamingProject) {
    const inp = $('#project-rename');
    inp.focus();
    inp.select();
  }
}

function renderStatus() {
  if (S.screen !== 'work') return;
  const m = S.model;
  const dirty = S.revision !== S.savedRevision;
  let sel = t('status.noSelection');
  const shown = m && m.ok ? m : S.lastGood;
  if (S.selectedFaces.length === 1 && shown) {
    const f = shown.faces.find(x => x.name === S.selectedFaces[0]);
    if (f) sel = `${t('status.selection')} ${f.name} — ${faceTypeLabel(f)}`;
  } else if (S.selectedFaces.length > 1) sel = t('status.nSelected', { n: S.selectedFaces.length });
  $('#statusbar').innerHTML = `
    <span>${esc(S.fileName)} · ${esc(t('status.revision', { rev: S.revision }))} · ${esc(dirty ? t('status.modified') : t('status.saved'))}</span>
    <span class="sb-sel">${esc(sel)}</span>
    <span class="spacer"></span>
    <span>${esc((S.doc && S.doc.props.units) || 'mm')} · ${esc((S.doc && S.doc.props.material) || '—')}</span>
    <span class="muted">${esc(t('status.mouse'))}</span>`;
}

// ------------------------------------------------------------------ command bar

function renderCmdbar() {
  $('#cmd-tabs').innerHTML = Object.keys(TOOLBAR).map(k =>
    `<button class="cmd-tab ${S.tab === k ? 'active' : ''}" data-action="tab" data-tab="${k}">${esc(t('tab.' + k))}</button>`).join('');
  $('#cmd-tools').innerHTML = TOOLBAR[S.tab].map(b => {
    if (b.sep) return '<span class="cmd-sep"></span>';
    const later = b.act === 'later';
    return `<button class="tool ${later ? 'later' : ''}" data-action="tool" data-tool="${b.id}" data-act="${b.act}"
      title="${esc(t('tool.' + b.id + '.tip'))}${later ? ' — ' + esc(t('common.later')) : ''}">
      ${icon(b.icon)}<span>${esc(t('tool.' + b.id))}</span></button>`;
  }).join('') + `<span class="cmd-hint">${esc(t('tab.' + S.tab + '.hint'))}</span>`;
}

function onTool(btn) {
  const id = btn.dataset.tool, act = btn.dataset.act;
  if (act === 'later') { toast(t('toast.later', { tool: t('tool.' + id) })); return; }
  if (act === 'mock') { toast(t('toast.notInMockup', { tool: t('tool.' + id) })); return; }
  if (act === 'create') startCreate(id);
  else if (act === 'combine') startCreate('combine', { op: id });
  else if (act === 'measure') { S.panelMode = 'measure'; S.creating = null; S.activeSel = null; renderPanel(); toast(t('measure.toast')); }
  else if (act === 'mass') { S.panelMode = 'mass'; S.creating = null; S.activeSel = null; renderPanel(); }
  else if (act === 'export') openExport(id === 'stl' ? 'STL' : '3MF');
}

// ------------------------------------------------------------------ tree

function featureSummary(f) {
  const info = S.model && S.model.info[f.name];
  const d = (info && info.data) || {};
  switch (f.kind) {
    case 'sketch': return d.plane ? t('sum.sketch', { plane: d.plane, n: d.segments }) : '';
    case 'extrude': return d.distance != null ? t(d.direction === 'symmetric' ? 'sum.extrudeSym' : 'sum.extrude', { d: fmt(d.distance) }) : '';
    case 'fillet': return d.radius != null ? `R${fmt(d.radius)}` : '';
    case 'chamfer': return d.distance != null ? t('sum.chamfer', { d: fmt(d.distance), n: d.edges }) : '';
    case 'hole': return d.count ? t('sum.hole', { n: d.count, size: d.size, fit: t('fitShort.' + d.fit) }) : '';
    case 'combine': return d.op ? `${d.tools.join(', ')} → ${d.target}` : '';
    default: return t('sum.notSimulated');
  }
}

function statusIcon(info) {
  if (!info) return '';
  if (info.status === 'error') return icon('error', 'st-err');
  if (info.status === 'warn') return icon('warn', 'st-warn');
  return '';
}

function featureError(name) {
  return S.model ? S.model.errors.find(e => e.feature === name) : null;
}

function renderTree() {
  if (S.screen !== 'work') return;
  const d = S.doc, m = S.model;
  const shown = m && m.ok ? m : S.lastGood;
  const bodies = shown ? shown.bodies : [];
  const sel = S.selectedFeature;
  const ownerOfSel = new Set();
  if (shown) for (const n of S.selectedFaces) { const fc = shown.faces.find(x => x.name === n); if (fc) ownerOfSel.add(fc.feature); }
  const row = (id, ic, label, sub, opts) => {
    const o = opts || {};
    return `<div class="tree-row ${sel === id ? 'selected' : ''} ${o.cls || ''}" data-action="tree-select" data-id="${esc(id)}" ${o.ctx ? `data-ctx="${esc(id)}"` : ''} style="--lvl:${o.lvl || 0}" title="${esc(o.title || '')}">
      ${o.exp !== undefined ? `<span class="twisty ${o.exp ? 'open' : ''}" data-action="tree-toggle" data-id="${esc(id)}">${icon('chevron')}</span>` : '<span class="twisty none"></span>'}
      ${icon(ic)}${label}${sub ? `<span class="tree-sub">${sub}</span>` : ''}${o.status || ''}</div>`;
  };
  let html = '';
  html += row('@part', 'part', `<span class="tree-name">${esc(d && d.name ? d.name : '?')}</span>`, esc((d && d.props.material) || ''), { cls: 'root' });
  const bExp = S.expanded.has('@bodies');
  html += row('@bodies', 'bodies', `<span class="tree-label">${esc(t('tree.bodies', { n: bodies.length }))}</span>`, '', { exp: bExp, lvl: 1 });
  if (bExp) for (const b of bodies) {
    html += row('@body:' + b.name, 'body', `<span class="swatch c${b.color % 4}"></span><span class="tree-name mono">${esc(b.name)}</span>`, `${fmt(b.volume / 1000, 2)} cm³`, { lvl: 2 });
  }
  html += row('@params', 'params', `<span class="tree-label">${esc(t('tree.params', { n: d ? d.params.length : 0 }))}</span>`, '', { lvl: 1 });
  html += `<div class="tree-row static" style="--lvl:1"><span class="twisty none"></span>${icon('origin')}<span class="tree-label muted">${esc(t('tree.origin'))}</span></div>`;
  html += '<div class="tree-sep"></div>';
  for (const f of (d ? d.features : [])) {
    const info = m && m.info[f.name];
    const err = featureError(f.name);
    const title = err ? `${err.code} — ${errorText(err)}` : '';
    let label;
    if (S.renaming === f.name) label = `<input class="tree-rename" id="tree-rename" value="${esc(f.name)}" data-old="${esc(f.name)}">`;
    else label = `<span class="tree-name mono">${esc(f.name)}</span><span class="tree-kind">${esc(kindLabel(f))}</span>`;
    const isSketch = f.kind === 'sketch';
    html += row(f.name, KIND_ICON[f.kind] || 'part', label, esc(featureSummary(f)), {
      lvl: 1, ctx: true, title, status: statusIcon(info),
      exp: isSketch ? S.expanded.has(f.name) : undefined,
      cls: (ownerOfSel.has(f.name) ? 'owner ' : '') + (info && info.status === 'error' ? 'has-error' : ''),
    });
    if (isSketch && S.expanded.has(f.name)) {
      for (const sg of f.segments) {
        html += `<div class="tree-row seg" data-action="seg-select" data-sketch="${esc(f.name)}" data-seg="${esc(sg.name)}" style="--lvl:2" title="${esc(t('tree.segTip', { seg: sg.name }))}">
          <span class="twisty none"></span>${icon('segment')}<span class="tree-name mono">${esc(sg.name)}</span><span class="tree-sub">${esc(sg.comment || '')}</span></div>`;
      }
    }
  }
  html += `<div class="tree-end">${esc(t('tree.end'))}</div>`;
  if (d && d.errors.length) html = `<div class="tree-warn">${icon('error')}${esc(t('tree.parseError', { line: d.errors[0].line + 1 }))}</div>` + html;
  $('#tree').innerHTML = html;
  const ren = $('#tree-rename');
  if (ren) { ren.focus(); ren.select(); }
}

function selectFeature(name, opts) {
  const o = opts || {};
  S.selectedFeature = name;
  S.panelMode = name ? 'feature' : 'none';
  S.creating = null;
  S.choice = null;
  S.activeSel = null;
  S.pendingEdge = [];
  if (S.viewerReady) Viewer.setFeatureFaces(featureFaceNames());
  if (!o.fromEditor && name) {
    const f = featureByName(name);
    let line = null;
    if (f) line = PartDoc.blockRange(S.doc, f)[0];
    else if (name === '@params') line = S.doc.paramsStart;
    else if (name === '@part') line = S.doc.partStart;
    if (line !== null && line >= 0) Editor.reveal(line);
  }
  renderTree();
  renderPanel();
  renderAgent();
  Editor.render();
}

function startRename(name) {
  if (!featureByName(name)) return;
  S.renaming = name;
  renderTree();
}

function commitRename(input) {
  const old = input.dataset.old;
  const next = input.value.trim();
  S.renaming = null;
  if (!next || next === old) { renderTree(); return; }
  if (!PartDoc.isValidName(S.doc, next)) { renderTree(); toast(t('rename.invalid', { name: next }), 'err'); return; }
  const res = PartDoc.renameFeature(S.text, old, next);
  if (S.selectedFeature === old) S.selectedFeature = next;
  setText(res.text, { changed: res.changed });
  toast(t('rename.done', { old, name: next, n: res.changed.length }), 'ok');
}

function deleteFeature(name) {
  const deps = PartDoc.dependents(S.doc, name);
  if (deps.length) {
    openModal(`<h2>${esc(t('del.refusedTitle', { name }))}</h2>
      <p>${esc(t('del.refused', { name }))}</p>
      <ul class="dep-list">${deps.map(dn => `<li><code>${esc(dn)}</code></li>`).join('')}</ul>
      <p class="muted small">${esc(t('del.refusedHint'))}</p>
      <div class="modal-actions"><span class="spacer"></span><button class="btn primary" data-action="modal-close">${esc(t('common.ok'))}</button></div>`);
    return;
  }
  const res = PartDoc.removeFeature(S.text, name);
  if (S.selectedFeature === name) { S.selectedFeature = null; S.panelMode = 'none'; }
  setText(res.text, {});
  toast(t('del.done', { name }), 'ok');
}

function showContextMenu(id, x, y) {
  const menu = $('#ctx-menu');
  menu.innerHTML = `
    <button data-action="ctx-edit" data-id="${esc(id)}">${esc(t('ctx.edit'))}</button>
    <button data-action="ctx-text" data-id="${esc(id)}">${esc(t('ctx.showText'))}</button>
    <button data-action="ctx-rename" data-id="${esc(id)}">${esc(t('ctx.rename'))}<kbd>F2</kbd></button>
    <div class="menu-sep"></div>
    <button data-action="ctx-delete" data-id="${esc(id)}" class="danger">${esc(t('ctx.delete'))}<kbd>${esc(t('key.delete'))}</kbd></button>`;
  menu.style.left = x + 'px';
  menu.style.top = y + 'px';
  menu.classList.remove('hidden');
}

// ------------------------------------------------------------------ panel (fields)

function errorText(e) {
  const key = 'err.' + e.code;
  const tr = t(key, e.args);
  return tr === key ? e.text : tr;
}
function hintText(e) {
  const key = 'hint.' + e.code;
  const tr = t(key, e.args);
  return tr === key ? e.hint : tr;
}

function lengthHint(value, unit) {
  const v = (value || '').trim();
  if (!v || PartDoc.isPlainNumber(v) || !S.model) return '';
  try {
    const num = PartDoc.evalExpr(v, S.model.scope);
    const isParam = PartDoc.isIdentifier(v) && S.doc.params.some(p => p.name === v);
    return `<div class="field-hint">= ${esc(fmt(num))} ${esc(unit)}${isParam ? ` · ${icon('link', 'tiny')}${esc(t('field.linkedParam', { p: v }))}` : ` · ${esc(t('field.expression'))}`}</div>`;
  } catch (e) {
    return `<div class="field-hint err">${esc(t('err.' + (e.code || 'E0201'), e.args || {}))}</div>`;
  }
}

function fieldControl(schema, value, ctx) {
  const k = schema.key;
  const dk = `field:${k}`;
  const v = value == null ? '' : value;
  const opt = (val, label, cur) => `<option value="${esc(val)}" ${val === cur ? 'selected' : ''}>${esc(label)}</option>`;
  switch (schema.type) {
    case 'enum': {
      const cur = v || schema.def || '';
      let opts = schema.options.map(o => opt(o, t('enum.' + k + '.' + o) === 'enum.' + k + '.' + o ? o : t('enum.' + k + '.' + o), cur)).join('');
      if (cur && !schema.options.includes(cur)) opts += opt(cur, cur, cur);
      return `<select data-key="${dk}">${opts}</select>`;
    }
    case 'ref': {
      const sketches = S.doc.features.filter(f => f.kind === 'sketch').map(f => f.name);
      if (v && !sketches.includes(v)) sketches.push(v);
      return `<select data-key="${dk}" class="mono">${v ? '' : opt('', '—', '')}${sketches.map(s => opt(s, s, v)).join('')}</select>`;
    }
    case 'body': {
      const cur = v || 'auto';
      const shown = S.model && S.model.ok ? S.model : S.lastGood;
      const names = shown ? shown.bodies.map(b => b.name) : [];
      let opts = opt('auto', t('enum.body.auto'), cur);
      if (/^new/.test(cur)) opts += opt(cur, t('enum.body.newNamed', { name: (/"([^"]*)"/.exec(cur) || [null, ctx.name])[1] }), cur);
      for (const n of names) if (!cur.includes('"' + n + '"')) opts += opt(n, t('enum.body.existing', { name: n }), cur);
      opts += opt('__new', t('enum.body.new'), cur);
      return `<select data-key="${dk}">${opts}</select>`;
    }
    case 'bodyref': {
      const shown = S.model && S.model.ok ? S.model : S.lastGood;
      const names = shown ? shown.bodies.map(b => b.name) : [];
      if (v && !names.includes(v)) names.push(v);
      return `<select data-key="${dk}" class="mono">${v ? '' : opt('', '—', '')}${names.map(n => opt(n, n, v)).join('')}</select>`;
    }
    case 'depth': {
      const special = ['through', 'through_next'];
      const isSpecial = !v || special.includes(v);
      const cur = isSpecial ? (v || schema.def) : '__value';
      const sel = `<select data-key="${dk}" data-depth="1">${special.map(s => opt(s, t('enum.depth.' + s), cur)).join('')}${opt('__value', t('enum.depth.value'), cur)}</select>`;
      return isSpecial ? sel : `${sel}<input data-key="${dk}" class="num" value="${esc(v)}"><span class="unit">mm</span>`;
    }
    case 'face':
    case 'edges': {
      const active = S.activeSel === k;
      return `<div class="selbox ${active ? 'active' : ''}">
        <input data-key="${dk}" class="mono" value="${esc(v)}" placeholder="${esc(t(k === 'face' ? 'sel.placeholderFace' : 'sel.placeholderEdges'))}">
        <button class="icon-btn" data-action="activate-sel" data-key="${k}" title="${esc(t('sel.pickInView'))}">${icon('target')}</button></div>`;
    }
    case 'length':
      return `<input data-key="${dk}" class="num" value="${esc(v)}" placeholder="${esc(schema.optional ? t('field.optional') : '')}"><span class="unit">mm</span>`;
    case 'angle':
      return `<input data-key="${dk}" class="num" value="${esc(v)}"><span class="unit">°</span>`;
    default:
      return `<input data-key="${dk}" class="mono" value="${esc(v)}" placeholder="${esc(schema.optional ? t('field.optional') : '')}">`;
  }
}

function fieldRow(schema, rawValue, ctx) {
  const k = schema.key;
  // while the "parameter or fixed value?" question is open, keep the typed value visible
  const value = S.choice && S.choice.key === k && ctx.mode === 'feature' ? S.choice.val : rawValue;
  let extra = '';
  if (schema.type === 'length' || schema.type === 'angle') extra += lengthHint(value, schema.type === 'angle' ? '°' : 'mm');
  if (schema.type === 'face' && S.activeSel === k) extra += `<div class="field-hint active">${esc(t('sel.hintFace'))}</div>`;
  if (schema.type === 'edges' && S.activeSel === k) {
    extra += `<div class="field-hint active">${esc(S.pendingEdge.length ? t('sel.hintEdges2', { face: S.pendingEdge[0] }) : t('sel.hintEdges'))}</div>`;
  }
  if (k === 'at') extra += `<div class="field-hint">${esc(t('field.atHint'))}</div>`;
  if (ctx.mode === 'feature' && S.model) {
    const f = featureByName(ctx.name);
    const line = f ? f.fieldLines[k] : undefined;
    const err = line !== undefined ? S.model.errors.find(e => e.line === line) : null;
    if (err) extra += `<div class="field-hint err">${icon('error', 'tiny')}${esc(errorText(err))}${hintText(err) ? ' — ' + esc(hintText(err)) : ''}</div>`;
  }
  // choice box when a number replaces an expression (§2.8.3 of the study)
  if (S.choice && S.choice.key === k && ctx.mode === 'feature') {
    const c = S.choice;
    const isParam = PartDoc.isIdentifier(c.old) && S.doc.params.some(p => p.name === c.old.trim());
    if (isParam) {
      const users = PartDoc.paramUsers(S.doc, c.old.trim()).features.filter(n => n !== ctx.name);
      extra += `<div class="choice-box">
        <p>${esc(t('choice.linked', { field: t('field.' + k), p: c.old.trim() }))}${users.length ? ' ' + esc(t('choice.alsoUsed', { list: users.join(', ') })) : ''}</p>
        <div class="choice-actions">
          <button class="btn small primary" data-action="choice-param">${esc(t('choice.setParam', { p: c.old.trim(), v: c.val }))}</button>
          <button class="btn small" data-action="choice-fixed">${esc(t('choice.fixed', { v: c.val }))}</button>
          <button class="btn small ghost" data-action="choice-cancel">${esc(t('common.cancel'))}</button></div></div>`;
    } else {
      extra += `<div class="choice-box">
        <p>${esc(t('choice.expr', { field: t('field.' + k), expr: c.old.trim() }))}</p>
        <div class="choice-actions">
          <button class="btn small primary" data-action="choice-fixed">${esc(t('choice.replace', { v: c.val }))}</button>
          <button class="btn small ghost" data-action="choice-cancel">${esc(t('common.cancel'))}</button></div></div>`;
    }
  }
  return `<div class="field">
    <div class="field-head"><label>${esc(t('field.' + k))}</label><code class="field-key" title="${esc(t('field.keyTip'))}">${esc(k)}</code></div>
    <div class="field-input">${fieldControl(schema, value, ctx)}</div>${extra}</div>`;
}

function holeInfo(values) {
  const size = (values.size || 'M3').trim(), fit = (values.fit || 'clearance').trim();
  const row = PartModel.HOLE_TABLE[size];
  if (!row || row[fit] === undefined) return '';
  const forced = (values.diameter || '').trim();
  return `<div class="info-row">${icon('hole', 'tiny')}${esc(forced ? t('hole.forced', { d: forced }) : t('hole.table', { d: fmt(row[fit]), fit: t('fitShort.' + fit) }))}</div>`;
}

function codePreview(lines, startLine) {
  return `<pre class="code-preview">${lines.map((l, i) => `<span class="pl"><span class="pn">${startLine != null ? startLine + i + 1 : '+'}</span>${Editor.highlight(l)}</span>`).join('\n')}</pre>`;
}

function renderPanel() {
  if (S.screen !== 'work') return;
  const el = $('#panel');
  const active = document.activeElement;
  const focusKey = active && el.contains(active) && active.dataset ? active.dataset.key : null;
  const caret = focusKey && active.selectionStart != null ? [active.selectionStart, active.selectionEnd] : null;
  let html;
  switch (S.panelMode) {
    case 'feature': html = panelForSelection(); break;
    case 'create': html = panelCreate(); break;
    case 'measure': html = panelMeasure(); break;
    case 'mass': html = panelMass(); break;
    default: html = panelEmpty();
  }
  el.innerHTML = html;
  if (focusKey) {
    const inp = el.querySelector(`[data-key="${CSS.escape(focusKey)}"]`);
    if (inp) {
      inp.focus();
      if (caret && inp.setSelectionRange && inp.tagName === 'INPUT') {
        try { inp.setSelectionRange(Math.min(caret[0], inp.value.length), Math.min(caret[1], inp.value.length)); } catch (e) { /* not a text input */ }
      }
    }
  }
}

function panelHeader(ic, title, name, extraHtml) {
  return `<div class="panel-head">${icon(ic, 'head-ic')}<div class="panel-title"><div class="panel-kind">${esc(title)}</div>
    ${name ? `<div class="panel-name mono">${esc(name)}</div>` : ''}</div>${extraHtml || ''}</div>`;
}

function panelEmpty() {
  return `${panelHeader('part', t('panel.title'), '')}
    <div class="panel-body empty">
      <p>${esc(t('panel.emptyText'))}</p>
      <ul class="tips">
        <li>${esc(t('panel.tip1'))}</li>
        <li>${esc(t('panel.tip2'))}</li>
        <li>${esc(t('panel.tip3'))}</li>
        <li>${esc(t('panel.tip4'))}</li>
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
  const [start, end] = PartDoc.blockRange(S.doc, f);
  const status = info ? (info.status === 'error' ? `<span class="chip err">${esc(t('status.error'))}</span>` : info.status === 'warn' ? `<span class="chip warn">${esc(t('status.warn'))}</span>` : `<span class="chip ok">${esc(t('status.ok'))}</span>`) : '';
  let html = panelHeader(KIND_ICON[f.kind] || 'part', kindLabel(f), f.name, status);
  html += `<div class="panel-actions">
    <button class="btn small" data-action="ctx-rename" data-id="${esc(f.name)}">${esc(t('ctx.rename'))}</button>
    <button class="btn small" data-action="ctx-delete" data-id="${esc(f.name)}">${esc(t('ctx.delete'))}</button>
    <span class="spacer"></span><span class="muted small">${esc(t('panel.live'))}</span></div>`;
  html += '<div class="panel-body">';
  const ferr = S.model ? S.model.errors.filter(e => e.feature === f.name && !Object.values(f.fieldLines).includes(e.line)) : [];
  for (const e of ferr) html += `<div class="err-box">${icon('error', 'tiny')}<b>${esc(e.code)}</b> ${esc(errorText(e))}${hintText(e) ? `<div class="muted">${esc(hintText(e))}</div>` : ''}</div>`;
  if (info && info.status === 'warn') html += `<div class="warn-box">${icon('warn', 'tiny')}${esc(t('panel.notSimulated'))}</div>`;
  const ctx = { mode: 'feature', name: f.name };
  for (const g of SCHEMAS[f.kind] || []) {
    html += `<fieldset class="grp"><legend>${esc(t(g.group))}</legend>`;
    for (const fs of g.fields) html += fieldRow(fs, f.fields[fs.key], ctx);
    if (f.kind === 'hole' && g.group === 'grp.holeType') html += holeInfo(f.fields);
    html += '</fieldset>';
  }
  if (f.kind === 'sketch') html += sketchSegments(f);
  html += `<details class="block-text" open><summary>${esc(t('panel.blockText', { a: start + 1, b: end + 1 }))}</summary>
    ${codePreview(S.doc.lines.slice(start, end + 1), start)}</details>`;
  html += '</div>';
  return html;
}

function sketchSegments(f) {
  const users = S.doc.features.filter(x => x.kind === 'extrude' && (x.fields.profile || '').trim() === f.name).map(x => x.name);
  const scope = S.model ? S.model.scope : {};
  let rows = '';
  for (const sg of f.segments) {
    let to = '';
    try { to = sg.close ? t('sketch.close') : '(' + PartDoc.evalPoint(sg.to, scope).map(v => fmt(v)).join(' ; ') + ')'; } catch (e) { to = '?'; }
    const faces = users.map(u => `<button class="face-chip mono" data-action="face-select" data-face="${esc(u + '.side(' + sg.name + ')')}">${esc(u + '.side(' + sg.name + ')')}</button>`).join(' ');
    rows += `<tr><td class="mono b">${esc(sg.name)}</td><td class="mono">${esc(to)}</td><td>${faces}</td></tr>`;
  }
  return `<fieldset class="grp"><legend>${esc(t('grp.segments'))}</legend>
    <table class="seg-table"><thead><tr><th>${esc(t('sketch.seg'))}</th><th>${esc(t('sketch.to'))}</th><th>${esc(t('sketch.face'))}</th></tr></thead><tbody>${rows}</tbody></table>
    <p class="muted small">${esc(t('sketch.naming'))}</p>
    <button class="btn small" data-action="tool" data-tool="sketch" data-act="mock">${esc(t('sketch.edit'))}</button></fieldset>`;
}

function panelParams() {
  const d = S.doc;
  let html = panelHeader('params', t('params.title'), t('params.subtitle'));
  html += '<div class="panel-body">';
  html += `<p class="muted small">${esc(t('params.explain'))}</p><table class="param-table"><tbody>`;
  for (const p of d.params) {
    const users = PartDoc.paramUsers(d, p.name);
    const val = S.model && S.model.params[p.name] !== undefined ? S.model.params[p.name] : null;
    const err = S.model ? S.model.errors.find(e => e.line === p.line) : null;
    html += `<tr><td class="mono b">${esc(p.name)}</td>
      <td><input data-key="param:${esc(p.name)}" class="num" value="${esc(p.expr)}">${!PartDoc.isPlainNumber(p.expr) && val !== null ? `<div class="field-hint">= ${esc(fmt(val))}</div>` : ''}
      ${err ? `<div class="field-hint err">${esc(errorText(err))}</div>` : ''}</td>
      <td class="muted small">${esc(p.comment)}</td></tr>
      <tr class="users"><td></td><td colspan="2">${users.features.concat(users.params).map(u => `<button class="face-chip mono" data-action="tree-select" data-id="${esc(u)}">${esc(u)}</button>`).join(' ') || `<span class="muted small">${esc(t('params.unused'))}</span>`}</td></tr>`;
  }
  html += `</tbody></table><button class="btn small" data-action="add-param">${icon('plus', 'tiny')}${esc(t('params.add'))}</button>`;
  if (d.paramsStart >= 0) html += `<details class="block-text"><summary>${esc(t('panel.blockText', { a: d.paramsStart + 1, b: d.paramsEnd + 1 }))}</summary>${codePreview(d.lines.slice(d.paramsStart, d.paramsEnd + 1), d.paramsStart)}</details>`;
  return html + '</div>';
}

function panelPart() {
  const d = S.doc;
  const mat = (d.props.material || 'PLA').trim();
  const units = (d.props.units || 'mm').trim();
  const opt = (v, cur, label) => `<option value="${esc(v)}" ${v === cur ? 'selected' : ''}>${esc(label || v)}</option>`;
  let html = panelHeader('part', t('part.title'), d.name || '');
  html += `<div class="panel-body"><fieldset class="grp"><legend>${esc(t('grp.part'))}</legend>
    <div class="field"><div class="field-head"><label>${esc(t('part.name'))}</label><code class="field-key">part "…"</code></div><div class="field-input"><input data-key="partname" value="${esc(d.name || '')}"></div></div>
    <div class="field"><div class="field-head"><label>${esc(t('part.units'))}</label><code class="field-key">units</code></div><div class="field-input"><select data-key="prop:units">${opt('mm', units, 'mm')}${opt('in', units, t('part.inches'))}</select></div></div>
    <div class="field"><div class="field-head"><label>${esc(t('part.material'))}</label><code class="field-key">material</code></div><div class="field-input"><select data-key="prop:material">${Object.keys(PartModel.MATERIALS).map(k => opt(k, mat, `${k} (${fmt(PartModel.MATERIALS[k])} g/cm³)`)).join('')}</select></div></div>
    </fieldset>
    <fieldset class="grp"><legend>${esc(t('grp.file'))}</legend>
      <div class="kv"><span>${esc(t('part.file'))}</span><code>${esc(S.fileName)}</code></div>
      <div class="kv"><span>${esc(t('part.project'))}</span><span>${esc(S.projectName)}</span></div>
      <div class="kv"><span>${esc(t('part.folder'))}</span><code class="small">${esc(PROJECTS_DIR + '/' + S.projectName)}</code></div>
      <div class="kv"><span>${esc(t('part.revision'))}</span><span>${S.revision}</span></div>
    </fieldset>`;
  if (d.props.export_bodies) html += `<div class="info-row">${esc(t('part.exportChoice', { v: t('export.mode.' + d.props.export_bodies.trim()) }))}</div>`;
  return html + '</div>';
}

function panelBodies() {
  const shown = S.model && S.model.ok ? S.model : S.lastGood;
  const bodies = shown ? shown.bodies : [];
  let html = panelHeader('bodies', t('bodies.title'), '');
  html += `<div class="panel-body"><p class="muted small">${esc(t('bodies.explain'))}</p>`;
  for (const b of bodies) {
    html += `<div class="body-card ${S.selectedFeature === '@body:' + b.name ? 'selected' : ''}" data-action="tree-select" data-id="@body:${esc(b.name)}">
      <span class="swatch c${b.color % 4}"></span><code class="b">${esc(b.name)}</code>
      <span class="muted">${esc(fmt(b.volume / 1000, 2))} cm³ · ${esc(fmt(b.mass, 1))} g</span>
      <div class="muted small">${esc(t('bodies.from', { list: b.solids.join(', ') }))}</div></div>`;
  }
  if (bodies.length > 1) html += `<div class="info-row">${icon('union', 'tiny')}${esc(t('bodies.manyHint'))}</div>`;
  return html + '</div>';
}

// --- creation of a new feature (OK / Cancel like a SolidWorks PropertyManager)

function edgeBetween(a, b) {
  const ma = /^(\w+)\.side\((\w+)\)$/.exec(a), mb = /^(\w+)\.side\((\w+)\)$/.exec(b);
  if (ma && mb && ma[1] === mb[1]) return `edge_between(${ma[1]}.side(${ma[2]}), ${mb[1]}.side(${mb[2]}))`;
  return `edge_between(${a}, ${b})`;
}

function startCreate(kind, preset) {
  if (!S.doc || S.doc.errors.length) { toast(t('create.fixFirst'), 'err'); return; }
  const values = {};
  for (const g of SCHEMAS[kind]) for (const f of g.fields) if (f.def !== undefined) values[f.key] = f.def;
  const lastSketch = S.doc.features.slice().reverse().find(f => f.kind === 'sketch');
  if (fieldSchema(kind, 'profile') && lastSketch) values.profile = lastSketch.name;
  const faces = S.selectedFaces;
  if (kind === 'hole' && faces.length === 1 && /\.side\(/.test(faces[0])) values.face = faces[0];
  if ((kind === 'fillet' || kind === 'chamfer') && faces.length === 2) values.edges = edgeBetween(faces[0], faces[1]);
  if (kind === 'combine') {
    values.op = (preset && preset.op) || 'union';
    const shown = S.model && S.model.ok ? S.model : S.lastGood;
    const bodies = shown ? shown.bodies.map(b => b.name) : [];
    if (bodies.length) values.target = bodies[0];
    values.tools = '[' + bodies.slice(1).join(', ') + ']';
  }
  const base = kind === 'combine' ? { union: 'merge', subtract: 'carve', intersect: 'common' }[values.op] : kind;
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
  Editor.render();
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

function panelCreate() {
  const c = S.creating;
  let html = panelHeader(KIND_ICON[c.kind] || 'part', c.kind === 'combine' ? t('enum.op.' + c.values.op) : t('kind.' + c.kind), c.name,
    `<div class="ok-cancel"><button class="icon-btn ok" data-action="create-ok" title="${esc(t('create.ok'))}">${icon('check')}</button>
     <button class="icon-btn cancel" data-action="create-cancel" title="${esc(t('create.cancel'))}">${icon('close')}</button></div>`);
  html += `<div class="panel-body"><p class="muted small">${esc(t('create.explain'))}</p>`;
  if (c.error) html += `<div class="err-box">${icon('error', 'tiny')}${esc(c.error)}</div>`;
  if (c.kind === 'combine') html += `<p class="muted small">${esc(t('create.combineExplain.' + c.values.op))}</p>`;
  if (!['fillet', 'chamfer', 'hole', 'combine', 'extrude'].includes(c.kind)) html += `<div class="warn-box">${icon('warn', 'tiny')}${esc(t('create.noGeometry'))}</div>`;
  const ctx = { mode: 'create', name: c.name };
  for (const g of SCHEMAS[c.kind]) {
    html += `<fieldset class="grp"><legend>${esc(t(g.group))}</legend>`;
    for (const fs of g.fields) html += fieldRow(fs, c.values[fs.key], ctx);
    if (c.kind === 'hole' && g.group === 'grp.holeType') html += holeInfo(c.values);
    html += '</fieldset>';
  }
  html += `<details class="block-text" open><summary>${esc(t('create.preview'))}</summary>${codePreview(blockFor(c), null)}</details>`;
  return html + '</div>';
}

function createOk() {
  const c = S.creating;
  for (const g of SCHEMAS[c.kind]) for (const f of g.fields) {
    if (!f.optional && !(c.values[f.key] || '').trim()) {
      c.error = t('create.required', { field: t('field.' + f.key) });
      renderPanel();
      return;
    }
  }
  const res = PartDoc.insertBlock(S.text, blockFor(c));
  const name = c.name;
  S.creating = null;
  S.activeSel = null;
  S.panelMode = 'none'; // renderPanel must not read the creation state any more
  setText(res.text, { changed: res.changed });
  selectFeature(name);
  toast(t('create.done', { name }), 'ok');
}

// --- measure & mass

function faceTypeLabel(f) {
  if (f.type === 'plane') return t('face.plane', { a: fmt(f.area, 1) });
  if (f.type === 'cyl') return t('face.fillet', { r: fmt(f.radius) });
  return t('face.bore', { d: fmt(f.radius * 2) });
}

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
  const shown = S.model && S.model.ok ? S.model : S.lastGood;
  const faces = S.selectedFaces.map(n => shown && shown.faces.find(f => f.name === n)).filter(Boolean);
  let html = panelHeader('measure', t('measure.title'), '', `<div class="ok-cancel"><button class="icon-btn cancel" data-action="panel-close" title="${esc(t('common.close'))}">${icon('close')}</button></div>`);
  html += `<div class="panel-body"><p class="muted small">${esc(t('measure.explain'))}</p>`;
  for (const f of faces) {
    html += `<div class="measure-face"><code class="b">${esc(f.name)}</code><div>${esc(faceTypeLabel(f))}</div>
      <div class="muted small">${esc(t('measure.area', { a: fmt(f.area, 1) }))}${f.type === 'plane' ? ' · ' + esc(t('measure.normal', { n: f.normal.map(v => fmt(Math.abs(v) < 1e-9 ? 0 : v, 2)).join(' ; ') })) : ''}</div></div>`;
  }
  if (faces.length === 2) html += `<div class="measure-result">${esc(measureFaces(faces[0], faces[1]))}</div>`;
  if (!faces.length) html += `<div class="info-row">${esc(t('measure.pick'))}</div>`;
  return html + '</div>';
}

function panelMass() {
  const m = S.model && S.model.ok ? S.model : S.lastGood;
  let html = panelHeader('mass', t('mass.title'), '', `<div class="ok-cancel"><button class="icon-btn cancel" data-action="panel-close" title="${esc(t('common.close'))}">${icon('close')}</button></div>`);
  html += '<div class="panel-body">';
  if (!m) return html + '</div>';
  const mass = m.bodies.reduce((a, b) => a + b.mass, 0);
  html += `<div class="kv"><span>${esc(t('mass.material'))}</span><span>${esc(m.material)} · ${esc(fmt(m.density))} g/cm³</span></div>
    <div class="kv"><span>${esc(t('mass.volume'))}</span><b>${esc(fmt(m.volume / 1000, 2))} cm³</b></div>
    <div class="kv"><span>${esc(t('mass.mass'))}</span><b>${esc(fmt(mass, 1))} g</b></div>
    <div class="kv"><span>${esc(t('mass.area'))}</span><span>${esc(fmt(m.area / 100, 1))} cm²</span></div>
    ${m.bbox ? `<div class="kv"><span>${esc(t('mass.bbox'))}</span><span>${m.bbox.size.map(v => esc(fmtFixed(v, 1))).join(' × ')} mm</span></div>` : ''}
    <p class="muted small">${esc(t('mass.note'))}</p>`;
  return html + '</div>';
}

// --- panel events

function panelValueOf(el) {
  return el.value;
}

function commitPanelInput(el) {
  const key = el.dataset.key;
  if (!key) return;
  let val = panelValueOf(el).trim();
  if (key === 'partname') {
    if (val && val !== S.doc.name) apply(PartDoc.setPartName(S.text, val));
    return;
  }
  const [kind, name] = [key.slice(0, key.indexOf(':')), key.slice(key.indexOf(':') + 1)];
  if (kind === 'param') {
    const p = S.doc.params.find(x => x.name === name);
    if (!p || val === p.expr.trim()) return;
    if (!val) { renderPanel(); return; }
    apply(PartDoc.setParam(S.text, name, val));
    return;
  }
  if (kind === 'prop') {
    if ((S.doc.props[name] || '').trim() !== val) apply(PartDoc.setProp(S.text, name, val));
    return;
  }
  if (kind !== 'field') return;
  // depth select: "custom value" shows a number input
  if (el.dataset.depth && val === '__value') val = '10';
  if (S.panelMode === 'create') {
    if (val === '__new') { askBodyName(v => { S.creating.values[name] = v; renderPanel(); }); return; }
    S.creating.values[name] = val;
    S.creating.error = null;
    if (name === 'op') S.creating.name = PartDoc.uniqueName(S.doc, { union: 'merge', subtract: 'carve', intersect: 'common' }[val] || 'combine');
    renderPanel();
    return;
  }
  const fname = S.selectedFeature;
  const f = featureByName(fname);
  if (!f) return;
  if (val === '__new') { askBodyName(v => apply(PartDoc.setField(S.text, fname, name, v))); return; }
  commitField(f, name, val);
}

function commitField(f, key, val) {
  const schema = fieldSchema(f.kind, key) || { type: 'text' };
  const old = f.fields[key];
  if (old !== undefined && val === old.trim()) return;
  if (old === undefined && (val === '' || (schema.optional && val === schema.def))) { renderPanel(); return; }
  if (val === '') {
    if (schema.optional) apply(PartDoc.removeField(S.text, f.name, key));
    else renderPanel();
    return;
  }
  if (old !== undefined && (schema.type === 'length' || schema.type === 'angle') && PartDoc.isPlainNumber(val) && !PartDoc.isPlainNumber(old)) {
    S.choice = { feature: f.name, key, val, old };
    renderPanel();
    return;
  }
  apply(PartDoc.setField(S.text, f.name, key, val));
}

function stepInput(el, dir, e) {
  const v = el.value.trim();
  if (!PartDoc.isPlainNumber(v)) return false;
  const step = e.shiftKey ? 10 : e.altKey ? 0.1 : 1;
  let n = Math.round((parseFloat(v) + dir * step) * 1000) / 1000;
  if (n < 0 && !/^param:/.test(el.dataset.key)) n = 0;
  el.value = String(n);
  commitPanelInput(el);
  return true;
}

function askBodyName(done) {
  openModal(`<h2>${esc(t('body.newTitle'))}</h2>
    <label class="mfield"><span>${esc(t('body.newName'))}</span><input id="body-name" value="body2"></label>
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
  tip.innerHTML = `<code>${esc(face.name)}</code><span>${esc(faceTypeLabel(face))}</span>`;
  tip.style.left = (x + 14) + 'px';
  tip.style.top = (y + 14) + 'px';
  tip.classList.remove('hidden');
}

function onPick(face, opts) {
  // a selection box of the field panel is waiting for a face
  if (S.activeSel && face) {
    const key = S.activeSel;
    const kind = S.panelMode === 'create' ? S.creating.kind : (featureByName(S.selectedFeature) || {}).kind;
    const schema = kind ? fieldSchema(kind, key) : null;
    if (schema && schema.type === 'face') {
      setSelectionValue(key, face.name);
      S.activeSel = null;
      S.selectedFaces = [face.name];
    } else if (schema && schema.type === 'edges') {
      S.pendingEdge.push(face.name);
      S.selectedFaces = S.pendingEdge.slice();
      if (S.pendingEdge.length === 2) {
        setSelectionValue(key, edgeBetween(S.pendingEdge[0], S.pendingEdge[1]));
        S.pendingEdge = [];
        S.activeSel = null;
      }
    }
    if (S.viewerReady) Viewer.setSelection(S.selectedFaces);
    renderPanel();
    renderSelCard();
    renderAgent();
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
  if (S.agentConnected && face) logAgent('notify', t('agent.log.selection', { sel: S.selectedFaces.join(', ') }));
  renderSelCard();
  renderStatus();
  renderTree();
  renderAgent();
  Editor.render();
  if (S.panelMode === 'measure') renderPanel();
}

function setSelectionValue(key, value) {
  if (S.panelMode === 'create') { S.creating.values[key] = value; S.creating.error = null; return; }
  const f = featureByName(S.selectedFeature);
  if (f) apply(PartDoc.setField(S.text, f.name, key, value));
}

function renderSelCard() {
  const card = $('#sel-card');
  const shown = S.model && S.model.ok ? S.model : S.lastGood;
  const faces = S.selectedFaces.map(n => shown && shown.faces.find(f => f.name === n)).filter(Boolean);
  if (!faces.length) { card.classList.add('hidden'); return; }
  card.innerHTML = `<div class="sel-head"><span>${esc(t('sel.title', { n: faces.length }))}</span>
      <button class="icon-btn" data-action="clear-selection" title="${esc(t('sel.clear'))}">${icon('close')}</button></div>` +
    faces.map(f => `<div class="sel-item"><div class="sel-name"><code>${esc(f.name)}</code>
      <button class="icon-btn" data-action="copy-name" data-name="${esc(f.name)}" title="${esc(t('sel.copy'))}">${icon('copy')}</button></div>
      <div class="muted small">${esc(faceTypeLabel(f))} · ${esc(t('sel.createdBy'))} <a href="#" data-action="tree-select" data-id="${esc(f.feature)}" class="mono">${esc(f.feature)}</a>${f.segment ? ` · ${esc(t('sel.fromSegment', { seg: f.segment }))}` : ''}</div></div>`).join('') +
    (faces.length === 2 ? `<div class="sel-measure">${esc(measureFaces(faces[0], faces[1]))}</div>` : '');
  card.classList.remove('hidden');
}

// ------------------------------------------------------------------ bottom: report & agent

function renderBottom() {
  if (S.screen !== 'work') return;
  const m = S.model;
  const nErr = m ? m.errors.length : 0, nWarn = m ? m.warnings.length : 0;
  $('#tab-report').innerHTML = `${esc(t('bottom.report'))}${nErr ? `<span class="badge err">${nErr}</span>` : nWarn ? `<span class="badge warn">${nWarn}</span>` : `<span class="badge ok">${icon('ok', 'tiny')}</span>`}`;
  $('#tab-agent').innerHTML = `${esc(t('bottom.agent'))}${S.proposal ? '<span class="badge ok">1</span>' : ''}`;
  $('#tab-report').classList.toggle('active', S.bottomTab === 'report');
  $('#tab-agent').classList.toggle('active', S.bottomTab === 'agent');
  $('#raw-toggle').classList.toggle('hidden', S.bottomTab !== 'report');
  $('#raw-toggle').classList.toggle('active', S.reportRaw);
  $('#work').classList.toggle('bottom-closed', !S.bottomOpen);
  if (S.bottomTab === 'report') renderReport(); else renderAgent();
}

function featureSummaryReport(info) {
  const d = info.data || {};
  if (info.status === 'error') return t('rep.failed');
  switch (info.kind) {
    case 'sketch': return t('rep.sketch', { n: d.segments });
    case 'extrude': return d.volume != null ? `+${fmt(d.volume / 1000, 2)} cm³` : '';
    case 'fillet': return t('rep.fillet', { r: fmt(d.radius) });
    case 'chamfer': return t('rep.chamfer', { n: d.edges, d: fmt(d.distance) });
    case 'hole': return t('rep.hole', { n: d.count, d: fmt(d.d) }) + (d.through ? ' ' + t('rep.through') : '');
    case 'combine': return `${t('enum.op.' + d.op)} : ${(d.tools || []).join(', ')} → ${d.target}`;
    default: return t('sum.notSimulated');
  }
}

function renderReport() {
  if (S.bottomTab !== 'report') return;
  const body = $('#bottom-body');
  const m = S.model;
  if (!m) { body.innerHTML = ''; return; }
  if (S.reportRaw) {
    body.innerHTML = `<pre class="raw-report">${esc(PartModel.reportText(m))}</pre><p class="muted small raw-note">${esc(t('rep.rawNote'))}</p>`;
    return;
  }
  let html;
  if (!m.ok) {
    html = `<div class="rep-head err">${icon('error')}<b>${esc(t('rep.failedTitle', { n: m.errors.length }))}</b><span class="muted">${esc(t('rep.staleNote', { rev: S.lastGood ? S.lastGood.revision : '—' }))}</span></div>
      <div class="rep-errors">${m.errors.map(e => `<button class="rep-error" data-action="goto-line" data-line="${e.line}" data-feature="${esc(e.feature || '')}">
        <span class="code">${esc(e.code)}</span><span class="loc">${esc(t('rep.line', { n: e.line + 1 }))}${e.feature && e.feature[0] !== '@' ? ` · <code>${esc(e.feature)}</code>` : ''}</span>
        <span class="msg">${esc(errorText(e))}</span>${hintText(e) ? `<span class="hint">${esc(t('rep.hint'))} ${esc(hintText(e))}</span>` : ''}</button>`).join('')}</div>`;
    body.innerHTML = html;
    return;
  }
  const mass = m.bodies.reduce((a, b) => a + b.mass, 0);
  html = `<div class="rep-head ok">${icon('ok')}<b>${esc(t('rep.okTitle'))}</b><span class="muted">${esc(t('rep.okMeta', { rev: m.revision, ms: fmt(m.time, 1) }))}</span></div>
    <div class="rep-grid">
      <div class="rep-col"><h4>${esc(t('rep.part'))}</h4>
        <div class="kv"><span>${esc(t('rep.bodies'))}</span><span>${m.bodies.length} ${m.bodies.length ? '(' + m.bodies.map(b => esc(b.name)).join(', ') + ')' : ''}</span></div>
        <div class="kv"><span>${esc(t('mass.volume'))}</span><span>${esc(fmt(m.volume / 1000, 2))} cm³</span></div>
        <div class="kv"><span>${esc(t('mass.mass'))}</span><span>${esc(fmt(mass, 1))} g (${esc(m.material)})</span></div>
        ${m.bbox ? `<div class="kv"><span>${esc(t('mass.bbox'))}</span><span>${m.bbox.size.map(v => esc(fmtFixed(v, 1))).join(' × ')} mm</span></div>` : ''}
      </div>
      <div class="rep-col wide"><h4>${esc(t('rep.features'))}</h4><table class="rep-table">${m.features.map(f => `
        <tr data-action="tree-select" data-id="${esc(f.name)}"><td>${f.status === 'ok' ? icon('ok', 'st-ok') : f.status === 'warn' ? icon('warn', 'st-warn') : icon('error', 'st-err')}</td>
        <td class="mono">${esc(f.name)}</td><td class="muted">${esc(t('kind.' + f.kind))}</td><td>${esc(featureSummaryReport(f))}</td></tr>`).join('')}</table></div>
      <div class="rep-col"><h4>${esc(t('rep.checks'))}</h4>
        <div class="check">${icon('ok', 'st-ok')}${esc(t('rep.watertight'))}</div>
        ${m.minWall ? `<div class="check">${m.minWall.value >= PartModel.MIN_WALL ? icon('ok', 'st-ok') : icon('warn', 'st-warn')}${esc(t('rep.minWall', { v: fmt(m.minWall.value, 1), min: fmt(PartModel.MIN_WALL, 1) }))}</div>` : ''}
        <div class="check muted">${icon('print', 'tiny')}${esc(t('rep.printLater'))}</div>
        <h4>${esc(t('rep.warnings'))}</h4>
        ${m.warnings.length ? m.warnings.map(w => `<div class="check">${icon('warn', 'st-warn')}${esc(t('warn.' + w.code, Object.assign({ feature: w.feature }, w.args)))}</div>`).join('') : `<div class="muted">${esc(t('rep.none'))}</div>`}
      </div>
    </div>`;
  body.innerHTML = html;
}

function logAgent(tool, detail) {
  S.agentLog.unshift({ time: nowTime(), tool, detail });
  S.agentLog = S.agentLog.slice(0, 8);
  if (S.bottomTab === 'agent') renderAgent();
}

function agentSeesText() {
  const lines = ['get_selection →', `  file:      ${S.fileName}`, `  revision:  ${S.revision}`];
  lines.push(`  feature:   ${S.selectedFeature && S.selectedFeature[0] !== '@' ? S.selectedFeature : (S.creating ? S.creating.name + ' (new, not in text yet)' : '—')}`);
  lines.push(`  faces:     [${S.selectedFaces.join(', ')}]`);
  if (S.model && !S.model.ok) lines.push(`  build:     failed (${S.model.errors.map(e => e.code).join(', ')})`);
  return lines.join('\n');
}

function renderAgent() {
  if (S.screen !== 'work' || S.bottomTab !== 'agent') return;
  const body = $('#bottom-body');
  let status;
  if (S.agentConnected) {
    status = `<div class="agent-status on"><span class="dot"></span><b>${esc(t('agent.connected'))}</b></div>
      <div class="kv"><span>${esc(t('agent.client'))}</span><span>Claude Code</span></div>
      <div class="kv"><span>${esc(t('agent.transport'))}</span><span>stdio · <code>oxcad-mcp</code></span></div>
      <div class="kv"><span>${esc(t('agent.rights'))}</span><span>${esc(t('agent.rightsValue'))}</span></div>
      <button class="btn small" data-action="agent-toggle">${esc(t('agent.disconnect'))}</button>`;
  } else {
    status = `<div class="agent-status off"><span class="dot"></span><b>${esc(t('agent.disconnected'))}</b></div>
      <p class="muted small">${esc(t('agent.howTo'))}</p><pre class="mini-code">"mcpServers": { "oxcad": { "command": "oxcad-mcp", "args": ["--stdio"] } }</pre>
      <button class="btn small" data-action="agent-toggle">${esc(t('agent.connectMock'))}</button>`;
  }
  let proposal;
  if (S.proposal) {
    proposal = `<div class="proposal"><div class="prop-title">${icon('agent', 'tiny')}<b>${esc(S.proposal.title)}</b></div>
      <p class="small">${esc(S.proposal.why)}</p>
      <pre class="diff">${S.proposal.diff.map(l => `<span class="${l[0] === '+' ? 'add' : 'ctx'}">${esc(l)}</span>`).join('\n')}</pre>
      <div class="choice-actions"><button class="btn small primary" data-action="prop-accept">${esc(t('prop.accept'))}</button>
      <button class="btn small" data-action="prop-reject">${esc(t('prop.reject'))}</button></div></div>`;
  } else proposal = `<p class="muted">${esc(t('prop.none'))}</p>`;
  body.innerHTML = `<div class="agent-grid">
    <div class="agent-col">${status}<p class="muted small note">${esc(t('agent.noChat'))}</p></div>
    <div class="agent-col"><h4>${esc(t('agent.sees'))}</h4><pre class="mini-code">${esc(agentSeesText())}</pre></div>
    <div class="agent-col"><h4>${esc(t('agent.proposal'))}</h4>${proposal}</div>
    <div class="agent-col"><h4>${esc(t('agent.log'))}</h4>${S.agentLog.length ? `<ul class="agent-log">${S.agentLog.map(l => `<li><span class="muted">${esc(l.time)}</span> <code>${esc(l.tool)}</code> ${esc(l.detail)}</li>`).join('')}</ul>` : `<p class="muted">${esc(t('agent.logEmpty'))}</p>`}</div>
  </div>`;
}

// --- simulated agent proposal (propose_edit over MCP)

function proposeRib() {
  if (!S.agentConnected) { toast(t('prop.needAgent'), 'err'); return; }
  if (!S.doc || !featureByName('base')) { toast(t('mock.needBracket'), 'err'); return; }
  if (featureByName('rib')) { toast(t('prop.already')); return; }
  const block = ribBlock(false);
  const res = PartDoc.insertBlock(S.text, block);
  S.proposal = {
    title: t('prop.ribTitle'),
    why: t('prop.ribWhy'),
    text: res.text,
    features: ['rib_profile', 'rib'],
    diff: [`@@ ${S.fileName} — ${t('prop.diffHead', { rev: S.revision })}`].concat(block.map(l => '+    ' + l)),
  };
  logAgent('propose_edit', t('prop.ribTitle'));
  S.bottomTab = 'agent';
  S.bottomOpen = true;
  renderAll();
}

function acceptProposal() {
  if (!S.proposal) return;
  const p = S.proposal;
  S.proposal = null;
  setText(p.text, { changed: [], source: 'agent' });
  logAgent('propose_edit', t('prop.accepted'));
  toast(t('prop.acceptedToast'), 'ok');
}

function rejectProposal() {
  S.proposal = null;
  logAgent('propose_edit', t('prop.rejected'));
  renderAll();
}

// ------------------------------------------------------------------ export

function openExport(format) {
  const m = S.model;
  if (!m || !m.ok) { toast(t('export.fixFirst'), 'err'); return; }
  if (!m.bodies.length) { toast(t('export.empty'), 'err'); return; }
  const remembered = (S.doc.props.export_bodies || '').trim();
  if (m.bodies.length === 1 || remembered === 'merge' || remembered === 'separate') {
    doExport(format, m.bodies.length === 1 ? 'merge' : remembered, m.bodies.length > 1);
    return;
  }
  const list = m.bodies.map(b => `<li><span class="swatch c${b.color % 4}"></span><code>${esc(b.name)}</code> <span class="muted">${esc(fmt(b.volume / 1000, 2))} cm³</span></li>`).join('');
  openModal(`
    <h2>${esc(t('export.title', { fmt: format }))}</h2>
    <p>${esc(t('export.many', { name: m.name, n: m.bodies.length }))}</p>
    <ul class="body-list">${list}</ul>
    <div class="mgroup-title">${esc(t('export.question'))}</div>
    <label class="choice"><input type="radio" name="exp-mode" value="merge" checked data-action="exp-mode">
      <div><b>${esc(t('export.merge'))}</b><span class="muted small">${esc(t('export.mergeExplain'))}</span></div></label>
    <label class="choice"><input type="radio" name="exp-mode" value="separate" data-action="exp-mode">
      <div><b>${esc(t('export.separate'))}</b><span class="muted small">${esc(t(format === '3MF' ? 'export.separateExplain3mf' : 'export.separateExplain', { base: S.fileName.replace(/\.part$/, '') }))}</span></div></label>
    <div class="mgroup-title">${esc(t('export.files'))}</div>
    <pre class="mini-code" id="exp-files"></pre>
    <label class="mfield inline"><span>${esc(t('export.quality'))}</span><select id="exp-quality">
      <option>${esc(t('export.q.fine'))}</option><option selected>${esc(t('export.q.normal'))}</option><option>${esc(t('export.q.coarse'))}</option></select></label>
    <label class="check-line"><input type="checkbox" id="exp-remember"> ${esc(t('export.remember'))} <code>export_bodies</code></label>
    <div class="modal-actions"><span class="spacer"></span>
      <button class="btn" data-action="modal-close">${esc(t('common.cancel'))}</button>
      <button class="btn primary" data-action="export-go" data-fmt="${format}">${esc(t('export.go'))}</button></div>`, 'modal-export');
  updateExportFiles(format);
}

function exportFiles(format, mode) {
  const base = S.fileName.replace(/\.part$/, '');
  const ext = format.toLowerCase();
  const dir = 'exports/';
  if (mode === 'merge') return [dir + base + '.' + ext];
  if (format === '3MF') return [dir + base + '.3mf  (' + t('export.objects', { n: S.model.bodies.length }) + ')', base + '.assembly'];
  return S.model.bodies.map(b => dir + base + '-' + b.name + '.' + ext).concat([base + '.assembly']);
}

function updateExportFiles(format) {
  const pre = $('#exp-files');
  if (!pre) return;
  const mode = ($$('input[name="exp-mode"]').find(r => r.checked) || {}).value || 'merge';
  pre.textContent = exportFiles(format, mode).join('\n');
}

function doExport(format, mode, remembered) {
  const files = exportFiles(format, mode);
  toast(t('export.done', { files: files.join(', '), dir: PROJECTS_DIR + '/' + S.projectName }) + (remembered ? ' ' + t('export.usedRemembered') : ''), 'ok');
  if (S.agentConnected) logAgent('notify', t('agent.log.export', { fmt: format }));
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
    ['save', t('menu.save'), 'Ctrl+S'],
    null,
    ['menu-export-stl', t('menu.exportStl')],
    ['menu-export-3mf', t('menu.export3mf')],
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
  ],
};

function toggleMenu(btn) {
  const menu = $('#drop-menu');
  const name = btn.dataset.menu;
  if (!menu.classList.contains('hidden') && menu.dataset.menu === name) { closeMenus(); return; }
  menu.dataset.menu = name;
  menu.innerHTML = (name === 'mock' ? `<div class="menu-note">${esc(t('mock.note'))}</div>` : '') + MENUS[name]().map(it => it
    ? `<button data-action="${it[0]}">${esc(it[1])}${it[2] ? `<kbd>${esc(it[2])}</kbd>` : ''}</button>`
    : '<div class="menu-sep"></div>').join('');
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

// ------------------------------------------------------------------ editor (text of the part)

const Editor = (() => {
  let ta, hl, gutter, timer = null, lastCaretLine = -1;
  const KW = new Set(PartDoc.KEYWORDS);
  const CONSTS = new Set(['XY', 'XZ', 'YZ', 'symmetric', 'one_side', 'two_sides', 'through', 'through_next', 'clearance', 'tap', 'heat_insert', 'auto', 'new', 'union', 'subtract', 'intersect', 'mm']);

  function highlight(line) {
    const [code, comment] = PartDoc.splitComment(line);
    let out = '';
    const re = /("(?:[^"\\]|\\.)*")|(\b\d+(?:\.\d+)?\b)|([A-Za-z_]\w*)|(\s+)|(.)/g;
    let m, prev = null;
    while ((m = re.exec(code))) {
      if (m[1]) out += `<span class="t-str">${esc(m[1])}</span>`;
      else if (m[2]) out += `<span class="t-num">${esc(m[2])}</span>`;
      else if (m[3]) {
        const w = m[3];
        const rest = code.slice(re.lastIndex);
        let cls = 't-id';
        if (/^\s*:/.test(rest) && !KW.has(w)) cls = 't-key';
        else if (prev && (PartDoc.FEATURE_KINDS.includes(prev) || prev === 'line')) cls = 't-name';
        else if (KW.has(w)) cls = 't-kw';
        else if (CONSTS.has(w)) cls = 't-const';
        else if (/^M\d/.test(w)) cls = 't-const';
        out += `<span class="${cls}">${esc(w)}</span>`;
        prev = w;
      } else if (m[4]) out += m[4];
      else { out += esc(m[5]); prev = null; }
    }
    if (comment) out += `<span class="t-com">${esc(comment)}</span>`;
    return out;
  }

  function init() {
    ta = $('#code-input');
    hl = $('#code-hl');
    gutter = $('#code-gutter');
    ta.addEventListener('input', () => {
      render();
      clearTimeout(timer);
      timer = setTimeout(() => setText(ta.value, { source: 'editor' }), 300);
    });
    ta.addEventListener('scroll', sync);
    ta.addEventListener('keydown', e => {
      if (e.key === 'Tab') {
        e.preventDefault();
        const s = ta.selectionStart, en = ta.selectionEnd;
        ta.setRangeText('    ', s, en, 'end');
        ta.dispatchEvent(new Event('input'));
      }
    });
    const caret = () => {
      const line = ta.value.slice(0, ta.selectionStart).split('\n').length - 1;
      if (line === lastCaretLine) return;
      lastCaretLine = line;
      if (!S.doc) return;
      const target = PartDoc.featureAtLine(S.doc, line);
      if (target && target !== S.selectedFeature && S.panelMode !== 'create') selectFeature(target, { fromEditor: true });
    };
    ta.addEventListener('click', caret);
    ta.addEventListener('keyup', e => { if (e.key.startsWith('Arrow') || e.key === 'PageUp' || e.key === 'PageDown') caret(); });
  }

  function sync() {
    hl.scrollTop = ta.scrollTop;
    hl.scrollLeft = ta.scrollLeft;
    gutter.scrollTop = ta.scrollTop;
  }

  function setValue(text, revealLine) {
    if (!ta) return;
    const st = ta.scrollTop, sl = ta.scrollLeft;
    ta.value = text;
    ta.scrollTop = st;
    ta.scrollLeft = sl;
    render();
    if (revealLine != null) reveal(revealLine);
  }

  function render() {
    if (!ta) return;
    const lines = ta.value.split('\n');
    let selRange = null;
    if (S.doc && S.selectedFeature) {
      const f = featureByName(S.selectedFeature);
      if (f) selRange = PartDoc.blockRange(S.doc, f);
      else if (S.selectedFeature === '@params' && S.doc.paramsStart >= 0) selRange = [S.doc.paramsStart, S.doc.paramsEnd];
    }
    const errLines = new Set(S.model ? S.model.errors.map(e => e.line) : []);
    const refs = S.selectedFaces;
    let html = '', gut = '';
    lines.forEach((l, i) => {
      const cls = ['cl'];
      if (selRange && i >= selRange[0] && i <= selRange[1]) cls.push('sel');
      if (S.flash.has(i)) cls.push('flash');
      if (errLines.has(i)) cls.push('err');
      if (refs.length && refs.some(r => l.includes(r))) cls.push('ref');
      html += `<div class="${cls.join(' ')}">${highlight(l) || ' '}</div>`;
      gut += `<div class="gl ${errLines.has(i) ? 'err' : ''}">${i + 1}</div>`;
    });
    hl.innerHTML = `<div class="code-hl-inner">${html}</div>`;
    gutter.innerHTML = `<div class="code-gutter-inner">${gut}</div>`;
    sync();
  }

  function reveal(line) {
    if (!ta) return;
    const lh = parseFloat(getComputedStyle(ta).lineHeight) || 19;
    const top = line * lh;
    if (top < ta.scrollTop + lh || top > ta.scrollTop + ta.clientHeight - 3 * lh) ta.scrollTop = Math.max(0, top - ta.clientHeight / 3);
    sync();
  }

  function gotoLine(line) {
    if (!S.showEditor) toggleEditor(true);
    reveal(line);
    const lines = ta.value.split('\n');
    let pos = 0;
    for (let i = 0; i < line && i < lines.length; i++) pos += lines[i].length + 1;
    ta.focus();
    ta.setSelectionRange(pos, pos + (lines[line] || '').length);
  }

  return { init, setValue, render, reveal, gotoLine, highlight };
})();

function toggleEditor(force) {
  S.showEditor = force !== undefined ? force : !S.showEditor;
  $('#work').classList.toggle('no-editor', !S.showEditor);
  renderTopbar();
  if (S.showEditor) Editor.render();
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
  renderCmdbar();
  if (S.screen === 'home') renderHome();
  else renderAll();
}

// ------------------------------------------------------------------ splitters

function initSplitters() {
  $$('[data-split]').forEach(sp => {
    sp.addEventListener('pointerdown', e => {
      e.preventDefault();
      sp.setPointerCapture(e.pointerId);
      const which = sp.dataset.split;
      const work = $('#work');
      const startX = e.clientX, startY = e.clientY;
      const cs = getComputedStyle(work);
      const startW = parseFloat(cs.getPropertyValue('--editor-w')) || 460;
      const startH = parseFloat(cs.getPropertyValue('--bottom-h')) || 190;
      const move = ev => {
        if (which === 'editor') work.style.setProperty('--editor-w', Math.max(280, Math.min(900, startW - (ev.clientX - startX))) + 'px');
        else work.style.setProperty('--bottom-h', Math.max(90, Math.min(600, startH - (ev.clientY - startY))) + 'px');
      };
      const up = () => { sp.removeEventListener('pointermove', move); sp.removeEventListener('pointerup', up); };
      sp.addEventListener('pointermove', move);
      sp.addEventListener('pointerup', up);
    });
  });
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
  'modal-close': () => closeModal(),
  'body-name-ok': () => {
    const v = ($('#body-name').value || '').trim().replace(/"/g, '');
    closeModal();
    if (v && S.onBodyName) S.onBodyName(`new "${v}"`);
    S.onBodyName = null;
  },
  'go-home': () => { closeMenus(); showScreen('home'); },
  'save': () => { closeMenus(); save(); },
  'undo': () => undo(),
  'redo': () => redo(),
  'toggle-editor': () => toggleEditor(),
  'theme': () => setTheme(S.theme === 'dark' ? 'light' : 'dark'),
  'lang': () => setLang(S.lang === 'fr' ? 'en' : 'fr'),
  'menu': el => toggleMenu(el),
  'tab': el => { S.tab = el.dataset.tab; renderCmdbar(); },
  'tool': el => onTool(el),
  'tree-select': (el, e) => {
    e.preventDefault();
    const id = el.dataset.id;
    // already selected: do not re-render, so a double click (rename) reaches the row
    if (id === S.selectedFeature && S.panelMode === 'feature' && id !== '@bodies') return;
    if (id === '@bodies') { S.expanded.has('@bodies') ? S.expanded.delete('@bodies') : S.expanded.add('@bodies'); }
    selectFeature(id);
  },
  'tree-toggle': (el, e) => {
    e.stopPropagation();
    const id = el.dataset.id;
    if (S.expanded.has(id)) S.expanded.delete(id); else S.expanded.add(id);
    renderTree();
  },
  'seg-select': el => {
    const sk = el.dataset.sketch, seg = el.dataset.seg;
    const users = S.doc.features.filter(x => x.kind === 'extrude' && (x.fields.profile || '').trim() === sk).map(x => x.name);
    S.selectedFaces = users.map(u => `${u}.side(${seg})`);
    if (S.viewerReady) Viewer.setSelection(S.selectedFaces);
    renderSelCard(); renderStatus(); renderAgent(); Editor.render();
  },
  'face-select': el => {
    S.selectedFaces = [el.dataset.face];
    if (S.viewerReady) Viewer.setSelection(S.selectedFaces);
    renderSelCard(); renderStatus(); renderAgent(); Editor.render();
  },
  'clear-selection': () => { S.selectedFaces = []; if (S.viewerReady) Viewer.setSelection([]); renderSelCard(); renderStatus(); renderTree(); renderAgent(); Editor.render(); },
  'copy-name': el => {
    const name = el.dataset.name;
    if (navigator.clipboard) navigator.clipboard.writeText(name).then(() => toast(t('sel.copied', { name }), 'ok'), () => toast(name));
    else toast(name);
  },
  'ctx-edit': el => { closeMenus(); selectFeature(el.dataset.id); },
  'ctx-text': el => { closeMenus(); const f = featureByName(el.dataset.id); if (f) Editor.gotoLine(f.start); },
  'ctx-rename': el => { closeMenus(); startRename(el.dataset.id); },
  'ctx-delete': el => { closeMenus(); deleteFeature(el.dataset.id); },
  'activate-sel': el => {
    const k = el.dataset.key;
    S.activeSel = S.activeSel === k ? null : k;
    S.pendingEdge = [];
    renderPanel();
  },
  'choice-param': () => { const c = S.choice; S.choice = null; apply(PartDoc.setParam(S.text, c.old.trim(), c.val)); },
  'choice-fixed': () => { const c = S.choice; S.choice = null; apply(PartDoc.setField(S.text, c.feature, c.key, c.val)); },
  'choice-cancel': () => { S.choice = null; renderPanel(); },
  'add-param': () => {
    let k = 1;
    while (S.doc.params.some(p => p.name === 'p' + k)) k++;
    apply(PartDoc.insertParam(S.text, 'p' + k, '10'));
  },
  'create-ok': () => createOk(),
  'create-cancel': () => { S.creating = null; S.activeSel = null; S.panelMode = 'none'; renderPanel(); renderAgent(); },
  'panel-close': () => { S.panelMode = S.selectedFeature ? 'feature' : 'none'; renderPanel(); },
  'view': el => {
    const v = el.dataset.view;
    if (!S.viewerReady) return;
    if (v === 'fit') Viewer.fit();
    else if (v === 'edges') { Viewer.setEdges(!Viewer.getEdges()); el.classList.toggle('active', Viewer.getEdges()); }
    else Viewer.setView(v);
  },
  'bottom-tab': el => { S.bottomTab = el.dataset.tab; S.bottomOpen = true; renderBottom(); },
  'bottom-toggle': () => { S.bottomOpen = !S.bottomOpen; renderBottom(); },
  'raw-toggle': () => { S.reportRaw = !S.reportRaw; renderBottom(); },
  'open-agent': () => { S.bottomTab = 'agent'; S.bottomOpen = true; renderBottom(); },
  'open-report': () => { S.bottomTab = 'report'; S.bottomOpen = true; renderBottom(); },
  'goto-line': el => {
    const line = Number(el.dataset.line);
    const f = el.dataset.feature;
    if (f && f[0] !== '@' && featureByName(f)) selectFeature(f, { fromEditor: true });
    Editor.gotoLine(line);
  },
  'agent-toggle': () => {
    closeMenus();
    S.agentConnected = !S.agentConnected;
    if (!S.agentConnected) S.proposal = null;
    else logAgent('initialize', 'Claude Code — oxcad-mcp (stdio)');
    renderAll();
  },
  'prop-accept': () => acceptProposal(),
  'prop-reject': () => rejectProposal(),
  'mock-propose': () => { closeMenus(); proposeRib(); },
  'mock-separate': () => {
    closeMenus();
    if (!featureByName('base')) { toast(t('mock.needBracket'), 'err'); return; }
    S.proposal = null;
    if (!featureByName('rib')) {
      const res = PartDoc.insertBlock(S.text, ribBlock(true));
      setText(res.text, { changed: res.changed });
    } else {
      apply(PartDoc.setField(S.text, 'rib', 'body', 'new "rib"'));
    }
    S.tab = 'export';
    renderCmdbar();
    openExport('STL');
  },
  'mock-error': () => {
    closeMenus();
    if (!featureByName('inner_round')) { toast(t('mock.needBracket'), 'err'); return; }
    apply(PartDoc.setField(S.text, 'inner_round', 'radius', '50'));
    S.bottomTab = 'report';
    S.bottomOpen = true;
    renderBottom();
  },
  'mock-load-bracket': () => { closeMenus(); openBracket(); },
  'menu-export-stl': () => { closeMenus(); openExport('STL'); },
  'menu-export-3mf': () => { closeMenus(); openExport('3MF'); },
  'export-go': el => {
    const mode = ($$('input[name="exp-mode"]').find(r => r.checked) || {}).value || 'merge';
    const remember = $('#exp-remember').checked;
    const format = el.dataset.fmt;
    closeModal();
    if (remember) apply(PartDoc.setProp(S.text, 'export_bodies', mode));
    doExport(format, mode, false);
  },
  'exp-mode': () => { const b = $('[data-action="export-go"]'); if (b) updateExportFiles(b.dataset.fmt); },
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

  // right click on a tree row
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
    if (e.target.tagName === 'SELECT') commitPanelInput(e.target);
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
    if (el.tagName !== 'INPUT' || !el.dataset.key || !el.isConnected) return;
    // keep the typed value right away (the OK button may be the next click)...
    if (S.panelMode === 'create' && S.creating && el.dataset.key.startsWith('field:')) {
      S.creating.values[el.dataset.key.slice(6)] = el.value.trim();
    }
    // ...but re-render later, so the clicked button still exists when the click lands
    setTimeout(() => { if (el.isConnected) commitPanelInput(el); }, 120);
  });

  // export dialog radio buttons and modal keyboard
  document.addEventListener('change', e => {
    if (e.target.name === 'exp-mode') ACTIONS['exp-mode']();
    if (e.target.name === 'np-where') {
      const p = $('#np-project');
      if (p) p.classList.remove('invalid');
    }
  });

  document.addEventListener('keydown', e => {
    const tag = (e.target.tagName || '').toLowerCase();
    const inField = (tag === 'input' || tag === 'select') || (tag === 'textarea' && e.target.id !== 'code-input');
    const inEditor = e.target.id === 'code-input';
    const mod = e.ctrlKey || e.metaKey;
    if (e.key === 'Escape') {
      if (isModalOpen()) { closeModal(); return; }
      closeMenus();
      if (S.activeSel) { S.activeSel = null; S.pendingEdge = []; renderPanel(); return; }
      if (S.panelMode === 'create') { ACTIONS['create-cancel'](); return; }
      if (!inField) ACTIONS['clear-selection']();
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
    if (mod && e.key.toLowerCase() === 's') { e.preventDefault(); save(); return; }
    if (mod && e.key.toLowerCase() === 'e') { e.preventDefault(); toggleEditor(); return; }
    if (mod && e.key.toLowerCase() === 'n') { e.preventDefault(); openNewPartDialog(); return; }
    if (inField || inEditor || mod) return;
    if (e.key === 'f' || e.key === 'F') { if (S.viewerReady) Viewer.fit(); }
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
  } catch (e) { /* ignore */ }
  S.showEditor = window.innerWidth >= 1500;
  $('#work').classList.toggle('no-editor', !S.showEditor);
  Editor.init();
  bindEvents();
  initSplitters();
  setLang(S.lang);
  showScreen('home');
  // direct link to the modelling screen: index.html#bracket
  if (location.hash === '#bracket') openBracket();
}

document.addEventListener('DOMContentLoaded', start);
