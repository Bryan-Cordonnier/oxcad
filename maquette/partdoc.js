// Oxcad mock-up — part text model.
//
// The text is the single source of truth (ETUDE-ARCHITECTURE.md §2.8):
// the UI never keeps its own copy of the model. Every UI action is a small,
// targeted edit command on the text (setField, setParam, insertBlock,
// renameFeature, removeFeature), then the text is parsed again.
// Edits replace one token where possible so the diff stays one line long.
'use strict';

const PartDoc = (() => {
  const FEATURE_KINDS = ['sketch', 'extrude', 'cut', 'revolve', 'fillet', 'chamfer', 'hole', 'combine', 'shell', 'pattern'];
  const KEYWORDS = new Set(['part', 'params', 'path', 'line', 'start', 'close', 'to', ...FEATURE_KINDS]);
  const FIELD_RE = /^(\s*)(\w+)(\s*:\s*)(.*?)(\s*)(\/\/.*)?$/;
  const PARAM_RE = /^(\s*)(\w+)(\s*=\s*)(.*?)(\s*)(\/\/.*)?$/;
  const NAME_RE = /^[A-Za-z_]\w*$/;

  const hasOwn = (obj, key) => Object.prototype.hasOwnProperty.call(obj, key);

  // Splits a line into [code, comment]. "//" inside a string is not a comment.
  function splitComment(line) {
    let inStr = false;
    for (let i = 0; i < line.length; i++) {
      const ch = line[i];
      if (ch === '"') inStr = !inStr;
      else if (!inStr && ch === '/' && line[i + 1] === '/') return [line.slice(0, i), line.slice(i)];
    }
    return [line, ''];
  }

  function countBraces(code) {
    let open = 0, close = 0, inStr = false;
    for (const ch of code) {
      if (ch === '"') inStr = !inStr;
      else if (!inStr && ch === '{') open++;
      else if (!inStr && ch === '}') close++;
    }
    return [open, close];
  }

  // ---------------------------------------------------------------- parsing

  function parse(text) {
    const lines = text.split('\n');
    const doc = {
      lines, name: null, props: {}, propLines: {}, params: [], features: [], errors: [],
      partStart: -1, partEnd: -1, paramsStart: -1, paramsEnd: -1,
    };
    const err = (line, code, args) => doc.errors.push({ line, code, args: args || {} });
    let depth = 0, cur = null, inParams = false;

    for (let i = 0; i < lines.length; i++) {
      const [code, comment] = splitComment(lines[i]);
      const s = code.trim();
      const [open, close] = countBraces(code);
      let m;

      if (depth === 0) {
        if ((m = /^part\s+"([^"]*)"\s*\{$/.exec(s))) { doc.name = m[1]; doc.partStart = i; }
        else if (s) err(i, 'E0101');
      } else if (depth === 1 && !cur && !inParams) {
        if (/^params\s*\{$/.test(s)) { inParams = true; doc.paramsStart = i; }
        else if ((m = /^([a-z_]+)\s+([A-Za-z_]\w*)\s*\{$/.exec(s))) {
          if (FEATURE_KINDS.includes(m[1])) {
            cur = { kind: m[1], name: m[2], start: i, end: -1, fields: {}, fieldLines: {}, segments: [], startPoint: null, startLine: -1 };
          } else {
            err(i, 'E0102', { word: m[1] });
            depth += open - close; // keep brace balance even for unknown blocks
            continue;
          }
        } else if ((m = /^(\w+)\s*:\s*(.+?)$/.exec(s))) { doc.props[m[1]] = m[2]; doc.propLines[m[1]] = i; }
        else if (s && s !== '}') err(i, 'E0103', { text: s });
      } else if (inParams && depth === 2) {
        if ((m = /^([A-Za-z_]\w*)\s*=\s*(.+?)$/.exec(s))) {
          doc.params.push({ name: m[1], expr: m[2], line: i, comment: comment.replace(/^\/\/\s*/, '') });
        } else if (s && s !== '}') err(i, 'E0103', { text: s });
      } else if (cur && depth === 2) {
        if ((m = /^(\w+)\s*:\s*(.+?)$/.exec(s))) {
          if (hasOwn(cur.fields, m[1])) err(i, 'E0107', { field: m[1] });
          cur.fields[m[1]] = m[2];
          cur.fieldLines[m[1]] = i;
        } else if (/^path\s*\{$/.test(s)) { /* path block of a sketch */ }
        else if (s && s !== '}') err(i, 'E0103', { text: s });
      } else if (cur && depth === 3) {
        if ((m = /^start\s*\((.+)\)$/.exec(s))) { cur.startPoint = m[1]; cur.startLine = i; }
        else if ((m = /^line\s+([A-Za-z_]\w*)\s+to\s*\((.+)\)$/.exec(s))) cur.segments.push({ name: m[1], to: m[2], close: false, line: i, comment: comment.replace(/^\/\/\s*/, '') });
        else if ((m = /^line\s+([A-Za-z_]\w*)\s+close$/.exec(s))) cur.segments.push({ name: m[1], to: null, close: true, line: i, comment: comment.replace(/^\/\/\s*/, '') });
        else if (s && s !== '}') err(i, 'E0103', { text: s });
      }

      depth += open - close;
      if (depth < 0) { err(i, 'E0104'); depth = 0; }
      if (cur && depth === 1) { cur.end = i; doc.features.push(cur); cur = null; }
      if (inParams && depth === 1) { inParams = false; doc.paramsEnd = i; }
      if (doc.partStart >= 0 && doc.partEnd < 0 && depth === 0 && i > doc.partStart) doc.partEnd = i;
    }
    if (depth !== 0) err(lines.length - 1, 'E0105');
    if (doc.partStart < 0) err(0, 'E0101');

    const seen = new Set();
    for (const f of doc.features) {
      if (seen.has(f.name)) err(f.start, 'E0106', { name: f.name });
      seen.add(f.name);
    }
    return doc;
  }

  // ---------------------------------------------------------- expressions

  class ExprError extends Error {
    constructor(code, args) { super(code); this.code = code; this.args = args || {}; }
  }

  // Tiny arithmetic evaluator: numbers (optional mm/deg unit), parameters,
  // + - * / and parentheses. No eval(), no access to JS globals.
  function evalExpr(src, scope) {
    const s = String(src);
    let pos = 0;
    const skip = () => { while (pos < s.length && /\s/.test(s[pos])) pos++; };
    const peek = () => { skip(); return s[pos]; };
    const fail = (code, args) => { throw new ExprError(code, Object.assign({ expr: s }, args)); };

    function expr() {
      let v = term();
      for (;;) {
        const ch = peek();
        if (ch === '+') { pos++; v += term(); }
        else if (ch === '-') { pos++; v -= term(); }
        else return v;
      }
    }
    function term() {
      let v = factor();
      for (;;) {
        const ch = peek();
        if (ch === '*') { pos++; v *= factor(); }
        else if (ch === '/') {
          pos++;
          const d = factor();
          if (d === 0) fail('E0203');
          v /= d;
        } else return v;
      }
    }
    function factor() {
      const ch = peek();
      if (ch === '-') { pos++; return -factor(); }
      if (ch === '+') { pos++; return factor(); }
      if (ch === '(') {
        pos++;
        const v = expr();
        if (peek() !== ')') fail('E0201');
        pos++;
        return v;
      }
      const rest = s.slice(pos);
      let m = /^(\d+(?:\.\d+)?|\.\d+)(?:\s*(?:mm|deg)\b)?/.exec(rest);
      if (m) { pos += m[0].length; return parseFloat(m[1]); }
      m = /^[A-Za-z_]\w*/.exec(rest);
      if (m) {
        pos += m[0].length;
        if (!hasOwn(scope, m[0])) fail('E0202', { name: m[0] });
        return scope[m[0]];
      }
      return fail('E0201');
    }

    if (!s.trim()) fail('E0201');
    const v = expr();
    skip();
    if (pos < s.length) fail('E0201');
    return v;
  }

  // Splits "a, (b, c), [d]" on top-level commas.
  function splitTop(str) {
    const out = [];
    let depth = 0, cur = '';
    for (const ch of str) {
      if (ch === '(' || ch === '[') depth++;
      if (ch === ')' || ch === ']') depth--;
      if (ch === ',' && depth === 0) { out.push(cur.trim()); cur = ''; }
      else cur += ch;
    }
    if (cur.trim()) out.push(cur.trim());
    return out;
  }

  function stripOuter(str, open, close) {
    const t = str.trim();
    if (t[0] === open && t[t.length - 1] === close) return t.slice(1, -1);
    return null;
  }

  // "(leg / 2 - 8, -8)" -> [x, y]
  function evalPoint(str, scope) {
    const inner = stripOuter(str, '(', ')') ?? str;
    const parts = splitTop(inner);
    if (parts.length !== 2) throw new ExprError('E0204', { expr: str });
    return [evalExpr(parts[0], scope), evalExpr(parts[1], scope)];
  }

  // "[(a, b), (c, d)]" -> [[a, b], [c, d]]
  function evalPointList(str, scope) {
    const inner = stripOuter(str, '[', ']');
    if (inner === null) return [evalPoint(str, scope)];
    return splitTop(inner).map(p => evalPoint(p, scope));
  }

  const isPlainNumber = v => /^\s*-?(\d+(\.\d+)?|\.\d+)\s*$/.test(v);
  const isIdentifier = v => NAME_RE.test(String(v).trim());

  // ----------------------------------------------------------- edit commands
  // Each command returns { text, changed: [line indexes] }.

  function replaceValue(line, re, value) {
    const m = re.exec(line);
    if (!m) return null;
    const [, indent, key, sep, oldVal, gap, comment] = m;
    let out = indent + key + sep + value;
    if (comment) {
      // keep the comment in the same column when possible
      const col = indent.length + key.length + sep.length + oldVal.length + gap.length;
      out += ' '.repeat(Math.max(1, col - out.length)) + comment;
    }
    return out;
  }

  function indentOf(line) { return (/^\s*/.exec(line) || [''])[0]; }

  function featureIndent(lines, f) {
    const keys = Object.keys(f.fieldLines);
    if (keys.length) return indentOf(lines[f.fieldLines[keys[0]]]);
    return indentOf(lines[f.start]) + '    ';
  }

  function setField(text, featureName, field, value) {
    const doc = parse(text);
    const f = doc.features.find(x => x.name === featureName);
    if (!f) return { text, changed: [] };
    const lines = text.split('\n');
    if (hasOwn(f.fieldLines, field)) {
      const li = f.fieldLines[field];
      const nl = replaceValue(lines[li], FIELD_RE, value);
      if (nl === null) return { text, changed: [] };
      lines[li] = nl;
      return { text: lines.join('\n'), changed: [li] };
    }
    lines.splice(f.end, 0, featureIndent(lines, f) + field + ': ' + value);
    return { text: lines.join('\n'), changed: [f.end] };
  }

  function removeField(text, featureName, field) {
    const doc = parse(text);
    const f = doc.features.find(x => x.name === featureName);
    if (!f || !hasOwn(f.fieldLines, field)) return { text, changed: [] };
    const lines = text.split('\n');
    lines.splice(f.fieldLines[field], 1);
    return { text: lines.join('\n'), changed: [] };
  }

  function setParam(text, name, value) {
    const doc = parse(text);
    const p = doc.params.find(x => x.name === name);
    if (!p) return { text, changed: [] };
    const lines = text.split('\n');
    const nl = replaceValue(lines[p.line], PARAM_RE, value);
    if (nl === null) return { text, changed: [] };
    lines[p.line] = nl;
    return { text: lines.join('\n'), changed: [p.line] };
  }

  // A comment on one line only: no line breaks, no nested "//".
  const cleanComment = c => String(c || '').replace(/\s+/g, ' ').replace(/\/\//g, '/').trim();

  function insertParam(text, name, value, comment) {
    const doc = parse(text);
    const lines = text.split('\n');
    const c = cleanComment(comment);
    const body = name + ' = ' + value + (c ? '    // ' + c : '');
    if (doc.paramsEnd < 0) {
      // no params block yet: create one right after the part header
      const ind = indentOf(lines[doc.partStart]) + '    ';
      const at = doc.partStart + 1 + Object.keys(doc.propLines).length;
      lines.splice(at, 0, '', ind + 'params {', ind + '    ' + body, ind + '}');
      return { text: lines.join('\n'), changed: [at + 2] };
    }
    const ind = doc.params.length ? indentOf(lines[doc.params[0].line]) : indentOf(lines[doc.paramsStart]) + '    ';
    lines.splice(doc.paramsEnd, 0, ind + body);
    return { text: lines.join('\n'), changed: [doc.paramsEnd] };
  }

  // The comment of a parameter line is its displayed name ("t = 4 // Épaisseur").
  function setParamComment(text, name, comment) {
    const doc = parse(text);
    const p = doc.params.find(x => x.name === name);
    if (!p) return { text, changed: [] };
    const lines = text.split('\n');
    const [code, old] = splitComment(lines[p.line]);
    const base = code.replace(/\s+$/, '');
    const c = cleanComment(comment);
    const col = old ? code.length : base.length + 4;
    lines[p.line] = c ? base + ' '.repeat(Math.max(1, col - base.length)) + '// ' + c : base;
    return { text: lines.join('\n'), changed: [p.line] };
  }

  function removeProp(text, key) {
    const doc = parse(text);
    if (!hasOwn(doc.propLines, key)) return { text, changed: [] };
    const lines = text.split('\n');
    lines.splice(doc.propLines[key], 1);
    return { text: lines.join('\n'), changed: [] };
  }

  // `"Congé intérieur"` -> `Congé intérieur`
  function unquote(v) {
    const s = String(v == null ? '' : v).trim();
    return s.length >= 2 && s[0] === '"' && s[s.length - 1] === '"' ? s.slice(1, -1) : s;
  }
  // A user label written as a string field (no quotes, no "//" inside).
  function quoteLabel(v) {
    return '"' + String(v).replace(/"/g, "'").replace(/\/\//g, '/').trim() + '"';
  }

  function setProp(text, key, value) {
    const doc = parse(text);
    const lines = text.split('\n');
    if (hasOwn(doc.propLines, key)) {
      const li = doc.propLines[key];
      lines[li] = replaceValue(lines[li], FIELD_RE, value) ?? lines[li];
      return { text: lines.join('\n'), changed: [li] };
    }
    const at = doc.partStart + 1;
    lines.splice(at, 0, indentOf(lines[doc.partStart]) + '    ' + key + ': ' + value);
    return { text: lines.join('\n'), changed: [at] };
  }

  function setPartName(text, name) {
    const doc = parse(text);
    if (doc.partStart < 0) return { text, changed: [] };
    const lines = text.split('\n');
    const safe = name.replace(/"/g, "'");
    lines[doc.partStart] = lines[doc.partStart].replace(/part\s+"[^"]*"/, 'part "' + safe + '"');
    return { text: lines.join('\n'), changed: [doc.partStart] };
  }

  // Inserts a block (array of lines, without base indentation) before the
  // closing brace of the part, formatted with the standard style.
  function insertBlock(text, blockLines) {
    const doc = parse(text);
    if (doc.partEnd < 0) return { text, changed: [] };
    const lines = text.split('\n');
    const ind = indentOf(lines[doc.partStart]) + '    ';
    const at = doc.partEnd;
    const add = [''].concat(blockLines.map(l => (l ? ind + l : '')));
    // avoid a double blank line
    if (at > 0 && lines[at - 1].trim() === '') add.shift();
    lines.splice(at, 0, ...add);
    const changed = [];
    for (let i = 0; i < add.length; i++) if (add[i].trim()) changed.push(at + i);
    return { text: lines.join('\n'), changed };
  }

  // Block range including the comment lines written just above it.
  function blockRange(doc, f) {
    let start = f.start;
    while (start > 0 && doc.lines[start - 1].trim().startsWith('//')) start--;
    return [start, f.end];
  }

  function removeFeature(text, name) {
    const doc = parse(text);
    const f = doc.features.find(x => x.name === name);
    if (!f) return { text, changed: [] };
    const lines = text.split('\n');
    let [start, end] = blockRange(doc, f);
    if (start > 0 && lines[start - 1].trim() === '') start--;
    lines.splice(start, end - start + 1);
    return { text: lines.join('\n'), changed: [] };
  }

  function refRegex(name, flags) {
    return new RegExp('(?<![\\w.])' + name + '\\b(?!\\s*:)', flags || '');
  }

  // Renames a feature and every reference to it (not field keys, not comments).
  function renameFeature(text, from, to) {
    const re = refRegex(from, 'g');
    const changed = [];
    const lines = text.split('\n').map((line, i) => {
      const [code, comment] = splitComment(line);
      const next = code.replace(re, to);
      if (next !== code) changed.push(i);
      return next + comment;
    });
    return { text: lines.join('\n'), changed };
  }

  // Features (after `name`) whose fields mention `name`.
  function dependents(doc, name) {
    const re = refRegex(name);
    return doc.features.filter(f => f.name !== name && Object.values(f.fields).some(v => re.test(v))).map(f => f.name);
  }

  // Features and params that use a parameter.
  function paramUsers(doc, name) {
    const re = refRegex(name);
    const feats = doc.features.filter(f =>
      Object.values(f.fields).some(v => re.test(v)) ||
      (f.startPoint && re.test(f.startPoint)) ||
      f.segments.some(sg => sg.to && re.test(sg.to))).map(f => f.name);
    const params = doc.params.filter(p => p.name !== name && re.test(p.expr)).map(p => p.name);
    return { features: feats, params };
  }

  function featureAtLine(doc, line) {
    for (const f of doc.features) {
      const [start, end] = blockRange(doc, f);
      if (line >= start && line <= end) return f.name;
    }
    if (doc.paramsStart >= 0 && line >= doc.paramsStart && line <= doc.paramsEnd) return '@params';
    if (line === doc.partStart || Object.values(doc.propLines).includes(line)) return '@part';
    return null;
  }

  function isValidName(doc, name) {
    return NAME_RE.test(name) && !KEYWORDS.has(name) && !doc.features.some(f => f.name === name);
  }

  function uniqueName(doc, base) {
    for (let i = 1; ; i++) if (isValidName(doc, base + i)) return base + i;
  }

  return {
    FEATURE_KINDS, KEYWORDS, ExprError,
    splitComment, parse, evalExpr, evalPoint, evalPointList, splitTop,
    isPlainNumber, isIdentifier, isValidName, uniqueName,
    setField, removeField, setParam, insertParam, setParamComment, setProp, removeProp, setPartName,
    unquote, quoteLabel,
    insertBlock, removeFeature, renameFeature, dependents, paramUsers,
    featureAtLine, blockRange,
  };
})();
