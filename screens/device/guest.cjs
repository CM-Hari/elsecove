// Runs beside a page shown in a phone or tablet, out of the page's sight. It tells the drawn browser around the page what a real one would notice:
// how far the page is scrolled, which colours touch its edges, and whether a field is waiting for the keyboard. It changes nothing on the page.
const { ipcRenderer } = require('electron');
if (window.top === window) {
  const clear = c => !c || c === 'transparent' || /^rgba\(.*, 0(\.\d+)?\)$/.test(c) || /\/ 0?(\.\d+)?\)$/.test(c);
  const ground = () => { for (const e of [document.body, document.documentElement]) if (e) { const c = getComputedStyle(e).backgroundColor; if (!clear(c)) return c; } return ''; };
  // The colour a browser would carry on under its bars: whatever sits at that edge of the page.
  const edge = y => { for (const e of document.elementsFromPoint(innerWidth / 2, y)) { const s = getComputedStyle(e); if (s.backgroundImage !== 'none' && /gradient|url/.test(s.backgroundImage)) return ''; if (!clear(s.backgroundColor)) return s.backgroundColor; } return ground(); };
  const theme = () => { for (const m of document.querySelectorAll('meta[name="theme-color" i]')) if (!m.media || matchMedia(m.media).matches) return m.content.length > 100 ? '' : m.content; return ''; };
  const covers = () => /viewport-fit\s*=\s*cover/i.test(document.querySelector('meta[name="viewport" i]')?.content ?? '');
  let last = '', busy = false;
  const look = () => {
    busy = false; if (!document.body) return;
    const now = { y: Math.max(0, Math.round(scrollY)), end: Math.round(document.documentElement.scrollHeight - innerHeight - scrollY), top: edge(1), bottom: edge(innerHeight - 2), ground: ground(), theme: theme(), cover: covers() };
    const s = JSON.stringify(now); if (s !== last) { last = s; ipcRenderer.sendToHost('look', now); }
  };
  const soon = () => { if (!busy) { busy = true; requestAnimationFrame(look); } };
  addEventListener('scroll', soon, { passive: true, capture: true }); addEventListener('resize', soon); addEventListener('load', soon); addEventListener('DOMContentLoaded', soon);
  addEventListener('DOMContentLoaded', () => new MutationObserver(soon).observe(document.documentElement, { childList: true, subtree: true, attributes: true, attributeFilter: ['class', 'style', 'content'] }));
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', soon);
  // ---- the keyboard ----
  const TYPES = /^(text|search|url|tel|email|password|number|)$/;
  const field = e => e && (e.isContentEditable || e.tagName === 'TEXTAREA' || (e.tagName === 'INPUT' && TYPES.test(e.type))) && !e.readOnly && !e.disabled && e.inputMode !== 'none';
  const tellField = () => { const e = document.activeElement, on = field(e); ipcRenderer.sendToHost('field', on ? { kind: e.inputMode || (e.tagName === 'INPUT' ? e.type : 'text'), enter: e.enterKeyHint || '', lines: e.tagName !== 'INPUT' } : null); };
  addEventListener('focusin', tellField, true); addEventListener('focusout', () => setTimeout(tellField, 60), true);
  // The volume buttons of the phone. A page may set its own volume too: on Android the two are multiplied, on Apple devices the page has no say.
  let loud = 1; const own = new WeakMap(), mine = new WeakMap();
  const tune = e => { if (e instanceof HTMLMediaElement && loud !== null) { if (mine.get(e) !== e.volume) own.set(e, e.volume); const v = Math.max(0, Math.min(1, (own.get(e) ?? 1) * loud)); mine.set(e, v); e.volume = v; mine.set(e, e.volume); } };
  ipcRenderer.on('volume', (_, v) => { const first = loud === 1; loud = v; for (const e of document.querySelectorAll('audio, video')) tune(e); if (first && v !== 1) for (const k of ['play', 'loadstart']) document.addEventListener(k, e => tune(e.target), true); });
  ipcRenderer.on('blur', () => document.activeElement?.blur?.());
  // A real phone moves the page so that the keyboard does not cover the field you are typing in.
  ipcRenderer.on('covered', (_, from) => { const e = document.activeElement; if (!field(e)) return; const r = e.getBoundingClientRect(), need = r.bottom > from - 12 ? Math.min(r.bottom - from + 24, r.top - 8) : 0, room = Math.max(0, document.documentElement.scrollHeight - innerHeight - scrollY);
    if (need > 0) scrollBy({ top: Math.min(need, room), behavior: 'smooth' }); ipcRenderer.sendToHost('lift', Math.max(0, Math.round(need - room))); }); // at the end of a page there is nothing left to scroll, so the whole page moves up instead
}
