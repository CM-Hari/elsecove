// The Comments pane: what you asked for on your pages, and what your AI tool did about it.
import { act, ago, h, icon } from './dom.js';

// The names the card uses. Sides that changed alike are one line, as they were one control.
const NAMES = { text: 'Text', color: 'Text colour', 'background-color': 'Background', 'font-size': 'Text size', 'font-weight': 'Weight', 'text-align': 'Align', 'margin-top': 'Space above', 'margin-bottom': 'Space below' };
const SETS = [['Corners', /-radius$/], ['Padding across', /^padding-(left|right)$/], ['Padding down', /^padding-(top|bottom)$/], ['Gap', /-gap$/]];
function short(changes) {
  const out = []; for (const c of changes) { const what = NAMES[c.what] ?? SETS.find(([, r]) => r.test(c.what))?.[0] ?? c.what; if (!out.some(o => o.what === what && o.from === c.from && o.to === c.to)) out.push({ ...c, what }); }
  return out;
}

// What needs you comes first, then what is with your AI tool, then what is finished.
const GROUPS = [['question', 'Waiting for your answer'], ['check', 'Needs a check'], ['working', 'Being worked on'], ['open', 'Open'], ['done', 'Done']];

export function startNotes({ openTools }) {
  let drawn = -1, busy = null; // busy: the comment you are editing, so that nothing redraws under you
  const small = (label, run, more = {}) => h('button', { class: 'no', onclick: run, ...more }, label);
  const editor = (value, label, keep) => { const t = h('textarea', { rows: 2, maxlength: 4000, 'aria-label': label, placeholder: label }); t.value = value; const done = () => { busy = null; drawn = -1; }; const f = h('form', { class: 'write', onsubmit: e => { e.preventDefault(); if (!t.value.trim()) return; done(); keep(t.value); } }, t, h('button', { class: 'yes' }, 'Save')); f.addEventListener('keydown', e => { if (e.key === 'Escape') { done(); act('ready'); } else if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) f.requestSubmit(); }); return f; };

  function row(n) {
    const say = h('p', { class: 'say' }, n.comment || 'Make it look like what I tried'), body = h('div', { class: 'body' }, say), over = n.status === 'done';
    if (n.changes.length) body.append(h('ul', {}, short(n.changes).map(c => h('li', {}, h('span', {}, c.what), h('s', {}, c.from || 'none'), h('b', {}, c.to)))));
    body.append(h('p', { class: 'at', title: n.url }, `${n.element.name || n.element.tag} on ${n.shown}${n.local ? '' : ` (${n.label})`}`, n.made && [' in ', h('code', {}, n.made)]));
    for (const r of n.replies) body.append(h('p', { class: `reply ${r.by}` }, h('b', {}, r.by === 'person' ? 'You' : r.who), ` ${r.text}`));
    if (n.status === 'question') body.append(editor('', 'Your answer', text => act('noteAnswer', { id: n.id, text }))), body.lastChild.addEventListener('focusin', () => { busy = n.id; });
    const edit = () => { busy = n.id; const f = editor(n.comment, 'Comment', text => act('noteEdit', { id: n.id, text })); say.replaceWith(f); f.firstChild.focus(); };
    return h('article', { class: `note ${n.status}`, 'data-id': n.id }, n.shot ? h('img', { src: n.shot, alt: '' }) : h('span', { class: 'blank' }, icon('pick')), body,
      h('div', { class: 'does' }, h('span', { class: 'num' }, ago(n.at)), h('div', { class: 'acts' }, small('Show', () => act('noteShow', n.id), { title: 'Show it on the page' }), !over && small('Edit', edit), small(over ? 'Reopen' : 'Done', () => act('noteDone', { id: n.id, done: !over })), h('button', { class: 'icon', title: 'Delete', 'aria-label': `Delete comment ${n.id}`, onclick: () => act('noteDelete', n.id) }, icon('broom')))));
  }

  return async function pane(box, s) {
    if (busy && !box.querySelector(`[data-id="${busy}"] form`)) busy = null;
    const stamp = `${s.notesRev} ${s.tools.length > 0} ${s.pick}`; if (box.firstChild && (drawn === stamp || busy)) return; drawn = stamp;
    const list = await act('notes'); if (drawn !== stamp || s.dock.pane !== 'notes') return; const done = list.some(n => n.status === 'done'), top = box.scrollTop;
    const pick = h('button', { class: 'yes', title: 'Select UI  ⌥⌘C', onclick: () => act('pick') }, s.pick ? 'Stop selecting' : 'Select UI');
    box.replaceChildren(...!list.length ? [h('div', { class: 'none' }, h('p', {}, 'Point at part of a page and say what should change. Your AI tool reads your comments from here and changes the code.'), pick)] : [
      h('div', { class: 'panebar' }, pick, h('button', { class: 'no', title: 'Copies a short request to paste into your AI tool', onclick: () => act('copyPrompt') }, 'Copy request for AI'), !s.tools.length && h('button', { class: 'no link', onclick: openTools }, 'Connect an AI tool'), h('span', { class: 'gap' }), done && small('Clear done', () => act('notesClear')), small('Delete all', () => act('notesDrop'))),
      h('div', { class: 'notes' }, GROUPS.map(([status, name]) => { const those = list.filter(n => n.status === status); return those.length > 0 && h('section', { class: status }, h('h3', { class: 'mood' }, name, h('span', { class: 'n' }, those.length)), those.map(row)); }))]);
    box.scrollTop = top;
  };
}
