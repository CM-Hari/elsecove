// Shows text the way a developer wants to read it: JSON laid out and coloured, anything else as it came.
import { h } from './dom.js';
import { jsonParts, tidyJson } from './json.js';

export function code(text) {
  let t = text, json = false; if (/^\s*[{[]/.test(text)) try { t = tidyJson(text); json = true; } catch {}
  return h('pre', { class: 'code', tabindex: '0' }, json && t.length < 2e5 ? jsonParts(t).map(([kind, x]) => (kind ? h('span', { class: `j-${kind}` }, x) : x)) : t); // colouring more than this would make the window slow
}
export function answerView(r) {
  if (r.picture) return h('img', { class: 'picture', src: r.picture, alt: 'The picture that came back' });
  if (r.text === null) return h('p', { class: 'at' }, 'This is not text, so it is not shown here. You can save it.');
  if (!r.text) return h('p', { class: 'at' }, 'The response is empty');
  return r.cut ? h('div', {}, h('p', { class: 'at' }, 'Only the first 2 MB are shown. Saving keeps all of it.'), code(r.text)) : code(r.text);
}
