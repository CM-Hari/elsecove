// A key, as far as a script can press one. It answers `write` when WebKit has to do what the key does in a text.
let root = document, el = root.activeElement;
for (;;) {
  if (el?.shadowRoot?.activeElement) { el = el.shadowRoot.activeElement; continue; }
  if (el?.tagName === 'IFRAME') { let doc = null; try { doc = el.contentDocument; } catch {} if (doc?.activeElement) { root = doc; el = doc.activeElement; continue; } }
  break;
}
el ??= root.body ?? root.documentElement;
const w = root.defaultView, key = name === 'Space' ? ' ' : name, number = { Enter: 13, Escape: 27, Tab: 9, Backspace: 8, Space: 32, PageUp: 33, PageDown: 34, End: 35, Home: 36, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40 }[name];
const send = kind => el.dispatchEvent(new w.KeyboardEvent(kind, { key, code: name, keyCode: number, which: number, charCode: kind === 'keypress' ? number : 0, bubbles: true, cancelable: true, composed: true, view: w }));
const field = el.matches?.('textarea, input:not([type=button], [type=submit], [type=reset], [type=checkbox], [type=radio], [type=file], [type=color], [type=range], [type=image])'), text = field || el.isContentEditable;
let go = send('keydown'), answer = 'done';
if (go && (name === 'Enter' || name === 'Space')) go = send('keypress');
if (go) {
  const page = w.innerHeight * .875, roll = (x, y) => { let e = el; while (e && e !== root.body && e !== root.documentElement) { const s = w.getComputedStyle(e); if (/auto|scroll/.test(s.overflowY) && e.scrollHeight > e.clientHeight) { e.scrollBy(x, y); return; } e = e.parentElement; } w.scrollBy(x, y); };
  if (name === 'Tab') {
    const all = [...root.querySelectorAll('a[href], button, input, select, textarea, summary, [tabindex], [contenteditable=""], [contenteditable="true"]')].filter(e => !e.disabled && e.tabIndex >= 0 && e.getClientRects().length && w.getComputedStyle(e).visibility !== 'hidden');
    const next = all[(all.indexOf(el) + 1) % all.length]; next?.focus(); if (next?.select && next.matches('input')) next.select();
  } else if (name === 'Enter' && el.tagName === 'INPUT') {
    if (/^(checkbox|radio|file|color)$/.test(el.type)) el.form?.requestSubmit(); else if (/^(button|submit|reset|image)$/.test(el.type)) el.click();
    else { el.dispatchEvent(new w.Event('change', { bubbles: true })); const f = el.form, b = f?.querySelector('button:not([type]), [type=submit], [type=image]'); if (b) b.click(); else if (f && f.querySelectorAll('input:not([type=hidden], [type=checkbox], [type=radio])').length === 1) f.requestSubmit(); }
  } else if ((name === 'Enter' || name === 'Space') && el.matches?.('button, summary, a[href], [type=button], [type=submit], [type=reset]')) { if (name === 'Enter' || !el.matches('a[href]')) el.click(); else roll(0, page); }
  else if (name === 'Space' && el.matches?.('[type=checkbox], [type=radio]')) el.click();
  else if (el.tagName === 'SELECT' && /^Arrow(Up|Down)$/.test(name)) { const to = el.selectedIndex + (name === 'ArrowDown' ? 1 : -1); if (to >= 0 && to < el.options.length) { el.selectedIndex = to; for (const k of ['input', 'change']) el.dispatchEvent(new w.Event(k, { bubbles: true })); } }
  else if (text && name === 'Space') root.execCommand('insertText', false, ' ');
  else if (text) answer = 'write';
  else if (name === 'PageDown' || name === 'Space') roll(0, page); else if (name === 'PageUp') roll(0, -page);
  else if (name === 'Home') roll(0, -1e7); else if (name === 'End') roll(0, 1e7);
  else if (name === 'ArrowDown') roll(0, 40); else if (name === 'ArrowUp') roll(0, -40); else if (name === 'ArrowLeft') roll(-40, 0); else if (name === 'ArrowRight') roll(40, 0);
}
send('keyup');
return answer;
