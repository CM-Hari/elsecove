// Starts the app with the sample add-on, out of sight and with settings of its own, against a private sshd on this computer with keys made for this run.
// ./dev build -p app --example sample && node crates/app/tests/extra.mjs <new empty folder>
import { execFileSync, spawn } from 'node:child_process'; import fs from 'node:fs'; import http from 'node:http'; import net from 'node:net'; import os from 'node:os'; import path from 'node:path';
import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url)); // import.meta.dirname needs a newer Node than some Linux systems have

const root = path.join(here, '../../..'), to = path.resolve(process.argv[2]), program = path.resolve(root, process.env.CARGO_TARGET_DIR ?? 'target', 'debug/examples/sample');
const key = `${fs.readFileSync(path.join(root, 'Cargo.toml'), 'utf8').split('[workspace.metadata.product]')[1].match(/^id = "(.+)"/m)[1].toUpperCase().replace(/[^A-Z0-9]/g, '_')}_`;
fs.mkdirSync(to, { recursive: true }); const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'extra-')), f = n => path.join(dir, n), listen = s => new Promise(r => s.listen(0, '127.0.0.1', () => r(s.address().port)));
const probe = net.createServer(), port = await listen(probe); await new Promise(r => probe.close(r)); const site = http.createServer((q, r) => { r.setHeader('content-type', 'text/html'); r.end('<title>App</title><h1>App</h1>'); }), web = await listen(site);
for (const k of ['host', 'user']) execFileSync('ssh-keygen', ['-q', '-t', 'ed25519', '-N', '', '-f', f(k)]); fs.copyFileSync(f('user.pub'), f('keys'));
fs.writeFileSync(f('sshd'), `Port ${port}\nListenAddress 127.0.0.1\nHostKey ${f('host')}\nAuthorizedKeysFile ${f('keys')}\nPidFile none\nUsePAM no\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nStrictModes no\nLogLevel ERROR\n`);
fs.writeFileSync(f('ssh'), `Host *\n  IdentityFile ${f('user')}\n  IdentityAgent none\n  IdentitiesOnly yes\n  AddKeysToAgent no\n  UserKnownHostsFile ${f('known')}\n  GlobalKnownHostsFile /dev/null\n  StrictHostKeyChecking no\n`);
const sshd = spawn('/usr/sbin/sshd', ['-D', '-e', '-f', f('sshd')], { stdio: 'inherit' }), server = `${os.userInfo().username}@127.0.0.1:${port}`; await new Promise(r => setTimeout(r, 400));

const button = ['ask', `(e => getComputedStyle(e).display === 'none' ? 'hidden' : e.innerText.replace(/\\s+/g, ' ').trim() + ' ' + e.getAttribute('aria-pressed'))(document.querySelector('#extra'))`], inside = js => ['add-on', js], wait = ms => ['wait', ms];
const steps = [
  wait(1200), button, ['extra', ''], wait(300), ['ask', `document.querySelector('#toast').innerText`], ['connect', server], wait(3000), button,
  ['ask', `document.querySelector('.launch')?.innerText.replace(/\\s+/g, ' ').trim() + ' ' + [...document.querySelectorAll('.launch img')].every(i => i.naturalWidth > 0)`], ['shot', 'start'], wait(600),
  ['go', `localhost:${web}/`], wait(1200), ['home', null], wait(500), ['ask', `document.querySelector('[data-key="extra two"]').click()`], wait(1200), button, inside(`document.title + ' ' + document.querySelector('#on').textContent + ' ' + innerWidth`), inside('window.heard.join()'),
  inside(`bridge.act('about').then(a => { window.about = a; }), 0`), inside(`bridge.act('name').then(a => { window.system = a; }, e => { window.system = 'failed ' + e; }), 0`), wait(600), inside('JSON.stringify([window.about.pressed, window.about.visits, window.system])'),
  inside(`bridge.act('full', true), 0`), wait(500), inside('innerWidth + " x " + innerHeight'), ['shot', 'full'], wait(400), inside(`bridge.act('full', false), 0`), wait(400),
  inside(`(fetch('http://127.0.0.1:${web}/').then(() => { window.net = 'got out'; }, () => { window.net = 'refused'; }), location.href = 'http://127.0.0.1:${web}/', 0)`), wait(500), inside('window.net + " " + location.href'),
  inside(`bridge.act('leave'), 0`), wait(500), button, ['page', 'document.title'], ['page', `Promise.all(['sample/index.html', 'ui/index.html'].map(p => fetch('app://' + p).then(() => 'read it', () => 'refused'))).then(r => { window.r = r.join(); }), 0`], wait(400), ['page', 'window.r'],
  ['extra', ''], wait(500), inside(`bridge.act('unsaved', 2), 0`), wait(300), ['disconnect', server], wait(400), button, ['leave', null], wait(500), button, ['choose', 1], ['disconnect', server], wait(500), button, ['state', null], ['choose', 0],
];
const app = spawn(program, ['--picture', path.join(to, 'shot'), '--do', JSON.stringify(steps)], { env: { ...process.env, ZDOTDIR: to, SHELL_SESSIONS_DISABLE: '1', [`${key}DATA`]: to, [`${key}SSH_ARGS`]: `-F ${f('ssh')}` }, stdio: ['ignore', 'pipe', 'inherit'] });
let out = ''; app.stdout.on('data', d => { out += d; }); await new Promise(r => app.on('exit', r)); sshd.kill(); site.close(); fs.rmSync(dir, { recursive: true, force: true }); fs.writeFileSync(path.join(to, 'out.txt'), out);

const mac = process.platform === 'darwin', keys = mac ? '⇧⌘D' : 'Ctrl+Shift+D'; let wrong = 0; const has = (what, yes) => { if (!yes) wrong++; console.log(`${yes ? 'right' : 'WRONG'}: ${what}`); };
const said = [...out.matchAll(/ -> Ok\("(.*)"\)$/gm)].map(m => { try { return JSON.parse(JSON.parse(`"${m[1]}"`)); } catch { return m[1]; } }), next = () => said.shift(), questions = [...out.matchAll(/^question: (.*?) If/gm)].map(m => m[1]);
has('hidden before a server is connected', next() === 'hidden'); has('says that it belongs to a server', /^Sample belongs to a server/.test(next())); has('shows up in the sidebar', next() === `Sample ${keys} false`); has('has its buttons and pictures on the start page', next() === 'One Two true');
next(); has('is in front after a press', next() === `Sample ${keys} true`); const seen = next(); has(`shows its page: ${seen}`, seen.startsWith(`Sample On ${server} `) && +seen.split(' ').at(-1) > 500); has('hears what was pressed, also from a thread', next() === 'pressed two,later two');
next(); next(); has('remembers, and runs a command on the server', next() === `[["two"],1,"${mac ? 'Darwin' : 'Linux'}"]`); next(); const full = next(); has(`can fill the window: ${full}`, full === '1320 x 860'); next();
next(); has('cannot reach the network or go elsewhere', next() === 'refused app://sample/index.html'); next(); has('goes back to the tab', next() === `Sample ${keys} false`); has('the tab is in front', next() === 'App'); next(); has('no website can read its pages or ours', next() === 'refused,refused');
next(); has('stays when you keep working', next() === `Sample ${keys} true`); has('the app stays too', next() === `Sample ${keys} true`); has('goes when you discard', next() === 'hidden'); has(`asked: ${questions.join(' | ')}`, questions.length === 3 && questions.every(q => q === '2 documents in Sample are not saved.'));
console.log(wrong ? `${wrong} wrong, see ${path.join(to, 'out.txt')}` : 'all right'); process.exit(wrong ? 1 : 0);
