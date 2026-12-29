// Runs inside a page, on the element you picked. What it returns comes from the page, so it is only ever treated as information.
// It runs next to the page's own scripts because that is where frameworks keep the names of their components.
(function (want) {
  const el = this.nodeType === 1 ? this : this.parentElement; if (!el) return null;
  const doc = el.ownerDocument, win = doc.defaultView, clean = t => String(t ?? '').replace(/\s+/g, ' ').trim(), cut = (t, n) => (t.length > n ? t.slice(0, n - 1) + '…' : t);

  // ---- a selector that finds it again ----
  const root = el.getRootNode(), only = s => { try { return root.querySelectorAll(s).length === 1; } catch { return false; } }, q = s => win.CSS.escape(s);
  const made = c => /\d{3,}|^css-|^sc-|^_|__|[A-Z].*\d|^jsx-|^svelte-/.test(c) || /[:[\]/.!]/.test(c); // names a build step invents, and utility classes with values in them
  const own = e => {
    for (const a of ['data-testid', 'data-test', 'data-cy', 'data-id']) if (e.hasAttribute(a) && only(`[${a}="${q(e.getAttribute(a))}"]`)) return `[${a}="${q(e.getAttribute(a))}"]`;
    if (e.id && !/\d{3,}|^:|^radix-|^react-/.test(e.id) && only('#' + q(e.id))) return '#' + q(e.id);
    const tag = e.localName; if (/^(body|main|header|footer|nav|h1)$/.test(tag) && only(tag)) return tag;
    const label = e.getAttribute('aria-label') || e.getAttribute('name'); if (label) { const s = `${tag}[${e.getAttribute('aria-label') ? 'aria-label' : 'name'}="${q(label)}"]`; if (only(s)) return s; }
    const names = [...e.classList].filter(c => !made(c)).slice(0, 4); for (let n = 1; n <= names.length; n++) { const s = tag + names.slice(0, n).map(c => '.' + q(c)).join(''); if (only(s)) return s; }
    return null;
  };
  const selector = e => { const path = []; for (let x = e; x && x.nodeType === 1; x = x.parentElement) { const s = own(x); if (s) { path.unshift(s); break; } const twins = x.parentElement ? [...x.parentElement.children].filter(c => c.localName === x.localName) : [x]; path.unshift(x.localName + (twins.length > 1 ? `:nth-of-type(${twins.indexOf(x) + 1})` : '')); if (path.length > 7) break; } return path.join(' > '); };

  // ---- which part of the code it came from ----
  // Nothing has to be installed in the project for this. What is there depends on the framework, and only development builds have it.
  const place = t => { const m = String(t ?? '').match(/(?:https?:\/\/[^/\s)]+)?\/?((?:[\w@.\-[\]() ]+\/)*[\w@.\-[\]()]+\.(?:[cm]?[jt]sx?|vue|svelte|astro|mdx?))(?:\?[^:\s)]*)?(?::(\d+))?(?::(\d+))?/); return m && !/node_modules|\/\.vite\/|webpack-internal.*react/.test(t) ? { file: m[1], line: m[2] ? +m[2] : null, column: m[3] ? +m[3] : null } : null; };
  const names = []; let source = null, framework = '';
  for (let e = el; e && !source; e = e.parentElement) {
    const d = e.dataset ?? {}, a = d.vInspector || d.inspPath || d.source || d.sourceLoc || d.loc || (d.astroSourceFile ? `${d.astroSourceFile}:${d.astroSourceLoc ?? ''}` : '') || (d.sentrySourceFile ?? '');
    const m = String(a).match(/^(.+?\.\w+)(?::(\d+))?(?::(\d+))?/); if (m) source = { file: m[1], line: m[2] ? +m[2] : null, column: m[3] ? +m[3] : null, exact: e === el };
    if (e.__svelte_meta?.loc) { const l = e.__svelte_meta.loc; framework = 'Svelte'; source = { file: String(l.file), line: l.line, column: l.column, exact: e === el }; }
  }
  try {
    const key = Object.keys(el).find(k => k.startsWith('__reactFiber$') || k.startsWith('__reactInternalInstance$'));
    if (key) {
      framework = 'React'; const nameOf = f => { const t = f.type?.render ?? f.type?.type ?? f.type; return typeof t === 'function' ? t.displayName || t.name : f.type?.displayName; };
      for (let f = el[key], i = 0; f && i < 60; f = f.return, i++) {
        const n = nameOf(f); if (n && names.length < 5 && names.at(-1) !== n) names.push(String(n));
        if (!source && f._debugSource?.fileName) source = { file: String(f._debugSource.fileName), line: f._debugSource.lineNumber ?? null, column: f._debugSource.columnNumber ?? null, exact: i === 0 };
        // React 19 keeps the call that made the element instead. Its lines are those of the built file, so only the file is certain.
        if (!source && f._debugStack?.stack) for (const l of f._debugStack.stack.split('\n').slice(1)) { if (/react-stack|jsxDEV|createElement|node_modules/.test(l)) continue; const p = place(l); if (p) { source = { ...p, built: true, at: l.match(/https?:\/\/[^\s)]+/)?.[0] ?? null, exact: i === 0 }; break; } }
      }
    }
    for (let e = el, i = 0; e && i < 40; e = e.parentElement, i++) if (e.__vueParentComponent) { framework = 'Vue'; for (let c = e.__vueParentComponent; c && names.length < 5; c = c.parent) { const n = c.type?.name || c.type?.__name; if (n) names.push(String(n)); if (!source && c.type?.__file) source = { file: String(c.type.__file), line: null, column: null, exact: false }; } break; }
  } catch {}

  const style = win.getComputedStyle(el), box = el.getBoundingClientRect(); let x = box.left, y = box.top;
  for (let w = win; w !== w.parent;) { let f = null; try { f = w.frameElement; } catch {} if (!f) break; const r = f.getBoundingClientRect(); x += r.left + f.clientLeft; y += r.top + f.clientTop; w = w.parent; }
  const LOOKS = ['color', 'background-color', 'font-size', 'font-weight', 'font-family', 'line-height', 'letter-spacing', 'text-align', 'padding', 'margin', 'gap', 'display', 'flex-direction', 'align-items', 'justify-content', 'width', 'height', 'border', 'border-radius', 'box-shadow', 'opacity'];
  // A short sketch of the markup: only attributes that help find it in the code, only text a person can see, and never what was typed into a field.
  const KEEP = /^(id|class|role|type|name|for|alt|title|placeholder|href|src|disabled|data-(testid|test|cy|id|state)|aria-[a-z]+)$/; let room = 1400;
  const draw = (e, deep) => {
    if (room < 0 || /^(script|style|noscript|template)$/.test(e.localName) || e.type === 'hidden' || (e !== el && e.checkVisibility && !e.checkVisibility())) return '';
    let t = `<${e.localName}`; for (const a of e.attributes) if (KEEP.test(a.name)) t += ` ${a.name}="${cut(/^(href|src)$/.test(a.name) ? a.value.split(/[?#]/)[0] : a.value, 160)}"`; t += '>'; room -= t.length;
    if (!/^(input|textarea|select|svg)$/.test(e.localName)) for (const c of e.childNodes) { if (room < 0) { t += '…'; break; } if (c.nodeType === 3) { const x = cut(clean(c.data), 160); t += x; room -= x.length; } else if (c.nodeType === 1) t += deep > 3 ? '…' : draw(c, deep + 1); }
    return /^(input|img|br|hr)$/.test(e.localName) ? t : `${t}</${e.localName}>`;
  };
  const typed = /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName), text = typed ? '' : clean(el.innerText ?? el.textContent), plain = !typed && !el.children.length && !!text;
  const label = clean(el.getAttribute('aria-label') || el.getAttribute('alt') || (typed ? el.labels?.[0]?.textContent || el.getAttribute('placeholder') : '') || text);
  return {
    tag: el.localName, id: el.id || '', classes: cut(el.getAttribute('class') ?? '', 600), role: el.getAttribute('role') || '', name: cut(label, 120), text: cut(text, 400), plain, words: plain ? el.textContent : '',
    selector: selector(el), inFrame: win !== win.top, inShadow: root !== doc, html: draw(el, 0), framework, components: names.reverse().map(n => cut(n, 60)), source,
    styles: Object.fromEntries(LOOKS.map(k => [k, cut(style.getPropertyValue(k), 160)]).filter(([, v]) => v && v !== 'none' && v !== 'normal')), flex: /flex|grid/.test(style.display),
    sides: Object.fromEntries(['padding-top', 'padding-right', 'padding-bottom', 'padding-left', 'margin-top', 'margin-bottom', 'border-top-left-radius', 'border-top-right-radius', 'border-bottom-left-radius', 'border-bottom-right-radius', 'row-gap', 'column-gap', 'font-size'].map(k => [k, parseFloat(style.getPropertyValue(k)) || 0])),
    rect: { x, y, width: box.width, height: box.height }, view: { width: win.top === win ? win.innerWidth : 0, height: win.top === win ? win.innerHeight : 0 }, parent: !!el.parentElement && el.parentElement !== doc.documentElement,
  };
})
