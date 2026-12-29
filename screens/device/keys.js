// The keyboard a phone would slide up. It lies over the page, as the real one does, and typing on it works.
import { h, icon } from './dom.js';

const LETTERS = ['qwertyuiop', 'asdfghjkl', 'zxcvbnm'], NUMBERS = ['1234567890', '-/:;()$&@"', '.,?!\''], PAD = ['123', '456', '789', '.0'];
// How much of the screen each keyboard takes, with the strip above it and the one for the home indicator below. Phones upright are close to the real ones. The others are estimates.
export function tall(d, turned) {
  if (d.os === 'android') return d.kind === 'tablet' ? (turned ? 330 : 312) : turned ? 210 : 294;
  if (d.kind === 'tablet') return turned ? 398 : 320;
  return turned ? 200 + (d.low ? 21 : 0) : d.low ? (d.w > 410 ? 346 : 336) : 260;
}
export function createKeys(box, press) {
  let stamp = '', upper = false, digits = false, last = null;
  const key = (label, cls, run, name) => h('button', { class: `cap-key ${cls}`, type: 'button', tabindex: -1, 'aria-label': name, onclick: run }, label);
  box.addEventListener('mousedown', e => e.preventDefault()); // the field on the page must keep the caret
  function draw(o) {
    last = o; const { d, turned, dark, field, height } = o, droid = d.os === 'android', pad = /^(tel|numeric|decimal|number)$/.test(field.kind), mark = [d.id, turned, dark, field.kind, field.enter, field.lines, upper, digits, height].join();
    if (mark === stamp && !box.hidden) return; stamp = mark; box.hidden = false; box.style.height = `${height}px`; box.className = `${dark ? 'dark' : ''}${droid ? ' gboard' : ''}${!droid && d.low ? ' round' : ''}`; box.style.paddingBottom = `${droid ? d.low + 4 : d.low ? 34 : 4}px`;
    const send = t => () => { press(t); if (upper) { upper = false; draw(last); } }, turn = f => () => { f(); draw(last); }, back = key('⌫', 'dim half', () => press('Backspace'), 'Delete');
    const word = { search: 'search', go: 'go', send: 'send', next: 'next', done: 'done' }[field.enter] ?? (field.kind === 'search' ? 'search' : field.kind === 'url' ? 'go' : 'return'), enter = key(droid ? '↵' : word, `dim ${droid ? 'go half' : 'quarter'}`, () => press('Enter'), word);
    const rows = pad ? PAD.map((r, i) => h('div', { class: 'line' }, [...r].map(c => key(c, 'wide', send(c))), i === 3 ? key('⌫', 'dim wide', () => press('Backspace'), 'Delete') : ''))
      : (digits ? NUMBERS : LETTERS).map((r, i) => h('div', { class: 'line' }, i === 2 ? (digits ? '' : key('⇧', `dim half${upper ? ' on' : ''}`, turn(() => { upper = !upper; }), 'Shift')) : '', [...r].map(c => { const t = upper && !digits ? c.toUpperCase() : c; return key(t, '', send(t)); }), i === 2 ? back : ''));
    if (!pad) rows.push(h('div', { class: 'line' }, key(digits ? 'ABC' : droid ? '?123' : '123', 'dim quarter', turn(() => { digits = !digits; }), digits ? 'Letters' : 'Numbers'), field.kind === 'email' ? key('@', '', send('@')) : field.kind === 'url' ? key('/', '', send('/')) : '', key(droid ? '' : 'space', 'wide', send(' '), 'Space'), key('.', '', send('.')), enter));
    box.replaceChildren(h('div', { class: 'above' }, droid ? '' : h('button', { type: 'button', tabindex: -1, onclick: () => press('done') }, 'Done')), ...rows);
  }
  return { draw, hide() { if (box.hidden) return; box.hidden = true; stamp = ''; upper = digits = false; } };
}
