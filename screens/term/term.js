// The terminal's own page. What a program prints is shown and nothing more: it cannot set the clipboard, start downloads or open links by itself.
import { Terminal } from './xterm.mjs';
import { FitAddon } from './addon-fit.mjs';
import { WebLinksAddon } from './addon-web-links.mjs';
import { tell } from './tell.mjs';

const $ = s => document.querySelector(s), shell = window.shell, screens = new Map(), mac = /Mac/.test(navigator.platform), dark = matchMedia('(prefers-color-scheme: dark)');
const el = (tag, cls, text = '') => { const e = document.createElement(tag); if (cls) e.className = cls; e.textContent = text; return e; };
let state = null;

const LIGHT = { black: '#2b2b33', red: '#b3261e', green: '#1f7a37', yellow: '#8a5a00', blue: '#2257c4', magenta: '#8b35a8', cyan: '#0f7480', white: '#6b6b76', brightBlack: '#5c5c67', brightRed: '#c9362d', brightGreen: '#2a8f45', brightYellow: '#9c6a08', brightBlue: '#3a6fdc', brightMagenta: '#a04abd', brightCyan: '#1a8794', brightWhite: '#2b2b33' };
const DARK = { black: '#3a3a44', red: '#f28b82', green: '#84d69a', yellow: '#f0cc7a', blue: '#8ab4f8', magenta: '#d7a3f0', cyan: '#7fd8e2', white: '#d6d6de', brightBlack: '#8a8a96', brightRed: '#f6aea8', brightGreen: '#a5e4b5', brightYellow: '#f6dda3', brightBlue: '#aecbfa', brightMagenta: '#e5c2f6', brightCyan: '#a5e6ed', brightWhite: '#ffffff' };
const colour = name => { const p = el('i'); p.style.color = `var(${name})`; document.body.append(p); const c = getComputedStyle(p).color; p.remove(); const x = document.createElement('canvas').getContext('2d'); x.fillStyle = c; x.fillRect(0, 0, 1, 1); return '#' + [...x.getImageData(0, 0, 1, 1).data].slice(0, 3).map(n => n.toString(16).padStart(2, '0')).join(''); };
const theme = () => { const accent = colour('--accent'); return { ...(dark.matches ? DARK : LIGHT), background: colour('--card'), foreground: colour('--ink'), cursor: accent, cursorAccent: colour('--card'), selectionBackground: accent + '55' }; };

function add(id) {
  const box = el('div', 'screen'), hint = $('#hint'); $('#screens').append(box);
  const term = new Terminal({ fontFamily: 'ui-monospace, "SF Mono", Menlo, Consolas, monospace', fontSize: 12.5, lineHeight: 1.25, scrollback: 5000, cursorBlink: true, minimumContrastRatio: 4.5, theme: theme(),
    // Links a program labels itself can say one thing and go somewhere else, so the real address is always shown first.
    linkHandler: { activate: (e, url) => go(e, url), hover: (_, url) => tip(url), leave: () => tip() } });
  const go = (e, url) => { if ((mac ? e.metaKey : e.ctrlKey) && /^https?:\/\//i.test(url)) shell.link(id, url); }, tip = url => { hint.hidden = !url; hint.textContent = url ? `${tell(url)}  (${mac ? '⌘' : 'Ctrl'} click to open)` : ''; };
  const fit = new FitAddon(); term.loadAddon(fit); term.loadAddon(new WebLinksAddon(go, { hover: (_, url) => tip(url), leave: () => tip() }));
  term.open(box); term.onData(d => shell.type(id, d)); term.onBinary(d => shell.type(id, d)); term.onResize(({ cols, rows }) => shell.size(id, cols, rows)); let named, last = ''; term.onTitleChange(t => { last = t.slice(0, 200); named ??= setTimeout(() => { named = null; if (screens.has(id)) shell.title(id, last); }, 200); }); // a program can change it thousands of times a second
  // A program may ask for the terminal's colours, and the answer is typed into the shell as if by you. So nobody gets an answer.
  for (const n of [4, 10, 11, 12]) term.parser.registerOscHandler(n, d => d.includes('?'));
  term.attachCustomKeyEventHandler(e => {
    if (e.type !== 'keydown' || !(mac ? e.metaKey : e.ctrlKey && e.shiftKey)) return true;
    const k = e.key.toLowerCase(); if (k === 'k') term.clear(); else if (k === 't') shell.start(); else if (k === 'w') shell.close(id); else return true;
    e.preventDefault(); return false;
  });
  // Pasted text loses hidden control characters and its last line break, so a command never runs before you press Return.
  box.addEventListener('paste', e => { e.preventDefault(); e.stopPropagation(); paste(id, e.clipboardData.getData('text/plain')); }, true);
  for (const k of ['dragover', 'drop']) box.addEventListener(k, e => { e.preventDefault(); e.stopPropagation(); }, true);
  const s = { id, box, term, fit }; screens.set(id, s); return s;
}
export const clean = t => t.replace(/\r\n?/g, '\n').replace(/[\x00-\x08\x0b-\x1f\x7f-\x9f\u200b-\u200f\u202a-\u202e\u2060-\u2069\ufeff]/g, '').replace(/\n+$/, '');
function paste(id, raw) {
  const s = screens.get(id), text = clean(raw), lines = text.split('\n').length; if (!text) return;
  if (lines === 1 || s.term.modes.bracketedPasteMode) { s.term.paste(text); return s.term.focus(); } // the shell itself holds the lines back
  const box = $('#paste'); box.querySelector('p').textContent = `Paste ${lines} lines? Each one runs as soon as it is pasted.`; box.querySelector('pre').textContent = text; box.hidden = false; box.querySelector('.no').focus();
  const shut = yes => { box.hidden = true; if (yes) s.term.paste(text); s.term.focus(); };
  box.onsubmit = e => { e.preventDefault(); shut(true); }; box.querySelector('.no').onclick = () => shut(false); box.onkeydown = e => { if (e.key === 'Escape') shut(false); };
}

function draw() {
  const s = state, tabs = $('#tabs'), root = document.documentElement.style, was = root.getPropertyValue('--hue') + root.getPropertyValue('--tone'); root.setProperty('--hue', s.hue); root.setProperty('--tone', s.tone);
  if (was !== `${s.hue}${s.tone}`) recolour();
  tabs.hidden = s.shells.length < 2;
  tabs.replaceChildren(...s.shells.map(x => { const t = el('div', `tab${x.id === s.front ? ' on' : ''}${x.ended ? ' ended' : ''}`), shut = el('button', '', '×'); t.setAttribute('role', 'tab'); t.setAttribute('aria-selected', String(x.id === s.front)); t.tabIndex = 0; t.append(el('span', '', x.title), shut); shut.setAttribute('aria-label', `Close ${x.title}`); t.onclick = () => shell.front(x.id); t.onkeydown = e => { if (e.key === 'Enter') shell.front(x.id); }; shut.onclick = e => { e.stopPropagation(); shell.close(x.id); }; return t; }));
  for (const [id, x] of screens) x.box.classList.toggle('on', id === s.front);
  for (const x of s.shells) if (x.ended) { const v = screens.get(x.id); if (v && !v.over) { v.over = el('div', 'over'); const b = el('button', '', 'New shell'); b.onclick = () => shell.again(x.id); v.over.append(el('span', '', 'This shell has ended.'), b); v.box.append(v.over); } }
  const none = $('#empty'); none.hidden = s.shells.length > 0; none.querySelector('p').textContent = s.up ? `No shell is open on ${s.place}.` : `Connect to ${s.place} to open a terminal there.`; none.querySelector('button').hidden = !s.up;
  size();
}
function recolour() { const t = theme(); for (const s of screens.values()) s.term.options.theme = t; }
let later; function size() { clearTimeout(later); later = setTimeout(() => { const s = screens.get(state?.front); if (s && innerHeight > 40) { s.fit.fit(); shell.size(s.id, s.term.cols, s.term.rows); } }, 30); }
const focus = () => { const s = screens.get(state?.front); if (s) s.term.focus(); else $('#empty button').focus(); };

$('#empty button').onclick = () => shell.start(); addEventListener('resize', size); dark.addEventListener('change', recolour); addEventListener('focus', focus);
shell.on((what, a, b) => {
  if (what === 'state') { const old = state?.front; state = a; draw(); if (old !== a.front) focus(); }
  else if (what === 'new') add(a);
  else if (what === 'data') { const s = screens.get(a); if (s) s.term.write(b, () => shell.seen(a, b.length)); }
  else if (what === 'gone') { const s = screens.get(a); if (s) { screens.delete(a); s.term.dispose(); s.box.remove(); } }
  else if (what === 'focus') focus();
});
shell.ready();
