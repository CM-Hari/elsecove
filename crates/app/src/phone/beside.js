// Runs beside the page, out of its sight. It gives the original's own script the messages it knows, and does what WebKit leaves out on a Mac: safe areas, `pointer: coarse` in style sheets, and the viewport tag.
(() => {
  const post = (...what) => webkit.messageHandlers.app.postMessage(JSON.stringify(what)), hears = {}, main = window.top === window, turn = TURN;
  if (main) { globalThis.hear = (what, ...data) => { if (what === 'facts') { now = data[0]; all(true); } else hears[what]?.({}, ...data); }; const require = () => ({ ipcRenderer: { sendToHost: post, on: (name, f) => { hears[name] = f; } } }); 
GUEST
  addEventListener('pointerdown', () => post('touched'), true); }
  let now = FACTS;
  const edges = ['top', 'right', 'bottom', 'left'], seen = new WeakMap(), sheet = new CSSStyleSheet(), PLACE = /env\(\s*safe-area-inset-(top|right|bottom|left)/g, MEDIA = /\((?:any-)?(?:pointer|hover)\b|device-(?:width|height)/i;
  // The places are written into the rules themselves. What another site serves without permission cannot be read, and stays as it is.
  function mend(list, on) {
    for (let i = 0; i < list.length; i++) {
      const r = list[i];
      if (r.media && MEDIA.test(r.media.mediaText)) { const was = r.media.mediaText, to = turn(was, now); if (to !== was) try { r.media.mediaText = to; } catch {} }
      if (r.styleSheet) { one(r.styleSheet); continue; }
      if (r.cssRules?.length && !r.selectorText) { mend(r.cssRules, r); continue; }
      if (r.cssText.includes('env(safe-area')) { const text = r.cssText.replace(PLACE, 'var(--own-safe-$1'); try { on.deleteRule(i); on.insertRule(text, i); } catch {} }
    }
  }
  function one(s) { if (s === sheet) return; let rules; try { rules = s.cssRules; } catch { return; } if (!rules || seen.get(s) === rules.length) return; if (s.media && MEDIA.test(s.media.mediaText)) try { s.media.mediaText = turn(s.media.mediaText, now); } catch {} mend(rules, s); seen.set(s, rules.length); }
  let wide = -1;
  function all(fresh) {
    if (!document.documentElement) return; for (const s of [...document.styleSheets, ...document.adoptedStyleSheets]) one(s);
    for (const e of document.querySelectorAll('[style*="safe-area-inset"]')) { const v = e.getAttribute('style'); if (v.includes('env(')) e.setAttribute('style', v.replace(PLACE, 'var(--own-safe-$1')); }
    if (fresh || !document.adoptedStyleSheets.includes(sheet)) { sheet.replaceSync(`:root { ${edges.map(k => `--own-safe-${k}: ${main ? now.safe[k] : 0}px`).join('; ')} }`); if (!document.adoptedStyleSheets.includes(sheet)) document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet]; }
    if (!main || !document.body) return; const tag = document.querySelector('meta[name="viewport" i]')?.content ?? '', fixed = /(?:^|[,;\s])width\s*=\s*(\d+)/i.exec(tag), n = fixed ? Math.min(10000, Math.max(200, +fixed[1])) : /width\s*=\s*device-width|initial-scale/i.test(tag) || !document.doctype && !document.body.childElementCount ? 0 : 980; if (n !== wide) { wide = n; post('wide', n); }
  }
  let queued = false; const soon = () => { if (!queued) { queued = true; setTimeout(() => { queued = false; all(); }, 30); } };
  addEventListener('DOMContentLoaded', () => { all(); if (main) post('here'); }); addEventListener('load', soon, true); addEventListener('pageshow', e => { if (e.persisted) { wide = -1; soon(); } }); new MutationObserver(soon).observe(document, { childList: true, subtree: true, attributes: true, attributeFilter: ['content', 'media'] }); all();
})();
