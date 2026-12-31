// Puts the parts together. The main process sends the whole state after every change, and each part redraws only what differs.
import { $, act, calm, h, icon } from './dom.js';
import { startCommand } from './command.js';
import { startConnect } from './connect.js';
import { startDock } from './dock.js';
import { startHome } from './home.js';
import { startNet } from './net.js';
import { startNotes } from './notes.js';
import { startPick } from './pick.js';
import { startServers } from './servers.js';
import { startSide } from './side.js';
import { startWelcome } from './welcome.js';

const GAP = 8, BAR = 44, STRIP = 56, TOP = 48, HEAD = 40, GLIDE = 260; // must match app/main.mjs
const body = document.body.classList, root = document.documentElement.style;
const READ = 400; // a question that has just appeared, or just changed, takes no answer yet: that click was meant for something else
let state = null, gliding, read = { key: '', at: 0 };

const servers = startServers({ go: name => side.go(name), toast: t => side.toast(t), here: () => state.here, before: () => { command.shut({ stay: true }); tools.shut({ stay: true }); } });
const tools = startConnect({ state: () => state, before: () => { command.shut({ stay: true }); servers.shut({ stay: true }); } });
const command = startCommand({ state: () => state, openServers: servers.open, openTools: tools.open });
const openCommand = o => command.open(o);
const side = startSide({ openCommand, openServers: servers.open, openTools: tools.open }), home = startHome({ openCommand, openServers: servers.open, openTools: tools.open, go: name => side.go(name), state: () => state });

const net = startNet(), dock = startDock({ panes: { net, notes: startNotes({ openTools: () => tools.open() }) } });
const pick = startPick({ before: () => { command.shut({ stay: true }); servers.shut({ stay: true }); tools.shut({ stay: true }); } });
const welcome = startWelcome({ state: () => state });

window.bridge.onState(s => { const old = state; state = s; draw(old); });
window.bridge.onEvent((name, data) => {
  if (name === 'key') welcome.key(data); else if (name === 'servers') servers.open(); else if (name === 'tools') tools.open();
  else if (name === 'command') { servers.shut({ stay: true }); tools.shut({ stay: true }); if (command.isOpen()) command.shut(); else { act('raise', true); command.opened(data); } } // said again, because the word about closing may arrive after a quick second press
  else if (name === 'picked') pick.open(data); else if (name === 'traced') pick.traced(data); else if (name === 'unpick') pick.shut();
  else if (name === 'curl') { net.curl(data); if (state) dock.draw(state); } else if (name === 'toast') side.toast(data); else if (name === 'look') { servers.shut(); tools.shut(); if (command.isOpen()) command.shut(); side.openLook(data); }
  else if (name === 'pulse') home.pulse(data);
  else if (name === 'focusFind') setTimeout(() => { finder.focus(); finder.select(); }, 30);
});

function draw(old) {
  const s = state, tab = s.tabs.find(t => t.id === s.active), me = s.spaces.find(x => x.name === s.space);
  if (old && old.side !== s.side) { body.add('gliding'); clearTimeout(gliding); gliding = setTimeout(() => body.remove('gliding'), GLIDE + 60); }
  if (old && old.space !== s.space && !calm()) recolour();
  root.setProperty('--hue', me.hue); root.setProperty('--tone', me.tone);
  body.toggle('mac', s.mac); body.toggle('full', s.full); body.toggle('strip', !s.side);
  body.toggle('loading-page', !!tab?.loading); body.toggle('driven', !!tab?.ai); body.toggle('live', !!tab && !tab.error);

  const bar = s.prompt ? { ...s.prompt, ai: true } : tab?.notice, find = !bar && tab?.find;
  $('#notice').hidden = !bar; $('#find').hidden = !find; pick.draw(s, !!(bar || find));
  if (bar) {
    const key = `${bar.ai ? 'ai' : 'page'}${bar.id}`, p = $('#notice p'); if (read.key !== key) read = { key, at: performance.now() }; p.textContent = p.title = bar.text; $('#notice .yes').textContent = bar.yes; $('#notice .no').textContent = bar.ai ? 'Deny' : 'Not now';
    const reply = yes => { if (performance.now() - read.at < READ) return; if (bar.ai) act('prompt', { id: bar.id, yes }); else act('notice', { id: bar.id, yes }); }; $('#notice .yes').onclick = () => reply(true); $('#notice .no').onclick = () => reply(false);
  }
  if (find) { if (document.activeElement !== finder) finder.value = find.text; $('#find span').textContent = !find.text ? '' : find.of ? `${find.at} of ${find.of}` : find.of === 0 ? 'No matches' : ''; }
  root.setProperty('--w', s.width + 'px'); root.setProperty('--bar', bar || find || s.pick ? BAR + GAP + 'px' : '0px');
  const low = s.dock.side === 'bottom'; root.setProperty('--dock', s.dock.size + 'px'); root.setProperty('--below', s.dock.open && low ? s.dock.size + 'px' : '0px'); root.setProperty('--beside', s.dock.open && !low ? s.dock.size + GAP + 'px' : '0px'); body.toggle('paned', s.dock.live);
  hole(); side.draw(s); dock.draw(s); home.draw(); servers.draw(); tools.draw(); welcome.draw(old); document.documentElement.classList.remove('welcoming'); drawAsk(s.ask);
}

// The page sits under the interface whenever the command bar or a dialog is open, so the coloured frame needs a page-shaped hole in it.
function hole() {
  const s = state; if (!s) return;
  const bar = $('#notice').hidden && $('#find').hidden && $('#pickbar').hidden ? 0 : BAR + GAP, x = s.side ? s.width : STRIP, y = (s.side ? GAP : TOP) + bar, R = innerWidth - GAP, B = innerHeight - GAP, d = s.dock, low = d.side === 'bottom', c = 10;
  const cut = (x, y, r, b) => `M${x + c} ${y}H${r - c}A${c} ${c} 0 0 1 ${r} ${y + c}V${b - c}A${c} ${c} 0 0 1 ${r - c} ${b}H${x + c}A${c} ${c} 0 0 1 ${x} ${b - c}V${y + c}A${c} ${c} 0 0 1 ${x + c} ${y}Z`;
  const page = cut(x, y, d.open && !low ? R - d.size - GAP : R, d.open && low ? B - d.size : B), pane = !d.live ? '' : low ? cut(x, B - d.size + HEAD, R, B) : cut(R - d.size, y + HEAD, R, B);
  $('#tint').style.clipPath = `path(evenodd, "M0 0H${innerWidth}V${innerHeight}H0Z ${page} ${pane}")`;
}
addEventListener('resize', hole);

// The old colour fades away over the new one, instead of running through every colour in between.
function recolour() {
  const now = $('#tint'), old = now.cloneNode(); old.removeAttribute('id'); old.className = 'tint old'; for (const k of ['--hue', '--tone']) old.style.setProperty(k, root.getPropertyValue(k));
  now.after(old); old.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 320, easing: 'ease-out' }).onfinish = () => old.remove();
}

let asked = null;
function drawAsk(q) {
  const box = $('#ask');
  if (!q) { if (box.open) box.close(); asked = null; return; }
  if (asked === q.id) return; asked = q.id; command.shut({ stay: true });
  const field = box.querySelector('input'), yes = box.querySelector('.yes');
  const known = q.prompt.match(/fingerprint is:?\s*([^\s.]+)/i)?.[1], asks = q.prompt.match(/authenticity of host '([^']+)'/i)?.[1] ?? q.prompt.match(/^\s*\(?([^\s()']+@[^\s()']+?)[')]/)?.[1] ?? '', who = asks || q.server; // the way to a server can lead through another one, which has its own questions
  box.querySelector('h2').textContent = q.confirm ? `Is this really ${who}?` : q.notice ? `${q.server} is waiting for you` : `Log in to ${who}`;
  box.querySelector('p').textContent = q.confirm && known ? `You have not connected to it from this computer before. Compare its fingerprint with the one from whoever runs the server.\n\n${known}${asks && !asks.includes(q.server) ? `\n\nIt is on the way to ${q.server}.` : ''}` : q.prompt.trim();
  field.hidden = q.confirm || q.notice; field.value = ''; yes.hidden = q.notice; yes.textContent = q.confirm ? 'Yes, connect' : 'Log in';
  // When you were just typing somewhere else, keys count only after a short pause, so nothing you type for a page ends up here.
  let ready = !q.busy, wait; const settle = () => { clearTimeout(wait); wait = setTimeout(() => { ready = true; }, 500); }; settle(); box.onkeydown = box.onbeforeinput = e => { if (!ready) { e.preventDefault(); e.stopPropagation(); settle(); } };
  const reply = answer => { if (!ready) return; field.value = ''; act('answer', { id: q.id, answer }); };
  box.querySelector('form').onsubmit = e => { e.preventDefault(); reply(q.confirm ? 'yes' : field.value); };
  box.querySelector('.no').onclick = () => reply(q.confirm ? 'no' : null); box.oncancel = e => { e.preventDefault(); reply(q.confirm ? 'no' : null); };
  if (!box.open) box.showModal(); (q.confirm ? box.querySelector('.no') : field).focus();
}

const finder = $('#find input');
for (const [id, name] of [['#findup', 'up'], ['#finddown', 'down'], ['#findshut', 'close']]) $(id).append(icon(name));
finder.oninput = () => act('find', { text: finder.value });
finder.onkeydown = e => { if (e.key === 'Escape') act('findDone'); };
$('#find').onsubmit = e => { e.preventDefault(); act('find', { text: finder.value, again: true }); };
finder.addEventListener('keydown', e => { if (e.key === 'Enter' && e.shiftKey) { e.preventDefault(); act('find', { text: finder.value, again: true, back: true }); } });
$('#findup').onclick = () => act('find', { text: finder.value, again: true, back: true }); $('#finddown').onclick = () => act('find', { text: finder.value, again: true }); $('#findshut').onclick = () => act('findDone');
act('ready');
