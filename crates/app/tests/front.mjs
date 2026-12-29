// What opens over a page has to lie in front of it: the address field, and what ssh asks. Presses the real shortcuts and then the mouse in the middle of the page, and looks who got it.
// Starts the app out of sight and with settings of its own, against a private sshd on this computer with keys made for this run.
// ./dev build -p app && node crates/app/tests/front.mjs <new empty folder>
import { execFileSync, spawn } from 'node:child_process'; import fs from 'node:fs'; import http from 'node:http'; import net from 'node:net'; import os from 'node:os'; import path from 'node:path';
import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url)), root = path.join(here, '../../..'), to = path.resolve(process.argv[2]), program = path.resolve(root, process.env.CARGO_TARGET_DIR ?? 'target', 'debug/app');
const key = `${fs.readFileSync(path.join(root, 'Cargo.toml'), 'utf8').split('[workspace.metadata.product]')[1].match(/^id = "(.+)"/m)[1].toUpperCase().replace(/[^A-Z0-9]/g, '_')}_`;
fs.mkdirSync(to, { recursive: true }); const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'front-')), f = n => path.join(dir, n), listen = s => new Promise(r => s.listen(0, '127.0.0.1', () => r(s.address().port)));
const probe = net.createServer(), port = await listen(probe); await new Promise(r => probe.close(r));
const site = http.createServer((q, r) => { r.setHeader('content-type', 'text/html'); r.end('<title>Shop</title><h1>Shop</h1><input><script>let n = 0; addEventListener("mousedown", () => n++)</script>'); }), web = await listen(site);
for (const k of ['host', 'user']) execFileSync('ssh-keygen', ['-q', '-t', 'ed25519', '-N', '', '-f', f(k)]); fs.copyFileSync(f('user.pub'), f('keys'));
fs.writeFileSync(f('sshd'), `Port ${port}\nListenAddress 127.0.0.1\nHostKey ${f('host')}\nAuthorizedKeysFile ${f('keys')}\nPidFile none\nUsePAM no\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nStrictModes no\nLogLevel ERROR\n`);
// It does not know the server's key, so it asks.
fs.writeFileSync(f('ssh'), `Host *\n  IdentityFile ${f('user')}\n  IdentityAgent none\n  IdentitiesOnly yes\n  AddKeysToAgent no\n  UserKnownHostsFile ${f('known')}\n  GlobalKnownHostsFile /dev/null\n  StrictHostKeyChecking ask\n`);
const sshd = spawn('/usr/sbin/sshd', ['-D', '-e', '-f', f('sshd')], { stdio: 'inherit' }), server = `${os.userInfo().username}@127.0.0.1:${port}`; await new Promise(r => setTimeout(r, 400));

// A hidden screen without a graphics card is slow, so what has to happen is waited for. Only what must not happen gets a fixed time.
const wait = ms => ['wait', process.platform === 'linux' ? ms * 1.7 : ms], until = (where, js) => [['until', where, js], wait(300)], field = `document.body.classList.contains('commanding')`, question = `!!document.querySelector('dialog[open]')`;
const shown = until('ui', field), shut = until('ui', `!${field}`), counted = k => until('page', `n === ${k}`);
// The middle of the page, low enough to miss the field and its list.
const press = ['mouse', [760, 640, true]], look = [['ask', `'layer ' + [${field} ? 'field' : 'none', ${question} ? 'question' : 'none'].join(' ')`], wait(150), ['page', `'page ' + n`], wait(150)];
const beside = [...look, press, ...shut, ...look]; // the field is open, and a press beside it closes it
// With a real key our screens hear it first. On Linux a test cannot press one, and its shortcut would overtake them.
const busy = process.platform === 'linux' ? [['shortcut', 'l'], ...shown] : [['ask', `(t => { while (Date.now() - t < 1500); })(Date.now())`], ...Array(3).fill([wait(60), ['shortcut', 'l']]).flat(), wait(2500)];
const steps = [
  wait(200), ['go', `localhost:${web}/`], ...until('page', `typeof n === 'number'`), press, ...counted(1), ...look, // the page alone
  ...['l', 't'].flatMap(k => [['shortcut', k], ...shown, ...beside]),
  ['shortcut', 'l'], ...shown, ['shortcut', 'l'], ...shut, press, ...counted(2), ...look, // the same key closes it again
  ['page', `document.querySelector('input').focus()`], wait(200), ['shortcut', 'l'], ...shown, ...beside, // also while you type into the page
  ...busy, ...beside, // opened, closed and opened while our screens are busy
  ['exit', server], ...until('ui', question), ...look, press, wait(500), ...look, ['ask', `document.querySelector('dialog[open] button[type=button]')?.click()`], ...until('ui', `!${question}`), press, ...counted(3), ...look, // the button that says no
];
const app = spawn(program, ['--picture', path.join(to, 'shot'), '--do', JSON.stringify(steps)], { env: { ...process.env, ZDOTDIR: to, SHELL_SESSIONS_DISABLE: '1', [`${key}DATA`]: to, [`${key}SSH_ARGS`]: `-F ${f('ssh')}` }, stdio: ['ignore', 'pipe', 'inherit'] });
let out = ''; app.stdout.on('data', d => { out += d; }); const late = setTimeout(() => app.kill(), 100000); await new Promise(r => app.on('exit', r)); clearTimeout(late); sshd.kill(); site.close(); fs.rmSync(dir, { recursive: true, force: true }); fs.writeFileSync(path.join(to, 'out.txt'), out);

const said = [...out.matchAll(/(layer|page) (\w+(?: \w+)?)\\?"/g)].map(m => m[2]), seen = said.flatMap((s, i) => i % 2 ? [] : [`${s}, ${said[i + 1]}`]); let wrong = 0;
const has = (what, i, want) => { const yes = seen[i] === want; if (!yes) wrong++; console.log(`${yes ? 'right' : 'WRONG'}: ${what}${yes ? '' : ` (${seen[i]} instead of ${want})`}`); };
has('a press reaches the page when nothing is over it', 0, 'none none, 1');
has('the shortcut opens the address field', 1, 'field none, 1'); has('it lies in front of the page', 2, 'none none, 1');
has('so it does for a new tab', 3, 'field none, 1'); has('and in front there too', 4, 'none none, 1');
has('the same key closes it, and the page has the mouse again', 5, 'none none, 2');
has('it opens while you type into the page', 6, 'field none, 2'); has('and in front', 7, 'none none, 2');
has('the same when it is opened again while the screens are busy', 8, 'field none, 2'); has('and in front', 9, 'none none, 2');
has('ssh asks something while a page is open', 10, 'none question, 2'); has('and that lies in front of the page', 11, 'none question, 2'); has('after the answer the page has the mouse again', 12, 'none none, 3');
console.log(wrong ? `${wrong} wrong, see ${path.join(to, 'out.txt')}` : 'all right'); process.exit(wrong ? 1 : 0);
