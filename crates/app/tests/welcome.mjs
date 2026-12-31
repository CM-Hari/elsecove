// The welcome of a new install, from the first step to the open app: it connects to a server, finds the app on it, keeps the keys to itself while it is open, and is over afterwards.
// Starts the app out of sight and with settings of its own, against a private sshd on this computer with keys made for this run.
// ./dev build -p app && node crates/app/tests/welcome.mjs <new empty folder>
import { execFileSync, spawn } from 'node:child_process'; import fs from 'node:fs'; import http from 'node:http'; import net from 'node:net'; import os from 'node:os'; import path from 'node:path';
import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url)), root = path.join(here, '../../..'), to = path.resolve(process.argv[2]), program = path.resolve(root, process.env.CARGO_TARGET_DIR ?? 'target', 'debug/app');
const key = `${fs.readFileSync(path.join(root, 'Cargo.toml'), 'utf8').split('[workspace.metadata.product]')[1].match(/^id = "(.+)"/m)[1].toUpperCase().replace(/[^A-Z0-9]/g, '_')}_`;
fs.mkdirSync(to, { recursive: true }); const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'welcome-')), f = n => path.join(dir, n), listen = s => new Promise(r => s.listen(0, '127.0.0.1', () => r(s.address().port)));
const probe = net.createServer(), port = await listen(probe); await new Promise(r => probe.close(r));
const site = http.createServer((q, r) => { r.setHeader('content-type', 'text/html'); r.end('<title>Shop</title><h1>Shop</h1>'); }), web = await listen(site);
for (const k of ['host', 'user']) execFileSync('ssh-keygen', ['-q', '-t', 'ed25519', '-N', '', '-f', f(k)]); fs.copyFileSync(f('user.pub'), f('keys'));
fs.writeFileSync(f('sshd'), `Port ${port}\nListenAddress 127.0.0.1\nHostKey ${f('host')}\nAuthorizedKeysFile ${f('keys')}\nPidFile none\nUsePAM no\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nStrictModes no\nLogLevel ERROR\n`);
fs.writeFileSync(f('ssh'), `Host *\n  IdentityFile ${f('user')}\n  IdentityAgent none\n  IdentitiesOnly yes\n  AddKeysToAgent no\n  UserKnownHostsFile ${f('known')}\n  GlobalKnownHostsFile /dev/null\n  StrictHostKeyChecking no\n`);
const sshd = spawn('/usr/sbin/sshd', ['-D', '-e', '-f', f('sshd')], { stdio: 'inherit' }), server = `${os.userInfo().username}@127.0.0.1:${port}`; await new Promise(r => setTimeout(r, 400));

const wait = ms => ['wait', process.platform === 'linux' ? ms * 1.7 : ms], until = js => ['until', 'ui', js], box = `document.querySelector('#welcome')`, press = s => ['ask', `(document.querySelector('#welcome ${s}').click(), 0)`], step = n => until(`${box}.dataset.step === '${n}'`);
const look = (what, js) => ['ask', `'saw ${what} ' + (${js})`], connect = name => ['ask', `(f => { f.value = '${name}'; f.form.requestSubmit(); return 0; })(document.querySelector('#welcome .typed input'))`];
const film = (js, what) => [['welcome', 'over'], ['until', 'film', `document.querySelector('.on')?.querySelector('.code') != null`], look(`hidden${what}`, `!${box}.open`), ['until', 'film', js], until(`${box}.open && ${box}.dataset.step === '1' && !${box}.classList.contains('held')`), wait(1200), look(what, `document.querySelector('#welcome h1').textContent === 'Where does your app run?'`), press('.skip'), until(`!${box}.open`)];
const steps = [
  wait(300), look('before', `${box}.open`), ['welcome'], until(`${box}.open`), wait(300), ['shortcut', 'l'], wait(600), look('field', `document.body.classList.contains('commanding')`), // the address field stays closed
  press('.skip'), step(1), wait(900), ['shot', '1-where'], wait(300), connect('nobody@127.0.0.1:1'), until(`!!document.querySelector('#welcome .why')`), look('wrong', `document.querySelector('#welcome .rail').className.includes('broken')`), ['shot', '2-wrong'], wait(300),
  connect(server), step(2), until(`!!document.querySelector('#welcome .view form')`), wait(1200), ['shot', '3-apps'], wait(300),
  ['ask', `(f => { f.value = '${web}'; f.form.requestSubmit(); return 0; })(document.querySelector('#welcome .typed input'))`], step(3), wait(600), ['ask', `(hear.event('key', 'shift+cmd+m'), 0)`], wait(700), look('phone', `!!document.querySelector('#welcome .handy.up')`), ['shot', '4-keys'], wait(300),
  press('.below > .yes'), step(4), until(`document.querySelector('#welcome .sheetlet pre').textContent.includes('mcp')`), wait(500), ['shot', '5-tool'], wait(300),
  press('.below > .yes'), until(`!${box}.open`), ['until', 'page', `document.title === 'Shop'`], wait(500), ['page', `'saw page ' + document.title`], wait(300), ['shot', '6-open'], wait(300),
  ['shortcut', 'l'], until(`document.body.classList.contains('commanding')`), look('after', `document.body.classList.contains('commanding')`), ['state'], wait(300), // now the key does what it always does
  ...(process.platform === 'darwin' ? [ // on the Mac the film has a window of its own over the whole screen, and the app's window takes over from it: once when it is skipped, and once at its end
    ['ask', `(hear.event('command', {}), 0)`], ...film(`(document.querySelector('.skip').click(), true)`, 'skipped'), ...film('true', 'played'), ['windows']] : []),
];
const app = spawn(program, ['--picture', path.join(to, 'shot'), '--do', JSON.stringify(steps)], { env: { ...process.env, ZDOTDIR: to, SHELL_SESSIONS_DISABLE: '1', [`${key}DATA`]: to, [`${key}SSH_ARGS`]: `-F ${f('ssh')}` }, stdio: ['ignore', 'pipe', 'inherit'] });
let out = ''; app.stdout.on('data', d => { out += d; }); const late = setTimeout(() => app.kill(), 100000); await new Promise(r => app.on('exit', r)); clearTimeout(late); sshd.kill(); site.close(); fs.rmSync(dir, { recursive: true, force: true }); fs.writeFileSync(path.join(to, 'out.txt'), out);

const saw = Object.fromEntries([...out.matchAll(/saw (\w+) (\w+)/g)].map(m => [m[1], m[2]])), kept = JSON.parse(fs.readFileSync(path.join(to, 'state.json'), 'utf8')); let wrong = 0;
const has = (what, is, want) => { const yes = is === want; if (!yes) wrong++; console.log(`${yes ? 'right' : 'WRONG'}: ${what}${yes ? '' : ` (${is} instead of ${want})`}`); };
has('a test does not get the welcome by itself', saw.before, 'false'); has('the shortcut for the address field does nothing while it is open', saw.field, 'false');
has('a server that does not answer says so', saw.wrong, 'true'); has('the phone comes when it is asked for', saw.phone, 'true');
has('the app on the server is open at the end', saw.page, 'Shop'); has('in the space of that server', new RegExp(`state: "${server.replace(/[.]/g, '\\.')}"`).test(out), true);
has('the shortcut works again', saw.after, 'true'); has('and it will not come back', kept.welcome, undefined); if (process.platform === 'darwin') { for (const what of ['skipped', 'played']) { has(`the app's window waits while the film is over the screen (${what})`, saw[`hidden${what}`], 'true'); has(`and shows the first step after it (${what})`, saw[what], 'true'); } has('the window of the film is gone', /windows: \[([^\]]*)\]/.exec(out)?.[1].match(/\(/g)?.length, 1); }
has('no step had to give up', out.includes('gave up'), false);
console.log(wrong ? `${wrong} wrong, see ${path.join(to, 'out.txt')}` : 'all right'); process.exit(wrong ? 1 : 0);
