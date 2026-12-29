// Runs inside a page, out of reach of the page's own scripts. Describes what a person could read or use, and finds those things again.
(() => {
  // The tag is new for every page, so a name given to something on one page never fits anything on another.
  const S = globalThis.__outline ??= { refs: new Map(), ids: new WeakMap(), next: 1, tag: [...crypto.getRandomValues(new Uint8Array(4))].map(n => 'bcdfghjkmnpqrstvwxz'[n % 19]).join('') };
  // What you type here is nobody else's business, whatever the page calls the field.
  const secret = e => e.tagName === 'INPUT' && (e.type === 'password' || /\b(current-password|new-password|one-time-code|cc-(number|csc|exp))\b/i.test(e.getAttribute('autocomplete') ?? ''));
  const clean = t => (t ?? '').replace(/\s+/g, ' ').trim();
  const NAMES = { A: 'link', BUTTON: 'button', SELECT: 'list', TEXTAREA: 'text field', SUMMARY: 'button', IMG: 'image', NAV: 'navigation', MAIN: 'main', HEADER: 'header', FOOTER: 'footer', FORM: 'form', DIALOG: 'dialog', TABLE: 'table', TR: 'row', LI: 'item' };
  const INPUTS = { checkbox: 'checkbox', radio: 'radio', button: 'button', submit: 'button', reset: 'button', range: 'slider', file: 'file field', password: 'password field', hidden: null };
  const ROLES = new Set(['button', 'link', 'checkbox', 'radio', 'switch', 'tab', 'menuitem', 'option', 'combobox', 'textbox', 'searchbox', 'slider', 'dialog', 'alert', 'treeitem']);
  const USABLE = new Set(['link', 'button', 'list', 'text field', 'checkbox', 'radio', 'slider', 'file field', 'password field', 'switch', 'tab', 'menuitem', 'option', 'combobox', 'textbox', 'searchbox', 'treeitem']);
  const kind = e => {
    if (secret(e)) return 'password field';
    const role = e.getAttribute('role'); if (ROLES.has(role)) return role;
    if (/^H[1-6]$/.test(e.tagName)) return 'heading ' + e.tagName[1];
    if (e.tagName === 'A') return e.hasAttribute('href') ? 'link' : null;
    if (e.tagName === 'INPUT') return e.type in INPUTS ? INPUTS[e.type] : 'text field';
    if (e.isContentEditable && !e.parentElement?.isContentEditable) return 'text field';
    return NAMES[e.tagName] ?? (e.hasAttribute('onclick') || (e.tabIndex >= 0 && getComputedStyle(e).cursor === 'pointer') ? 'button' : null);
  };
  const name = e => clean(e.getAttribute('aria-label') || (e.getAttribute('aria-labelledby') ?? '').split(/\s+/).map(i => i && document.getElementById(i)?.textContent).filter(Boolean).join(' ')
    || (e.labels?.length ? [...e.labels].map(l => l.textContent).join(' ') : '') || e.getAttribute('alt') || (/^(button|submit|reset)$/.test(e.type) ? e.value : '') || (/^(INPUT|TEXTAREA|SELECT)$/.test(e.tagName) ? '' : e.innerText) || e.getAttribute('placeholder') || e.getAttribute('title')).slice(0, 160);
  const idOf = e => { let i = S.ids.get(e); if (!i) { i = `${S.tag}${S.next++}`; S.ids.set(e, i); S.refs.set(i, new WeakRef(e)); } return i; };
  const seen = e => e.checkVisibility ? e.checkVisibility({ visibilityProperty: true, opacityProperty: true }) : true;

  S.read = (limit = 14000) => {
    const out = []; let size = 0, cut = false;
    const put = (depth, t) => { if (size > limit) { cut = true; return; } const l = '  '.repeat(Math.min(depth, 8)) + '- ' + t; out.push(l); size += l.length + 1; };
    const walk = (node, depth) => {
      if (cut) return;
      if (node.nodeType === 3) { const t = clean(node.data); if (t) put(depth, t.slice(0, 600)); return; }
      if (node.nodeType !== 1 || /^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE|SVG|HEAD)$/i.test(node.tagName) || node.getAttribute('aria-hidden') === 'true' || !seen(node)) return;
      if (node.tagName === 'IFRAME') { let d; try { d = node.contentDocument; } catch {} put(depth, `embedded page ${JSON.stringify(node.title || node.src.slice(0, 120))}${d ? '' : ' (from another site, not readable)'}`); if (d?.body) walk(d.body, depth + 1); return; }
      const k = kind(node);
      if (k) {
        const usable = USABLE.has(k), text = name(node), extra = [];
        if (k === 'password field') extra.push(node.value ? 'filled in' : 'empty');
        else if (/^(INPUT|TEXTAREA)$/.test(node.tagName) && !/checkbox|radio|button|submit|reset|file/.test(node.type)) extra.push('value ' + JSON.stringify(node.value.slice(0, 200)));
        if (node.tagName === 'SELECT') extra.push('chosen ' + JSON.stringify(clean(node.selectedOptions[0]?.textContent)), 'options ' + JSON.stringify([...node.options].slice(0, 40).map(o => clean(o.textContent))));
        if (node.checked || node.getAttribute('aria-checked') === 'true') extra.push('checked');
        if (node.disabled || node.getAttribute('aria-disabled') === 'true') extra.push('disabled');
        const x = node.getAttribute('aria-expanded'); if (x) extra.push(x === 'true' ? 'open' : 'closed');
        const own = usable || /^(heading|image)/.test(k);
        put(depth, `${k}${own && text ? ' ' + JSON.stringify(text) : ''}${usable ? ` [${idOf(node)}]` : ''}${extra.length ? ' (' + extra.join(', ') + ')' : ''}`);
        if (own) { if (!/^(INPUT|TEXTAREA|SELECT)$/.test(node.tagName)) for (const c of node.querySelectorAll('a[href],button,input,select,textarea')) walk(c, depth + 1); return; }
        depth++;
      }
      if (node.shadowRoot) for (const c of node.shadowRoot.childNodes) walk(c, depth);
      // A run of plain text and inline tags reads as one line.
      const plain = node.childNodes.length > 1 && ![...node.querySelectorAll('*')].some(c => kind(c) || c.shadowRoot || !/^(B|I|EM|STRONG|SPAN|CODE|SMALL|BR|MARK|U|S|TIME|ABBR|SUB|SUP|KBD)$/.test(c.tagName));
      if (plain) { const t = clean(node.innerText); if (t) put(depth, t.slice(0, 1200)); return; }
      for (const c of node.childNodes) walk(c, depth);
    };
    if (document.body) walk(document.body, 0);
    return out.join('\n') + (cut ? '\n- (the page continues; scroll or narrow it down)' : '');
  };

  const find = id => { const e = S.refs.get(id)?.deref(); return e?.isConnected ? e : null; }, lost = id => ({ error: String(id).startsWith(S.tag) ? `${id} is no longer on the page. Read the page again.` : 'The page in front changed. Read the page again.' });
  S.point = id => {
    const e = find(id); if (!e) return lost(id);
    if (e.disabled) return { error: `${id} is disabled.` };
    e.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' });
    const r = [...e.getClientRects()].find(r => r.width > 1 && r.height > 1); if (!r) return { error: `${id} is not visible.` };
    let x = r.left + r.width / 2, y = r.top + r.height / 2;
    let top = document.elementFromPoint(x, y); while (top?.shadowRoot?.elementFromPoint(x, y) && top.shadowRoot.elementFromPoint(x, y) !== top) top = top.shadowRoot.elementFromPoint(x, y);
    if (e.ownerDocument === document && top && top !== e && !e.contains(top) && !top.contains(e) && ![...(e.labels ?? [])].some(l => l.contains(top))) return { error: `${id} is covered by something else.`, over: clean(top.innerText || top.tagName).slice(0, 80) };
    for (let w = e.ownerDocument.defaultView; w !== window && w.frameElement; w = w.parent) { const f = w.frameElement.getBoundingClientRect(); x += f.left; y += f.top; }
    return { x, y };
  };
  S.focus = (id, text) => {
    const e = find(id); if (!e) return lost(id);
    if (secret(e)) return { error: 'AI may not fill in passwords here. Ask the person to type it.' };
    if (e.type === 'file') return { error: 'Files have to be chosen by the person.' };
    if (e.disabled || e.readOnly) return { error: `${id} cannot be changed.` };
    if (e.tagName === 'SELECT') {
      const o = [...e.options].find(o => clean(o.textContent) === clean(text) || o.value === text); if (!o) return { error: `There is no option called ${JSON.stringify(text)}.` };
      e.value = o.value; e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); return { done: true };
    }
    if (!/^(INPUT|TEXTAREA)$/.test(e.tagName) && !e.isContentEditable) return { error: `${id} is not a text field.` };
    e.scrollIntoView({ block: 'center', behavior: 'instant' }); e.focus();
    if (e.select) e.select(); else { const r = document.createRange(); r.selectNodeContents(e); const s = getSelection(); s.removeAllRanges(); s.addRange(r); }
    return { ok: true };
  };
  S.has = text => clean(document.body?.innerText).toLowerCase().includes(clean(text).toLowerCase());
  return true;
})();
