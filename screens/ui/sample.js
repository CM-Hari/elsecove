// The page that the welcome shows in its small window: a clock with the real time, so you can see that the page is alive. A phone, a comment and a terminal come to it when you ask for them.
import { calm, h, icon } from './dom.js';

const NS = 'http://www.w3.org/2000/svg', svg = (tag, props, ...kids) => { const e = document.createElementNS(NS, tag); for (const [k, v] of Object.entries(props)) e.setAttribute(k, v); e.append(...kids); return e; };
const rest = ms => new Promise(r => setTimeout(r, calm() ? Math.min(ms, 60) : ms));

function dial() {
  const marks = Array.from({ length: 60 }, (_, i) => svg('rect', i % 5 ? { x: -.5, y: -92, width: 1, height: 4, transform: `rotate(${i * 6})`, class: 'min' } : { x: -1.75, y: -92, width: 3.5, height: 13, transform: `rotate(${i * 6})` }));
  const hand = (cls, x, y, width, height) => svg('g', { class: cls }, svg('rect', { x, y, width, height })), hour = hand('hour', -2.75, -52, 5.5, 64), minute = hand('minute', -2, -80, 4, 94), second = hand('second', -.75, -84, 1.5, 108);
  const face = svg('svg', { viewBox: '-100 -100 200 200', class: 'dial', 'aria-hidden': 'true' }, svg('circle', { r: 97, class: 'rim' }), ...marks, hour, minute, second, svg('circle', { r: 3.2, class: 'nut' }));
  const turn = now => { const s = now.getSeconds(), m = now.getMinutes(), t = now.getHours() % 12; for (const [e, a] of [[hour, t * 30 + m / 2], [minute, m * 6 + s / 10], [second, s * 6]]) e.setAttribute('transform', `rotate(${a})`); return s * 6; };
  return { face, turn, second };
}

export function startSample({ place }) {
  const big = dial(), small = dial(), time = h('i'), page = h('div', { class: 'clock' }, h('header', {}, h('b', {}, 'Clock'), time), big.face);
  const url = h('span', { class: 'url' }), phone = h('div', { class: 'handy', inert: true }, h('div', { class: 'glass' }, h('div', { class: 'hole' }), small.face, h('div', { class: 'urlbar' }, url)));
  const box = h('div', { class: 'aim' }, h('b', {}, 'Second hand')), words = h('div', { class: 'words' }), save = h('span', { class: 'yes' }, 'Save comment'), card = h('div', { class: 'remark' }, h('b', {}, 'Second hand'), words, h('div', {}, h('span', { class: 'no' }, 'Cancel'), save));
  const lines = h('pre'), shell = h('div', { class: 'shell', inert: true }, h('header', {}, icon('code'), 'Terminal'), lines);
  const el = h('div', { class: 'sample' }, page, box, card, shell); let ticking, angle = 0, turnNo = 0, shellNo = 0;

  function tick() {
    const now = new Date(); angle = big.turn(now); small.turn(now); time.textContent = now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });
    if (el.classList.contains('aiming')) aim();
  }
  // The box goes with the hand while it moves, as it does on a real page.
  function aim() {
    const r = big.face.getBoundingClientRect(), o = el.getBoundingClientRect(), u = r.width / 200, a = angle * Math.PI / 180, X = [Math.sin(a) * 84, -Math.sin(a) * 24], Y = [-Math.cos(a) * 84, Math.cos(a) * 24], pad = 3;
    const x = r.x - o.x + (100 + Math.min(...X)) * u - pad, y = r.y - o.y + (100 + Math.min(...Y)) * u - pad;
    box.style.transform = `translate(${x}px, ${y}px)`; box.style.width = `${Math.abs(X[0] - X[1]) * u + pad * 2}px`; box.style.height = `${Math.abs(Y[0] - Y[1]) * u + pad * 2}px`;
  }
  async function type(into, text, pace, still) { for (const c of text) { if (!still()) return; into.append(c); await rest(pace + (c === ' ' ? 30 : 0)); } }

  const sample = {
    el, phone,
    start(port) { url.textContent = `localhost:${port}`; clearInterval(ticking); tick(); ticking = setInterval(tick, 1000); },
    stop() { clearInterval(ticking); turnNo++; shellNo++; },
    togglePhone() { const on = phone.classList.toggle('up'); return on; },
    toggleShell() {
      const on = shell.classList.toggle('up'), mine = ++shellNo, still = () => mine === shellNo; el.classList.toggle('low', on); if (!on) return false;
      const { at, folder, port } = place(); lines.replaceChildren(h('i', {}, `${at} ${folder} $ `)); (async () => { await rest(420); await type(lines, 'npm run dev', 46, still); await rest(260); if (still()) lines.append(`\n\n  Ready on http://localhost:${port}\n\n`, h('i', {}, `${at} ${folder} $ `), h('u')); })();
      return true;
    },
    // Points at the second hand, writes a comment, and the hand does what it says.
    async comment() {
      const mine = ++turnNo, still = () => mine === turnNo; el.classList.remove('red', 'aiming', 'asking', 'beside'); words.replaceChildren(); save.classList.remove('down');
      if (el.clientWidth < 640) { phone.classList.remove('up'); el.classList.add('beside'); await rest(500); if (!still()) return; } // in a small window there is only room for the comment
      aim(); void box.offsetWidth; el.classList.add('aiming'); await rest(520); if (!still()) return; el.classList.add('asking'); await rest(360); await type(words, 'Make this hand red', 42, still); if (!still()) return;
      await rest(380); save.classList.add('down'); await rest(170); if (!still()) return; el.classList.remove('aiming', 'asking'); await rest(420); if (still()) { el.classList.add('red'); el.classList.remove('beside'); }
    },
    redden() { el.classList.add('red'); }, calmDown() { turnNo++; el.classList.remove('aiming', 'asking', 'beside'); if (shell.classList.contains('up')) sample.toggleShell(); phone.classList.remove('up'); },
  };
  return sample;
}
