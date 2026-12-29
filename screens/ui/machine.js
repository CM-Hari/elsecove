// The machine whose start page you are on: its processor over the last five minutes, and how full it is.
import { h } from './dom.js';

const SPANS = [1, 2, 5], GAP = 12000, NS = 'http://www.w3.org/2000/svg'; // the line starts with one minute and widens to five; a longer pause than GAP was not measured, so the line stops there
const gb = n => { const v = n / 1e9; return v >= 1000 ? `${(v / 1000).toFixed(1)} TB` : `${v >= 10 ? Math.round(v) : v.toFixed(1)} GB`; }, rate = n => (n < 1e6 ? `${Math.round(n / 1e3)} kB/s` : `${(n / 1e6).toFixed(1)} MB/s`), per = v => `${Math.round(v * 100)}%`;

export function startMachine() {
  let beats = [], picked = null, span = SPANS[0];
  const path = name => { const p = document.createElementNS(NS, 'path'); p.setAttribute('class', name); return p; }, svg = document.createElementNS(NS, 'svg'), grid = path('rules'), area = path('fill'), line = path('trace');
  svg.setAttribute('viewBox', '0 0 1000 100'); svg.setAttribute('preserveAspectRatio', 'none'); svg.setAttribute('aria-hidden', 'true'); grid.setAttribute('d', 'M0 0H1000M0 50H1000M0 100H1000'); svg.append(grid, area, line);
  const value = h('b', {}), peak = h('span', { class: 'peak' }), cores = h('span', {}), tip = h('div', { class: 'tip', hidden: true }), rule = h('i', { class: 'rule', hidden: true }), wait = h('p', { class: 'wait' }, 'Reading…');
  const from = h('span', {}), plot = h('div', { class: 'plot', role: 'img' }, svg, rule, tip, wait), meter = name => { const word = h('b', {}, '…'), bar = h('i', {}); return { word, bar, el: h('div', { class: 'meter' }, h('span', {}, name), word, bar) }; };
  const memory = meter('Memory'), disk = meter('Disk'), down = h('b', {}), up = h('b', {}), net = h('div', { class: 'meter' }, h('span', {}, 'Network'), h('span', { class: 'ways' }, h('span', {}, 'in ', down), h('span', {}, 'out ', up)));
  const el = h('section', { class: 'vitals', 'aria-label': 'How busy it is' }, h('div', { class: 'load' }, h('header', {}, value, h('span', {}, 'processor'), h('span', { class: 'gap' }), peak, cores), plot, h('div', { class: 'scale', 'aria-hidden': 'true' }, from, h('span', {}, 'now'))), h('div', { class: 'meters' }, memory.el, disk.el, net));

  const end = () => beats.at(-1)?.at ?? 0, x = b => 1000 - (end() - b.at) / (span * 60e3) * 1000, y = b => 100 - b.cpu * 100;
  const fill = (m, part, word) => { m.el.hidden = part == null; if (part == null) return; m.word.textContent = word; m.bar.style.setProperty('--v', per(part)); m.el.classList.toggle('full', part >= .9); };
  function draw() {
    const age = beats.length ? end() - beats[0].at : 0; span = SPANS.find(m => age <= m * 60e3) ?? SPANS.at(-1); from.textContent = `${span} min ago`;
    const runs = []; let was = null; for (const b of beats) { if (!was || b.at - was.at > GAP) runs.push([]); runs.at(-1).push(b); was = b; }
    const at = b => `${x(b).toFixed(1)} ${y(b).toFixed(1)}`, along = r => r.map(at).join('L'); line.setAttribute('d', runs.map(r => `M${along(r)}`).join('')); area.setAttribute('d', runs.map(r => `M${x(r[0]).toFixed(1)} 100L${along(r)}L${x(r.at(-1)).toFixed(1)} 100Z`).join(''));
    const top = beats.length ? Math.max(...beats.map(b => b.cpu)) : 0, now = beats.at(-1); wait.hidden = beats.length > 1; value.textContent = now ? per(now.cpu) : '…'; peak.textContent = beats.length > 9 ? `highest ${per(top)}` : '';
    plot.setAttribute('aria-label', now ? `Processor over the last ${span === 1 ? 'minute' : `${span} minutes`}. Now ${per(now.cpu)}, highest ${per(top)}.` : 'Processor. No reading yet.'); point();
  }
  // Point at the line to read any moment of it.
  function point() {
    const b = picked == null || beats.length < 2 ? null : beats.reduce((a, b) => (Math.abs(x(b) - picked) < Math.abs(x(a) - picked) ? b : a)); rule.hidden = tip.hidden = !b; if (!b) return;
    const left = x(b) / 10; rule.style.setProperty('left', `${left}%`); rule.style.setProperty('--at', `${y(b)}%`); tip.style.setProperty('left', `${left}%`); tip.classList.toggle('before', left > 50); tip.replaceChildren(h('b', {}, per(b.cpu)), ` at ${new Date(b.at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' })}`);
  }
  plot.addEventListener('pointermove', e => { const r = plot.getBoundingClientRect(); picked = (e.clientX - r.left) / r.width * 1000; point(); }); plot.addEventListener('pointerleave', () => { picked = null; point(); });

  function tell(now) {
    cores.textContent = now?.cores ? `${now.cores} cores` : ''; if (now?.memory) fill(memory, now.memory.used / now.memory.total, `${(now.memory.used / 2 ** 30).toFixed(1)} of ${Math.round(now.memory.total / 2 ** 30)} GB`);
    net.hidden = !now?.net; if (now?.net) { down.textContent = rate(now.net.in); up.textContent = rate(now.net.out); }
  }
  return {
    el,
    show({ beats: all, now }, health) { beats = all; fill(memory, health?.memory == null ? null : health.memory / 100, `${health?.memory}%`); tell(now); fill(disk, health?.room ? 1 - health.room.free / health.room.total : null, health?.room && `${gb(health.room.free)} free of ${gb(health.room.total)}`); draw(); },
    add({ beats: [b], now }) { if (!b) return; beats = [...beats.filter(o => b.at - o.at < SPANS.at(-1) * 60e3 && o.at < b.at), b]; tell(now); draw(); },
  };
}
