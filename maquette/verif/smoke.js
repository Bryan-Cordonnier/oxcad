// Smoke test of the Oxcad mock-up without a browser: fake DOM, all scripts
// loaded in one VM context, scenarios played, visible text checked for
// leaks of the part text (references, field names, internal names).
// Usage (from the repository root):  node maquette/verif/smoke.js maquette fr
//                                    node maquette/verif/smoke.js maquette en
// Not run by its authors (node was not allowed on their machine, v2, v3 nor v4): to run first.
'use strict';
const fs = require('fs');
const vm = require('vm');
const path = require('path');

const DIR = process.argv[2] || 'maquette';
const LANG = process.argv[3] || 'fr';
const shown = []; // every visible string produced (html, text, titles, toasts)
const errors = [];

function makeClassList() {
  const s = new Set();
  return {
    add: (...c) => c.forEach(x => s.add(x)),
    remove: (...c) => c.forEach(x => s.delete(x)),
    toggle: (c, f) => { if (f === undefined) f = !s.has(c); if (f) s.add(c); else s.delete(c); return f; },
    contains: c => s.has(c),
  };
}
function makeEl(name) {
  let html = '', text = '', title = '';
  const listeners = {};
  return {
    _name: name, _listeners: listeners, dataset: {}, value: '', style: { setProperty() {} }, classList: makeClassList(),
    isConnected: true, tagName: 'DIV',
    get innerHTML() { return html; }, set innerHTML(v) { html = String(v); shown.push(['html', name, html]); },
    get textContent() { return text; }, set textContent(v) { text = String(v); shown.push(['text', name, text]); },
    get title() { return title; }, set title(v) { title = String(v); shown.push(['text', name + '@title', title]); },
    set className(v) {},
    addEventListener(type, fn) { (listeners[type] = listeners[type] || []).push(fn); },
    querySelector() { return null; }, querySelectorAll() { return []; },
    contains() { return false; }, focus() {}, select() {}, blur() {}, remove() {}, appendChild() {},
    getBoundingClientRect() { return { bottom: 0, right: 0, left: 0, top: 0 }; },
    closest() { return null; },
  };
}
const cache = {};
const docListeners = {};
const document = {
  querySelector: sel => (cache[sel] = cache[sel] || makeEl(sel)),
  querySelectorAll: () => [],
  createElement: () => makeEl('created'),
  addEventListener: (type, fn) => { (docListeners[type] = docListeners[type] || []).push(fn); },
  activeElement: null,
  body: makeEl('body'),
  documentElement: makeEl('html'),
};
const store = { 'oxcad-mock-lang': LANG };
const ctx = {
  document, window: { innerWidth: 1600 }, console,
  localStorage: { getItem: k => store[k] || null, setItem: (k, v) => { store[k] = v; } },
  location: { hash: '#bracket' }, CSS: { escape: s => s }, navigator: {},
  performance: { now: () => Date.now() }, setTimeout: () => 0, clearTimeout() {},
};
vm.createContext(ctx);
for (const f of ['i18n.js', 'partdoc.js', 'model.js', 'viewer.js', 'app.js']) {
  vm.runInContext(fs.readFileSync(path.join(DIR, f), 'utf8'), ctx, { filename: f });
}
const run = (label, code) => {
  try { return vm.runInContext(code, ctx); }
  catch (e) { errors.push(`${label}: ${e.stack}`); return undefined; }
};
const check = (label, cond) => { if (!cond) errors.push('FAILED: ' + label); };
const FR = LANG === 'fr';

docListeners.DOMContentLoaded.forEach(fn => fn());
check('bracket opened', run('open', 'S.screen === "work" && S.model.ok'));
check('volume about 10.73 cm3', Math.abs(run('vol', 'S.model.volume') / 1000 - 10.73) < 0.05);
const bores = run('bores', 'S.model.faces.filter(f => f.type === "bore").map(f => [f.name, f.center.map(v => Math.round(v * 100) / 100)])');
console.log('hole centers:', JSON.stringify(bores));
check('leg hole at x = 27 (middle)', bores && bores.some(b => b[0] === 'leg_holes.bore[0]' && Math.abs(b[1][0] - 27) < 1e-6));
check('wall hole at z = 27 (middle)', bores && bores.some(b => b[0] === 'wall_holes.bore[0]' && Math.abs(b[1][2] - 27) < 1e-6));

const input = (key, value) => `({ dataset: { key: ${JSON.stringify(key)} }, value: ${JSON.stringify(value)}, tagName: 'INPUT', type: 'text', classList: { contains: () => false } })`;
const select = (key, value) => `({ dataset: { key: ${JSON.stringify(key)} }, value: ${JSON.stringify(value)}, tagName: 'SELECT', classList: { contains: () => false } })`;

// every feature and page of the panel
run('select all', `for (const f of S.doc.features) selectFeature(f.name);
  for (const id of ['@params', '@part', '@bodies', '@body:main']) selectFeature(id); 1`);
check('names', run('names', 'S.doc.features.map(displayName).join("|")') ===
  (FR ? 'Esquisse 1|Extrusion 1|Congé 1|Congé 2|Trous 1|Trous 2|Chanfrein 1' : 'Sketch 1|Extrude 1|Fillet 1|Fillet 2|Holes 1|Holes 2|Chamfer 1'));

// linked value -> choice -> change the parameter everywhere, then undo
run('radius 8', `selectFeature('inner_round'); commitPanelInput(${input('field:radius', '8')}); renderPanel(); 1`);
check('choice asked for a linked value', run('c', 'S.choice && S.choice.key === "radius"'));
run('choice param', `ACTIONS['choice-param'](); 1`);
check('param changed', run('p', '/inner_r = 8/.test(S.text) && S.model.ok'));
run('undo', 'undo(); 1');
check('undo back to 6', run('u', '/inner_r = 6/.test(S.text)'));
run('same', `selectFeature('inner_round'); commitPanelInput(${input('field:radius', '6')}); 1`);
check('same value: no choice, no change', run('s', '!S.choice && S.history.length === 0'));
run('outer 12', `selectFeature('outer_round'); commitPanelInput(${input('field:radius', '12')}); renderPanel(); ACTIONS['choice-fixed'](); 1`);
check('computed replaced', run('o', '/radius: 12/.test(S.text) && S.model.ok'));
run('comma', `selectFeature('soft_edges'); commitPanelInput(${input('field:distance', '0,8')}); 1`);
check('decimal comma accepted', run('d', '/distance: 0.8/.test(S.text)'));
run('pt', `selectFeature('leg_holes'); commitPanelInput(${input('pt:0:0', '5')}); 1`);
check('hole moved', run('h', '/at: \\[\\(5, -8\\), \\(0, 8\\)\\]/.test(S.text) && S.model.ok'));
run('pt add', `ACTIONS['pt-add'](); ACTIONS['pt-del']({ dataset: { i: '2' } }); 1`);
check('hole add/del', run('h2', '/at: \\[\\(5, -8\\), \\(0, 8\\)\\]/.test(S.text)'));
run('fit', `commitPanelInput(${select('field:fit', 'tap')}); 1`);
check('fit tap', run('f', '/fit: tap/.test(S.text)'));
run('dir', `selectFeature('base'); commitPanelInput(${select('field:direction', 'one_side')}); 1`);
check('default direction removes the line', run('dd', '!/direction:/.test(S.text) && S.model.ok'));
run('undo2', 'undo(); 1');
run('error', `ACTIONS['mock-error'](); renderAll(); 1`);
check('error state', run('e', '!S.model.ok && S.model.errors[0].code === "E0507"'));
run('undo3', 'undo(); 1');
check('back to ok', run('e2', 'S.model.ok'));
run('rename', `commitRename({ dataset: { old: 'inner_round' }, value: 'Congé intérieur' }); 1`);
check('label written', run('l', 'displayName(featureByName("inner_round")) === "Congé intérieur"'));
run('rename2', `commitRename({ dataset: { old: 'inner_round' }, value: ${JSON.stringify(FR ? 'Congé 1' : 'Fillet 1')} }); 1`);
check('label removed', run('l2', '!featureByName("inner_round").fields.label'));
run('del base', `deleteFeature('base'); closeModal(); 1`);
check('base kept', run('b', '!!featureByName("base")'));
run('del chamfer', `deleteFeature('soft_edges'); 1`);
check('chamfer deleted', run('c2', '!featureByName("soft_edges") && S.model.ok'));
run('undo4', 'undo(); 1');
run('params', `selectFeature('@params'); commitPanelInput(${input('param:leg', '60')}); commitPanelInput(${input('pname:leg', 'Longueur')}); ACTIONS['add-param'](); renderPanel(); 1`);
check('param edited', run('pe', '/leg = 60/.test(S.text) && /\\/\\/ Longueur/.test(S.text) && S.doc.params.length === 5 && S.model.ok'));
run('part', `selectFeature('@part'); commitPanelInput(${select('prop:material', 'PLA')}); commitPanelInput(${select('prop:export_bodies', 'separate')}); commitPanelInput(${select('prop:export_bodies', 'ask')}); 1`);
check('part props', run('pp', '/material: PLA/.test(S.text) && !/export_bodies/.test(S.text)'));
run('new fillet', `startCreate('fillet'); onPick({ name: 'base.side(a)' }); onPick({ name: 'base.side(b)' }); renderPanel(); createOk(); 1`);
check('fillet created', run('nf', '!!featureByName("fillet1") && S.model.ok && displayName(featureByName("fillet1")) === ' + JSON.stringify(FR ? 'Congé 3' : 'Fillet 3')));
run('new hole', `startCreate('hole'); onPick({ name: 'base.side(b)' }); commitPanelInput(${input('field:diameter', '3')}); renderPanel(); createOk(); 1`);
check('hole created', run('nh', '!!featureByName("hole1") && S.model.ok'));
run('bad pick', `startCreate('hole'); onPick({ name: 'inner_round.face' }); cancelCreate(); 1`);
run('new extrude', `startCreate('extrude'); renderPanel(); createOk(); 1`);
check('extrude created', run('ne', '!!featureByName("extrude1")'));
run('undo5', 'undo(); 1');
run('propose', `ACTIONS['mock-propose'](); renderAll(); ACTIONS['prop-accept'](); 1`);
check('rib accepted', run('r', '!!featureByName("rib") && S.model.ok'));
run('separate', `ACTIONS['mock-separate'](); 1`);
check('two bodies', run('2b', 'S.model.bodies.length === 2'));
run('export go', `ACTIONS['export-go']({ dataset: { fmt: 'STL' } }); openExport('3MF'); 1`);
check('export choice kept', run('ek', '/export_bodies: merge/.test(S.text)'));
run('combine', `startCreate('combine', { op: 'union' }); renderPanel(); commitPanelInput(${select('field:op', 'subtract')}); createOk(); 1`);
check('combine created', run('cb', '!!featureByName("carve1")'));
run('bodies', `selectFeature('@bodies'); selectFeature('@body:Renfort'); 1`);
run('measure', `S.panelMode = 'measure'; renderPanel(); onPick({ name: 'base.side(a)' }); onPick({ name: 'base.side(c)' }); renderPanel(); 1`);
run('props', `openProps(); renderStatus(); 1`);
run('select faces', `S.panelMode = 'none'; onPick({ name: 'base.side(c)' }); onPick({ name: 'leg_holes.bore[0]' }, { add: true }); onHover(S.model.faces[0], 1, 1); 1`);
run('menus', `toggleMenu({ dataset: { menu: 'file' }, getBoundingClientRect: () => ({ bottom: 0, right: 0, left: 0 }) }); toggleMenu({ dataset: { menu: 'mock' }, getBoundingClientRect: () => ({ bottom: 0, right: 0, left: 0 }) }); showContextMenu('base', 0, 0); 1`);
run('lang', `setLang(S.lang === 'fr' ? 'en' : 'fr'); setLang(${JSON.stringify(LANG)}); 1`);
run('new part', `openNewPartDialog(); document.querySelector('#np-name').value = 'Support'; createPart(true); 1`);
check('empty part ok', run('ep', 'S.model.ok && S.model.faces.length === 0'));
// v4: action bar levels (tools > sketch > sketch tool; settings of one feature), palette, assistant
const q = s => JSON.stringify(s);
const barTools = 'document.querySelector("#bar-tools").innerHTML';
const barNav = 'document.querySelector("#bar-nav").innerHTML';
const panelHtml = 'document.querySelector("#panel").innerHTML';
run('reopen', 'openBracket(); 1');
check('home level: tools drawn, no settings', run('bh', `barLevel() === "home" && ${barTools}.includes('data-tool="fillet"') && ${panelHtml} === ""`));
check('home level: no drawing tools', run('bh2', `!${barTools}.includes('data-tool="line"')`));
run('sketch', `runTool('sketch'); 1`);
check('sketch level: only sketch tools + back link', run('sk', `barLevel() === "sketch" && ${barTools}.includes('data-tool="line"') && !${barTools}.includes('data-tool="fillet"') && ${barTools}.includes('sketch-finish') && ${barNav}.includes('bar-back')`));
run('sketch tool', `runTool('line'); 1`);
check('sketch tool level: its settings + ok', run('st', `barLevel() === "stool" && ${barTools}.includes('stool-ok')`));
run('sketch tool back', 'barBack(); 1');
check('back to the sketch', run('sb', 'barLevel() === "sketch"'));
for (const id of ['rect', 'circle', 'arc', 'dim', 'constraints']) {
  run('sketch tool ' + id, `runTool('${id}'); ACTIONS['sketch-relation']({ dataset: { rel: 'tangent' } }); ACTIONS['stool-ok'](); 1`);
}
run('sketch back', 'barBack(); 1');
check('back to the tools', run('sh', 'barLevel() === "home" && !S.sketch'));
run('edit sketch', `startSketch('profile'); 1`);
check('existing sketch opened', run('se', 'barLevel() === "sketch" && S.sketch.feature === "profile"'));
run('finish sketch', `ACTIONS['sketch-finish'](); 1`);
// a feature: only its settings, ✓ ✗ at the bottom, its selection box active at once
run('open fillet', `selectFeature('inner_round'); 1`);
check('edit level: settings only', run('ef', `barLevel() === "edit" && ${barTools} === "" && ${panelHtml}.includes('edit-done') && S.activeSel === "edges"`));
run('pick edge', `onPick({ name: 'base.side(c)' }); onPick({ name: 'base.side(c)' }); onPick({ name: 'base.side(d)' }); 1`);
check('clicks fill the active box, it stays active', run('pe2', 'S.activeSel === "edges" && S.pendingEdge.length === 0 && S.model.ok && /edge_between\\(base\\.side\\(c\\), base\\.side\\(d\\)\\)/.test(S.text)'));
run('measure over', `runTool('measure'); 1`);
check('measure over a feature: back link to it', run('mo', `S.panelMode === "measure" && S.returnTo === "inner_round" && ${barNav}.includes(${q(FR ? 'Congé 1' : 'Fillet 1')})`));
run('measure back', 'barBack(); 1');
check('back to the feature', run('mb', 'S.panelMode === "feature" && S.selectedFeature === "inner_round"'));
run('feature back', 'barBack(); 1');
check('feature closed: tools again', run('fb', 'barLevel() === "home" && S.panelMode === "none" && !S.activeSel'));
run('props alone', `openProps(); barBack(); 1`);
check('properties closed: tools', run('pa', 'barLevel() === "home" && !S.returnTo'));
// a new feature from a sketch: back goes to the sketch
run('create in sketch', `runTool('sketch'); runTool('hole'); 1`);
check('create from a sketch: back link to it', run('cs', `barLevel() === "edit" && S.activeSel === "face" && ${barNav}.includes(${q(FR ? 'Esquisse' : 'Sketch')})`));
run('cancel create', 'barBack(); barBack(); 1');
check('create dropped, sketch left', run('cc', 'barLevel() === "home" && !S.creating && !S.sketch'));
// tool search
run('palette', `openPalette(); S.palette.q = ${q(FR ? 'conge' : 'fillet')}; renderPalette(); 1`);
check('palette finds the fillet first', run('pf', 'S.palette.items.length >= 1 && S.palette.items[0].id === "fillet"'));
run('palette run', 'runPaletteItem(0); 1');
check('palette started the fillet', run('pr', '!S.palette && S.panelMode === "create" && S.creating.kind === "fillet"'));
run('palette params', `cancelCreate(); openPalette(); S.palette.q = 'zzzz'; renderPalette(); closePalette();
  openPalette(); renderPalette(); runPaletteItem(S.palette.items.findIndex(i => i.cmd === 'params')); 1`);
check('palette opened the parameters', run('pp2', 'S.selectedFeature === "@params" && S.panelMode === "feature"'));
run('close params', 'barBack(); 1');
// tree: double click = modify, never rename (v3 bug)
const dbl = id => `document.querySelector('#tree')._listeners.dblclick.forEach(fn => fn({ target: { closest: s => s === '[data-ctx]' ? { dataset: { ctx: '${id}' } } : null }, preventDefault() {} }))`;
run('dblclick', `${dbl('leg_holes')}; ${dbl('leg_holes')}; 1`);
check('double click opens, does not rename', run('dc', 'S.renaming === null && S.panelMode === "feature" && S.selectedFeature === "leg_holes" && S.activeSel === "face"'));
run('F2 still renames', `S.renaming = null; startRename('leg_holes'); S.renaming = null; barBack(); 1`);
// material, changed from the tree
run('material', `showMaterialMenu(document.querySelector('[data-action="material-menu"]')); ACTIONS['set-material']({ dataset: { mat: 'PLA' } }); 1`);
check('material changed', run('mt', '/material: PLA/.test(S.text) && S.model.ok'));
// assistant: the chat example adds the fillet, then follow mode
run('assist chat', `setAssistMode('chat'); ACTIONS['assist-suggest'](); assistAnswer(t('assist.example')); 1`);
check('assistant added the fillet', run('as', 'S.model.ok && S.doc.features.filter(f => f.kind === "fillet").length === 3 && S.assist.msgs.length === 2 && S.flash === "fillet1" && !S.assist.busy'));
check('new fillet in the tree', run('at', `document.querySelector("#tree").innerHTML.includes(${q(FR ? 'Congé 3' : 'Fillet 3')})`));
run('assist again', `assistSend(${q(FR ? 'ajoute un congé' : 'add a fillet')}); assistAnswer(${q(FR ? 'ajoute un congé' : 'add a fillet')}); assistSend('hello'); assistAnswer('hello'); 1`);
check('no second fillet', run('a2', 'S.doc.features.filter(f => f.kind === "fillet").length === 3 && S.assist.msgs.length === 6'));
run('assist follow', `setAssistMode('follow'); ACTIONS['assist-play'](); ACTIONS['assist-stop'](); ACTIONS['assist-toggle'](); ACTIONS['assist-toggle'](); 1`);
check('follow lines', run('fl', 'S.assist.log.some(l => l.key === "added") && S.assist.log.some(l => l.key === "stopped") && S.assist.open && !S.assist.busy'));
run('assist offline', `ACTIONS['agent-toggle'](); setAssistMode('chat'); assistSend('test'); ACTIONS['agent-toggle'](); undo(); 1`);
check('undo removes the fillet', run('au', 'S.doc.features.filter(f => f.kind === "fillet").length === 2'));
// Oxcad settings, folding of the left column
run('settings', `ACTIONS['app-settings'](); document.querySelector('#set-theme').value = 'light'; ACTIONS['settings-ok'](); setTheme('dark'); ACTIONS['tree-collapse'](); ACTIONS['tree-collapse'](); 1`);
check('column open again', run('tr', '!S.treeCollapsed'));
// ✓ / ✗ of an existing feature (v3, unchanged)
run('revert', `selectFeature('inner_round'); setFieldValue('radius', '7'); ACTIONS['edit-revert'](); 1`);
check('✗ restores the feature', run('rv', '/radius: inner_r\\s*\\n/.test(S.text) && S.panelMode === "none" && S.model.ok'));
run('done', `selectFeature('soft_edges'); setFieldValue('distance', '0.7'); ACTIONS['edit-done'](); 1`);
check('✓ keeps the change', run('dn', '/distance: 0.7/.test(S.text) && S.panelMode === "none"'));

run('home', `showScreen('home'); ACTIONS['toggle-project']({ dataset: { id: 'bracket' } }); 1`);

// ------------------------------------------------------------ visible text checks
function visibleParts(kind, s) {
  if (kind === 'text') return [s];
  const out = [];
  let m;
  const attr = /\b(title|placeholder)="([^"]*)"/g;
  while ((m = attr.exec(s))) out.push(m[2]);
  const inp = /<input[^>]*\bvalue="([^"]*)"/g;
  while ((m = inp.exec(s))) out.push(m[1]);
  out.push(s.replace(/<[^>]*>/g, ' '));
  return out;
}
const FORBIDDEN = [
  /edge_between/, /\.side\(/, /\.edges\(/, /\bbore\[/, /\binner_r\b/, /\b(inner|outer)_round\b/, /\b(leg|wall)_holes\b/,
  /\bsoft_edges\b/, /\bfillet1\b/, /\bhole1\b/, /\bextrude1\b/, /\bcarve1\b/, /\brib(_profile)?\b/, /\bbase\b/, /\bprofile\b/,
  /\bexport_bodies\b/, /\bE0\d{3}\b/, /\bW0\d{3}\b/, /\b(one_side|two_sides|through_next|heat_insert|clearance)\b/,
  /\bmain\b/, /\{\w+\}/, /\bparams\s*\{/, /\bradius:/, /\.part\b/, /\bpart "/, /\bundefined\b/, /\bNaN\b/, /\[object /,
  /\b(err|field|enum|tool|face|edge|kind|auto|grp|props|status|sel|create|export|view|part|params|tree|menu|mock|top|home|new|toast|measure|points|choice|hole|sketch|agent|prop|bodies|body|plane|facetype|ref|param|panel|chip|ctx|del|sum|tab|warn|hint|common|date|edit|sk|assist|log|bar|palette|ok|settings)\.[a-zA-Z0-9_]+/,
];
const leaks = new Map();
for (const [kind, name, s] of shown) {
  for (const part of visibleParts(kind, s)) {
    for (const re of FORBIDDEN) {
      const m = re.exec(part);
      if (m) {
        const k = re + ' in ' + name;
        if (!leaks.has(k)) leaks.set(k, part.replace(/\s+/g, ' ').slice(Math.max(0, m.index - 60), m.index + 60));
      }
    }
  }
}
for (const [k, v] of leaks) errors.push(`LEAK ${k}: …${v}…`);

console.log(`${LANG}: ${shown.length} renders checked`);
if (errors.length) { console.log(errors.join('\n')); process.exit(1); }
console.log('OK: no exception, no leak, all checks passed');
