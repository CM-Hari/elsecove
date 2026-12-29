// Video calls and WebTransport connect directly, around every proxy. Pages that go through a server must not have them, and all others keep them.
// Starts the app out of sight and with settings of its own, against a private sshd on this computer with keys made for this run.
// ./dev build -p app && node crates/app/tests/calls.mjs <new empty folder>
import { execFileSync, spawn } from 'node:child_process'; import fs from 'node:fs'; import http from 'node:http'; import net from 'node:net'; import os from 'node:os'; import path from 'node:path';
import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url)), root = path.join(here, '../../..'), to = path.resolve(process.argv[2]), program = path.resolve(root, process.env.CARGO_TARGET_DIR ?? 'target', 'debug/app');
const key = `${fs.readFileSync(path.join(root, 'Cargo.toml'), 'utf8').split('[workspace.metadata.product]')[1].match(/^id = "(.+)"/m)[1].toUpperCase().replace(/[^A-Z0-9]/g, '_')}_`;
fs.mkdirSync(to, { recursive: true }); const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'calls-')), f = n => path.join(dir, n), listen = s => new Promise(r => s.listen(0, '127.0.0.1', () => r(s.address().port)));
const probe = net.createServer(), port = await listen(probe); await new Promise(r => probe.close(r)); const site = http.createServer((q, r) => { r.setHeader('content-type', 'text/html'); r.end('<title>App</title><h1>App</h1>'); }), web = await listen(site);
for (const k of ['host', 'user']) execFileSync('ssh-keygen', ['-q', '-t', 'ed25519', '-N', '', '-f', f(k)]); fs.copyFileSync(f('user.pub'), f('keys'));
fs.writeFileSync(f('sshd'), `Port ${port}\nListenAddress 127.0.0.1\nHostKey ${f('host')}\nAuthorizedKeysFile ${f('keys')}\nPidFile none\nUsePAM no\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nStrictModes no\nLogLevel ERROR\n`);
fs.writeFileSync(f('ssh'), `Host *\n  IdentityFile ${f('user')}\n  IdentityAgent none\n  IdentitiesOnly yes\n  AddKeysToAgent no\n  UserKnownHostsFile ${f('known')}\n  GlobalKnownHostsFile /dev/null\n  StrictHostKeyChecking no\n`);
const sshd = spawn('/usr/sbin/sshd', ['-D', '-e', '-f', f('sshd')], { stdio: 'inherit' }), server = `${os.userInfo().username}@127.0.0.1:${port}`; await new Promise(r => setTimeout(r, 400));

// How long a page takes depends on the computer, so each step waits for its own page. A page is given another title before it is loaded again, to tell the new one from the old one.
const wait = ms => ['wait', process.platform === 'linux' ? ms * 1.7 : ms], ask = `'has ' + [document.title, typeof RTCPeerConnection, typeof WebTransport].join(' ')`, reload = `(document.title = 'old', location.reload())`;
const look = ['page', ask], page = ['until', 'page', `document.title === 'App'`], lookPhone = ['site', ask], phonePage = ['until', 'phone', page[2]], again = [['page', reload], page, look], againPhone = [['site', reload], phonePage, lookPhone], second = ['until', 'page', `location.pathname === '/two' && ${page[2]}`];
const steps = [
  wait(500), ['go', `localhost:${web}/`], page, look, ['device', 'iphone-17'], phonePage, lookPhone, // your own space, and a phone in it
  ['exit', server], wait(3000), look, ...again, ...againPhone, // now it goes through the server
  ['exit', ''], wait(600), ...again, ['device', ''], wait(400),
  ['connect', server], wait(2500), ['go', `localhost:${web}/`], page, look, ['page', `(open('/two'), 0)`], second, ['device', 'iphone-17'], phonePage, lookPhone, // a space of the server
];
const app = spawn(program, ['--picture', path.join(to, 'shot'), '--do', JSON.stringify(steps)], { env: { ...process.env, ZDOTDIR: to, SHELL_SESSIONS_DISABLE: '1', [`${key}DATA`]: to, [`${key}SSH_ARGS`]: `-F ${f('ssh')}` }, stdio: ['ignore', 'pipe', 'inherit'] });
let out = ''; app.stdout.on('data', d => { out += d; }); const late = setTimeout(() => app.kill(), 100000); await new Promise(r => app.on('exit', r)); clearTimeout(late); sshd.kill(); site.close(); fs.rmSync(dir, { recursive: true, force: true }); fs.writeFileSync(path.join(to, 'out.txt'), out);

const seen = [...out.matchAll(/has App (\w+) (\w+)\\?"/g)].map(m => `${m[1]} ${m[2]}`), on = /^(function|object) /, off = 'undefined undefined'; let wrong = 0; const has = (what, yes, more) => { if (!yes) wrong++; console.log(`${yes ? 'right' : 'WRONG'}: ${what}${yes ? '' : ` (${more})`}`); };
const [own, phone, open, closed, phoneClosed, back, served, phoneServed] = seen;
// Ubuntu and Fedora build WebKit without calls. Then no page has them anywhere, and this test cannot show that the switch works.
const able = process.platform !== 'linux' || own !== off; if (!able) console.log('NOTE: this WebKit was built without calls and WebTransport, so there is nothing to compare with');
const may = (what, said) => has(able ? what : `${what}, if WebKit could: nothing seen, as expected`, able ? on.test(said) : said === off, said);
may('a page of your own space may call', own); may('so may the phone', phone); may('a page that was open stays as it is until it is loaded again', open);
has('through a server it may not', closed === off, closed); has('nor may the phone', phoneClosed === off, phoneClosed); may('without the server it may again', back); has('a page of a server may not', served === off, served); has('nor may its phone', phoneServed === off, phoneServed);
console.log(wrong ? `${wrong} wrong, see ${path.join(to, 'out.txt')}` : 'all right'); process.exit(wrong ? 1 : 0);
