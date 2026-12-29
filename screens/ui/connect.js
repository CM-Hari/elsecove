// The AI tools window: how to let a tool on this computer use the browser, and which ones are using it now.
import { NAME } from './brand.mjs';
import { $, act, h, icon } from './dom.js';

const WAYS = [['claude', 'Claude Code', 'Run this in a terminal'], ['codex', 'Codex', 'Run this in a terminal'], ['json', 'Cursor and others', 'Add this to the MCP settings of the tool']];

export function startConnect({ state, before }) {
  const box = $('#tools'), tabs = h('div', { class: 'subtabs', role: 'tablist', 'aria-label': 'Tool' }), how = h('p', { class: 'at' }), text = h('pre', { class: 'code', tabindex: '0' }), copy = h('button', { class: 'no', onclick: take }), live = h('section', { class: 'linked' });
  let chosen = 'claude', copied = false, drawn = '', later;

  box.append(h('header', {}, h('div', {}, h('h2', {}, 'AI tools'), h('p', {}, 'Let your own AI tool open, test and debug pages here')), h('button', { class: 'icon', 'aria-label': 'Close', title: 'Close', onclick: () => shut() }, icon('close'))),
    tabs, h('section', { class: 'setup' }, h('div', { class: 'title' }, how, h('span', { class: 'gap' }), copy), text), live, h('footer', {}, `${NAME} asks you before it lets a tool in. It sends nothing to an AI service itself.`));

  // The command is on screen before you copy it, so you can see what you are about to run.
  async function choose(kind) { chosen = kind; copied = false; drawn = ''; draw(); const t = await act('setup', kind); if (chosen === kind) text.textContent = t ?? ''; }
  async function take() { if (!await act('copySetup', chosen)) return; copied = true; drawn = ''; draw(); clearTimeout(later); later = setTimeout(() => { copied = false; drawn = ''; draw(); }, 2500); }
  function draw() {
    if (!box.open) return; const on = state()?.tools ?? [], stamp = JSON.stringify([on, chosen, copied]); if (stamp === drawn) return; drawn = stamp;
    const held = box.contains(document.activeElement) && document.activeElement.dataset.key, [, name, where] = WAYS.find(w => w[0] === chosen);
    tabs.replaceChildren(...WAYS.map(([kind, label]) => h('button', { role: 'tab', 'data-key': kind, 'aria-selected': String(kind === chosen), onclick: () => choose(kind) }, label)));
    how.textContent = where; copy.textContent = copied ? 'Copied' : 'Copy'; copy.dataset.key = 'copy'; copy.setAttribute('aria-label', copied ? 'Copied' : `Copy the setup for ${name}`); text.setAttribute('aria-label', `Setup for ${name}`);
    live.replaceChildren(h('div', { class: 'title' }, h('h2', {}, 'Connected now'), on.length > 0 && h('span', { class: 'n' }, on.length)), ...(on.length ? on.map(t => h('div', { class: 'tr' }, h('span', { class: 'lamp' }), h('span', { class: 'name' }, t.name), h('button', { class: 'no', 'data-key': `off ${t.id}`, 'aria-label': `Disconnect ${t.name}`, onclick: () => act('dropTool', t.id) }, 'Disconnect'))) : [h('p', { class: 'foot' }, 'No tool is connected')]));
    if (held) box.querySelector(`[data-key="${CSS.escape(held)}"]`)?.focus();
  }
  function open() { if (box.open) return; before(); act('raise', 'focus'); box.showModal(); choose(chosen); copy.focus(); }
  function shut({ stay } = {}) { if (!box.open) return; box.close(); if (!stay) act('raise', false); }
  box.addEventListener('cancel', e => { e.preventDefault(); shut(); });
  box.addEventListener('mousedown', e => { if (e.target === box) shut(); });
  return { open, shut, draw, isOpen: () => box.open };
}
