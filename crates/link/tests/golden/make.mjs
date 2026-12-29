// Runs the original's own functions on many inputs and saves what they answer, so that the Rust tests can compare. The original is only read.
// Run it with: node make.mjs <folder of the original>
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

if (!process.argv[2]) { console.error('Say where the original is: node make.mjs <folder>'); process.exit(1); }
const from = path.resolve(process.argv[2]);
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'golden-'));
process.env.HOME = dir; // the original reads ~/.ssh, and must never see the real one
const load = f => import(path.join(from, 'core', f));
const { sshHosts, sshAddresses, destination } = await load('hosts.mjs');
const { quote } = await load('quote.mjs');
const { plain } = await load('policy.mjs');
const { Resolver, ownAddresses } = await load('resolve.mjs');
const { SshLink } = await load('ssh.mjs');
if (os.homedir() !== dir) throw new Error('the home folder could not be replaced');

// The same numbers every time, so that the file only changes when the original does.
let seed = 7;
const random = n => { seed = (Math.imul(seed, 1103515245) + 12345) & 0x7fffffff; return (seed >> 8) % n; };
const pick = list => list[random(list.length)];
const many = (n, f) => Array.from({ length: n }, f);

// ssh configs
const words = ['shop', 'db', '*', '*.example.com', '!web', 'web?', 'git', '"two words"', '"', '""', 'a"b', '10.0.0.4', '22', '2222', 'ana', 'x=y', '#no', 'café'];
const line = () => `${pick(['', '  ', '\t', '\ufeff'])}${pick(['Host', 'host', 'HOST', 'HostName', 'hostname', 'User', 'Port', 'Match', 'IdentityFile', 'Hosts', '# Host', ''])}${pick([' ', '  ', '\t', '=', ''])}${many(1 + random(3), () => pick(words)).join(pick([' ', '  ', '\t']))}${pick(['', ' ', '\r', ' \t'])}`;
const files = [
  {},
  { config: '' },
  { config: 'Host shop\n  HostName shop.example.com\n  User ana\n  Port 2222\nHost db\n  Port 22\nHost github.com\n  User git\nHost *\n  User everyone\n' },
  { config: 'HostName nobody\nHost a b *.c !d\n User=ana\n User bob\nMatch host a\n Port 99\nHost a\n HostName second\nHost e\n HostName=e.example.com' },
  { config: 'Include extra\nHost last\n  Include extra\n  User ana\n', extra: 'User lost\nHost inner\n  Port 7\n' },
  { config: 'Include conf.d/*.conf "two words" ~/.ssh/other missing/* ./conf.d/../other\nHost z', 'conf.d/b.conf': 'Host b', 'conf.d/a.conf': 'Host a', 'conf.d/.h.conf': 'Host hidden', 'conf.d/c.txt': 'Host c', 'two words': 'Host two', other: 'Host other\nUser o' },
  { config: 'Include a?.x[1]+(b)', 'ab.x[1]+(b)': 'Host yes', 'abb.x[1]+(b)': 'Host no', 'ab.x1': 'Host no2' },
  { config: 'Host loop\nInclude config' },
  { config: 'Include 1', 1: 'Host one\nInclude 2', 2: 'Host two\nInclude 3', 3: 'Host three\nInclude 4', 4: 'Host four\nInclude 5', 5: 'Host five\nInclude 6', 6: 'Host six' },
  { config: 'Include *a*b*', aabb: 'Host 1', axxbyy: 'Host 2', ba: 'Host 3', xaxbx: 'Host 4' },
  ...many(400, () => ({ config: many(2 + random(9), line).join('\n') })),
];
const hosts = files.map(all => {
  const ssh = path.join(dir, '.ssh'); fs.rmSync(ssh, { recursive: true, force: true }); fs.mkdirSync(ssh);
  for (const [name, text] of Object.entries(all)) { fs.mkdirSync(path.dirname(path.join(ssh, name)), { recursive: true }); fs.writeFileSync(path.join(ssh, name), text); }
  return { files: all, names: sshHosts(), addresses: [...sshAddresses()] };
});

// What a person may type
const typed = ['', ' ', 'shop', ' shop ', 'ana@shop', 'ana@shop:22', 'shop:22', 'shop:', ':22', '@shop', 'ana@', 'a@b@c', '-oProxyCommand=x', '-a@shop', 'a-@shop', 'shop-', '-shop', '.shop', 'shop.', '_x', 'x_', 'a..b', '10.0.0.4', '::1', '[::1]', '[::1]:22', 'ana@[fe80::1]:22', '[]', '[::1', '[::g]', '[::1]x', 'shop:123456', 'shop:0', 'shop:2x', 'ssh://shop', 'a b', 'a\nb', 'shop\n', '\u00a0shop\ufeff', '\u0085shop', 'café', 'ana+x.y-z_@h', 'a%b', 'a:b@c', 'A.B-C', "a'b", 'a;b', '$(x)', 'a/b',
  ...many(3000, () => many(1 + random(9), () => pick([...'aZ09_.-+@:[] %fé'])).join(''))].map(text => [text, destination(text)]);

const texts = ['', 'a', "it's", '\\', "\\'", "'\\''", '$(x)`y`"z"', 'a\nb', 'é😀', ...many(200, () => many(random(12), () => pick([..."a'\\\"$` \n"])).join(''))].map(text => [text, quote(text)]);
const group = () => random(4) ? random(65536).toString(16) : '0', spelled = () => { const g = many(8, group); return random(2) ? g.join(':') : `${g.slice(0, random(4)).join(':')}::${g.slice(0, random(4)).join(':')}`; };
const ips = ['', 'x', '1.2.3.4', '01.2.3.4', '::1', '::', '::ffff:1.2.3.4', '::ffff:102:304', '0:0:0:0:0:FFFF:1.2.3.4', '::ffff:1.2.3.4%en0', 'fe80::1%eth0', '::1.2.3.4', '64:ff9b::1.2.3.4', '::ffff:0:1.2.3.4', '1:2:3', ...many(200, spelled), ...many(50, () => `::ffff:${random(65536).toString(16)}:${random(65536).toString(16)}`)];

// The resolver, with a pretend server that says what the test wants
const commands = {}, said = ['1 1.2.3.4', '1 1.2.3.4 ::1 ', '1', ' 1  a\tb ', '1 not an address', '1\r'], answers = [];
for (const text of said) {
  let say; const r = new Resolver({ exec: c => { commands.lookup = c; return { stdin: { on() {}, write() {} }, stdout: { on: (_, f) => { say = f; } }, on() {}, kill() {} }; } }), p = r.lookup('a.example');
  say('ready\n\n0 9.9.9.9\n2 9.9.9.9\n'); say(text); say('\n'); answers.push([text, await p]); r.stop();
}
const valid = async name => { let asked = false; const r = new Resolver({ exec: () => ({ stdin: { on() {}, write() { asked = true; } }, stdout: { on() {} }, on() {}, kill() {} }) }); r.lookup(name).catch(() => {}); clearTimeout(); r.stop(); return asked; };
const names = []; for (const name of ['a', 'A.b-c_d', '-a', '', 'a b', 'a\n', 'é.com', 'a'.repeat(253), 'a'.repeat(254), 'a/b', '1.2.3.4', '::1', '$(x)', '.']) names.push([name, await valid(name)]);
const own = []; for (const out of ['', ' \n', 'nothing', '127.0.0.1\n::1\n93.184.216.34\n2606:4700:0000:0000:0000:0000:0000:1111\n2001:db8::5%eth0\n', '::FFFF:1.2.3.4 ::ffff:102:304 1.2.3.4', '10.0.0.4/24 fe80::1%en0 FE80::1 1.2.3', '300.1.1.1', ips.join('\n')]) { const set = await ownAddresses({ run: async c => { commands.own = c; return { code: 0, out }; } }); own.push([out, set && [...set]]); }

// What ssh is started with. A script that only writes down its arguments plays ssh.
const bin = path.join(dir, 'bin'), told = path.join(dir, 'told'); fs.mkdirSync(bin); fs.writeFileSync(path.join(bin, 'ssh'), '#!/bin/sh\nfor a; do printf "%s\\0" "$a"; done > "$TOLD"\nexit 1\n', { mode: 0o755 });
process.env.PATH = `${bin}:${process.env.PATH}`; process.env.TOLD = told; const logins = [];
for (const o of [{}, { batch: true }, { env: { A: 'b' } }, { args: ['-F', 'x y'], batch: true, aliveInterval: 9 }]) {
  const l = new SshLink('ana@shop', o), error = await l.start().then(() => null, e => e.message), args = fs.readFileSync(told, 'utf8').split('\0').slice(0, -1); args[args.indexOf('-S') + 1] = 'CTL';
  l.ctl = 'CTL'; logins.push({ args: o.args ?? [], batch: !!o.batch, env: !!o.env, interval: o.aliveInterval ?? 5, login: args, shell: l.shellArgs(), error }); l.stop();
}

fs.rmSync(dir, { recursive: true, force: true });
const row = list => `[\n${list.map(x => JSON.stringify(x)).join(',\n')}\n]`;
fs.writeFileSync(path.join(import.meta.dirname, 'golden.json'), `{\n${Object.entries({ hosts, destination: typed, quote: texts, plain: ips.map(ip => [ip, plain(ip)]), answers, names, own, logins, commands: [commands] }).map(([k, v]) => `"${k}": ${row(v)}`).join(',\n')}\n}\n`);
