// JSON as people wrote it. Numbers too long for JavaScript are never rounded, because the text is laid out again and not rebuilt from values.
const DEEP = 200; // JSON nested further than this is shown as it came: laying it out would take more room than any screen has
export function depth(text) { let n = 0, most = 0; for (const [t] of text.matchAll(TOKEN)) { if (t === '{' || t === '[') most = Math.max(most, ++n); else if (t === '}' || t === ']') n--; } return most; }
const TOKEN = /"(?:[^"\\]|\\.)*"|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?|true|false|null|[{}[\],:]/g;

// The same JSON with one value on each line. Throws when it is not JSON.
export function tidyJson(text) {
  JSON.parse(text); if (depth(text) > DEEP) return text; let out = '', deep = 0, prev = ''; const line = () => '\n' + '  '.repeat(deep);
  for (const [t] of text.matchAll(TOKEN)) {
    if (t === '}' || t === ']') { deep--; out += prev === '{' || prev === '[' ? t : line() + t; }
    else { if (prev === '{' || prev === '[' || prev === ',') out += line(); out += t === ':' ? ': ' : t; if (t === '{' || t === '[') deep++; }
    prev = t;
  }
  return out;
}
// The same JSON as a tree the form can edit: { t: kind, v: value } or { t, kids: [{ k: name, n: node }] }. Order, repeated names and long numbers all survive.
export function toTree(text) {
  JSON.parse(text); if (depth(text) > DEEP) throw new Error('nested too deeply for the form'); const all = [...text.matchAll(TOKEN)].map(m => m[0]); let i = 0;
  const value = () => {
    const t = all[i++]; if (t[0] === '"') return { t: 'string', v: JSON.parse(t) }; if (/[-\d]/.test(t[0])) return { t: 'number', v: t }; if (t === 'null') return { t: 'null' }; if (t !== '{' && t !== '[') return { t: 'boolean', v: t === 'true' };
    const n = { t: t === '{' ? 'object' : 'array', kids: [] }, end = t === '{' ? '}' : ']'; while (all[i] !== end) { if (all[i] === ',') i++; let k = ''; if (n.t === 'object') { k = JSON.parse(all[i]); i += 2; } n.kids.push({ k, n: value() }); } i++; return n;
  };
  return value();
}
// A field you added but have not named yet is left out.
export function fromTree(n, deep = 0) {
  if (n.t === 'string') return JSON.stringify(n.v); if (n.t === 'null') return 'null'; if (!n.kids) return String(n.v);
  const [a, b] = n.t === 'object' ? '{}' : '[]', pad = '  '.repeat(deep + 1), kids = n.t === 'object' ? n.kids.filter(x => x.k || !x.fresh) : n.kids; return kids.length ? `${a}\n${kids.map(({ k, n: x }) => `${pad}${a === '{' ? `${JSON.stringify(k)}: ` : ''}${fromTree(x, deep + 1)}`).join(',\n')}\n${'  '.repeat(deep)}${b}` : a + b;
}
export const countTree = n => 1 + (n.kids ?? []).reduce((c, k) => c + countTree(k.n), 0);
// What is wrong and where, or nothing when it is fine.
export function jsonProblem(text) {
  try { JSON.parse(text); return ''; } catch (e) {
    const at = +(e.message.match(/position (\d+)/)?.[1] ?? NaN); if (!Number.isFinite(at) || at >= text.length) return 'This JSON ends too early. A bracket or quote is missing at the end.';
    const before = text.slice(0, at).split('\n'); return `This JSON has a mistake on line ${before.length}, at character ${before.at(-1).length + 1}.`;
  }
}
// Pieces for colouring: [kind, text]. Names of fields are told apart from text values.
export function jsonParts(text) {
  const out = []; let last = 0;
  for (const m of text.matchAll(TOKEN)) { if (m.index > last) out.push(['', text.slice(last, m.index)]); last = m.index + m[0].length; const c = m[0][0]; out.push([c === '"' ? (/^\s*:/.test(text.slice(last, last + 20)) ? 'key' : 'str') : /[-\d]/.test(c) ? 'num' : /[tfn]/.test(c) ? 'word' : '', m[0]]); }
  if (last < text.length) out.push(['', text.slice(last)]); return out;
}
