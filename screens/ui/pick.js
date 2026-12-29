// Select UI: the bar that says what to do, and the card where you try a change and write your comment.
import { $, act, h, icon } from './dom.js';

const WEIGHTS = { 100: 'Thin', 200: 'Extra light', 300: 'Light', 400: 'Regular', 500: 'Medium', 600: 'Semibold', 700: 'Bold', 800: 'Extra bold', 900: 'Black' };
const hex = c => { const x = document.createElement('canvas').getContext('2d'); x.fillStyle = c; x.fillRect(0, 0, 1, 1); const [r, g, b, a] = x.getImageData(0, 0, 1, 1).data; return a ? '#' + [r, g, b].map(n => n.toString(16).padStart(2, '0')).join('') : ''; };

export function startPick({ before }) {
  const bar = $('#pickbar'), card = $('#pickcard'), words = h('p', {}); let step = '', at = null, touched = false, wide = true;
  card.noValidate = true; // a text size of 13.3 is fine, and must not stop you from saving
  bar.append(icon('pick'), words, h('button', { type: 'button', class: 'no', onclick: () => act('pickStop') }, 'Stop'));

  const btn = (name, title, run) => h('button', { type: 'button', class: 'icon', title, 'aria-label': title, onclick: run }, icon(name));
  const title = h('b', { class: 'name' }), made = h('p', { class: 'made' }), up = btn('up', 'Select what is around it', () => act('pickMove', 'up')), down = btn('down', 'Go back in', () => act('pickMove', 'down'));
  const text = h('textarea', { rows: 3, maxlength: 4000, placeholder: 'What should change?', 'aria-label': 'Comment' }), tries = h('div', { class: 'tries' }), wrong = h('p', { class: 'wrong' });
  const fold = h('button', { type: 'button', class: 'fold', onclick: () => { wide = !wide; show(); } }, 'Try it on the page', icon('down'));
  card.append(h('header', {}, h('div', {}, title, made), up, down, btn('close', 'Cancel  Esc', () => act('pickCancel'))), text, fold, tries, wrong, h('div', { class: 'ends' }, h('button', { type: 'button', class: 'no', onclick: () => act('pickCancel') }, 'Cancel'), h('button', { class: 'yes', title: 'Save  ⌘Return' }, 'Save comment')));

  const attempt = d => { touched = true; act('pickTry', d); };
  const field = (label, input) => h('label', {}, h('span', {}, label), input);
  function number(label, keys, sides, min = 0) {
    const same = keys.every(k => Math.abs(sides[k] - sides[keys[0]]) < .5), v = Math.round(sides[keys[0]] * 10) / 10;
    return field(label, h('input', { type: 'number', min, max: 999, value: same ? v : null, placeholder: same ? '' : 'mixed', oninput: e => { const t = e.target.value; attempt({ set: Object.fromEntries(keys.map(k => [k, t === '' ? null : `${Math.max(min, Math.min(999, +t))}px`])) }); } }));
  }
  const colour = (label, key, now) => { const v = hex(now), i = h('input', { type: 'color', value: v || '#ffffff', class: v ? '' : 'none', oninput: e => { i.className = ''; attempt({ set: { [key]: e.target.value } }); } }); return field(label, i); };
  function controls(d) {
    const s = d.styles, z = d.sides, weight = String(s['font-weight'] ?? 400), side = /center/.test(s['text-align']) ? 'center' : /right|end/.test(s['text-align']) ? 'right' : 'left';
    const align = h('div', { class: 'choice', role: 'group', 'aria-label': 'Alignment' }, ['left', 'center', 'right'].map(a => h('button', { type: 'button', class: 'icon', 'aria-label': `Align ${a}`, title: `Align ${a}`, 'aria-pressed': String(a === side), onclick: e => { for (const b of align.children) b.setAttribute('aria-pressed', String(b === e.currentTarget)); attempt({ set: { 'text-align': a } }); } }, icon(`to${a}`))));
    tries.replaceChildren(...[
      d.plain && h('label', { class: 'whole' }, h('span', {}, 'Text'), h('input', { type: 'text', value: d.words.replace(/\s+/g, ' ').trim(), oninput: e => attempt({ words: e.target.value }) })),
      colour('Text colour', 'color', s.color), colour('Background', 'background-color', s['background-color'] ?? 'transparent'),
      number('Text size', ['font-size'], z, 1), field('Weight', h('select', { onchange: e => attempt({ set: { 'font-weight': e.target.value } }) }, Object.entries(WEIGHTS).map(([n, name]) => h('option', { value: n, selected: n === weight }, name)))),
      h('div', { class: 'cell' }, h('span', {}, 'Align'), align), number('Corners', ['border-top-left-radius', 'border-top-right-radius', 'border-bottom-left-radius', 'border-bottom-right-radius'], z),
      number('Padding across', ['padding-left', 'padding-right'], z), number('Padding down', ['padding-top', 'padding-bottom'], z), number('Space above', ['margin-top'], z, -999), number('Space below', ['margin-bottom'], z, -999), d.flex && number('Gap', ['row-gap', 'column-gap'], z),
    ].filter(Boolean));
  }

  // Beside what was selected, wherever there is room, so that you can still see it change.
  function show() {
    tries.hidden = !wide; fold.setAttribute('aria-expanded', String(wide)); if (!at) return; card.hidden = false;
    const f = $('#frame').getBoundingClientRect(), W = Math.min(348, f.width - 16), g = 10, fit = (v, lo, hi) => Math.max(lo, Math.min(hi, v)); card.style.setProperty('--room', `${f.height - 16}px`); card.style.setProperty('--wide', `${W}px`);
    const H = card.offsetHeight, x = fit(at.x, f.left + 8, f.right - W - 8), y = fit(at.y, f.top + 8, f.bottom - H - 8);
    const [l, t] = at.y + at.height + g + H < f.bottom ? [x, Math.max(f.top + 8, at.y + at.height + g)] : at.y - g - H > f.top ? [x, at.y - g - H] : at.x + at.width + g + W < f.right ? [at.x + at.width + g, y] : at.x - g - W > f.left ? [fit(at.x - g - W, f.left + 8, f.right - W - 8), y] : [f.right - W - 8, f.bottom - H - 8];
    card.style.setProperty('left', `${Math.round(l)}px`); card.style.setProperty('top', `${Math.round(t)}px`);
  }
  const from = d => [d.source && `in ${d.source}`, !d.source && d.components.length && `in ${d.components.join(' > ')}`].filter(Boolean).join('') || `<${d.tag}>`;
  function open(d) { before(); if (card.hidden) text.value = ''; at = d.at; touched = false; wrong.textContent = ''; title.textContent = d.name || d.tag; made.textContent = from(d); up.disabled = !d.up; down.disabled = !d.down; controls(d); show(); text.focus(); }
  function shut() { card.hidden = true; at = null; text.value = ''; touched = false; tries.replaceChildren(); }

  const save = async () => { const said = await act('pickSave', text.value); if (said) { wrong.textContent = said; show(); text.focus(); } };
  card.addEventListener('submit', e => { e.preventDefault(); save(); });
  card.addEventListener('keydown', e => { if (e.key === 'Escape') { e.preventDefault(); act('pickCancel'); } else if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) { e.preventDefault(); save(); } else if (e.key === 'Enter' && e.target !== text && e.target.tagName === 'INPUT') e.preventDefault(); });
  addEventListener('keydown', e => { if (e.key === 'Escape' && step === 'picking') act('pickStop'); });
  // A click beside the card goes back to selecting, unless that would lose something you wrote.
  addEventListener('pointerdown', e => { if (card.hidden || card.contains(e.target) || e.target.closest('#side, #dock, #pickbar, dialog')) return; if (text.value.trim() || touched) { e.preventDefault(); text.focus(); } else act('pickCancel'); });
  addEventListener('resize', show);

  return { open, shut, traced: d => { if (!card.hidden) made.textContent = from(d); },
    draw(s, covered) { if (step === 'editing' && s.pick !== 'editing') shut(); step = s.pick; bar.hidden = !step || covered; words.textContent = step === 'editing' ? 'Say what should change. Esc goes back to selecting.' : `Click anything on the ${s.picks === 'phone' ? 'phone' : 'page'} to comment on it. Esc to stop.`; } };
}
