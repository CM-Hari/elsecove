// Writes docs/licences/crates.txt: the licence texts of all code by others that is built into the app.
//   node docs/licences/make.mjs           writes the file
//   node docs/licences/make.mjs --check   only says whether it still fits Cargo.lock and the Rust in use
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs'
import { basename, dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url)), root = join(here, '../..'), out = join(here, 'crates.txt')
const systems = { Mac: 'aarch64-apple-darwin', Linux: 'x86_64-unknown-linux-gnu', Windows: 'x86_64-pc-windows-gnullvm' }
const run = (...args) => execFileSync(join(root, 'dev'), args, { cwd: root, encoding: 'utf8', maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'ignore'] })

// These crates are published without their licence text. The lines are from their projects, looked up on 29 December 2026.
const copyright = [
  [/^(objc2|block2|dispatch2)/, 'Copyright 2026 Mads Marquart'],
  [/^(webkit6|javascriptcore6)/, 'Copyright (c) 2023 World / Rust'],
  [/^webview2-com/, 'Copyright (c) 2021 Bill Avery'],
  [/^delegate$/, 'Copyright (c) 2018 The Rust Delegate Crate Developers'],
]

const sysroot = execFileSync(join(root, 'dev'), ['rustc', '-p', 'base', '--lib', '--', '--print', 'sysroot'], { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim()
const version = readFileSync(join(sysroot, 'lib/rustlib/multirust-channel-manifest.toml'), 'utf8').match(/\[pkg\.rustc\]\s*version = "([\d.]+)/)[1]
const books = join(sysroot, 'share/doc/rust'), standard = name => readFileSync(join(books, 'licenses', `${name}.txt`), 'utf8')
const mit = line => standard('MIT').replace(/^Copyright.*$/m, line)

const texts = new Map() // the text without its spaces -> { text, users }
function use(who, text) {
  text = text.replace(/\r/g, '').replace(/[ \t]+$/gm, '').replace(/^\n+|\s+$/g, '')
  const key = text.replace(/\s+/g, ' ')
  if (!texts.has(key)) texts.set(key, { text, users: [] })
  const { users } = texts.get(key); if (!users.includes(who)) users.push(who)
}
// Where a licence may be chosen, it is MIT. Where all of them count, all texts are here.
const chosen = (licence, files) => {
  if (/ AND /.test(licence) || !/MIT/.test(licence)) return files
  const those = files.filter(f => /mit/i.test(basename(f))); return those.length ? those : files
}

// 1. The crates
const found = {}
for (const [system, target] of Object.entries(systems))
  for (const line of run('tree', '-p', 'app', '-e', 'normal', '--prefix', 'none', '--locked', '--target', target, '--format', '{p}').split('\n')) {
    const [name, v] = line.split(' '); if (v && !line.includes('(/')) (found[`${name} ${v.slice(1)}`] ??= new Set()).add(system)
  }
const packages = Object.fromEntries(JSON.parse(run('metadata', '--format-version', '1', '--locked')).packages.map(p => [`${p.name} ${p.version}`, p]))
const list = [], missing = []
for (const who of Object.keys(found).sort()) {
  const p = packages[who], folder = dirname(p.manifest_path), inside = d => existsSync(d) ? readdirSync(d, { withFileTypes: true }).filter(f => f.isFile()).map(f => join(d, f.name)) : []
  const files = [...inside(folder).filter(f => /^(un)?licen[cs]e|^copying|^copyright/i.test(basename(f))), ...inside(join(folder, 'LICENSES')), ...inside(join(folder, 'licenses'))]
  list.push(`${who}  ${p.license}`)
  // Some hold code of a third project in a folder of its own, with its licence beside it.
  const deeper = readdirSync(folder, { recursive: true }).map(f => join(folder, f)).filter(f => /^licen[cs]e[^.]*(\.(txt|md))?$/i.test(basename(f)) && dirname(f) !== folder && !files.includes(f) && statSync(f).isFile())
  if (files.length) for (const f of [...chosen(p.license, files), ...deeper]) use(who, readFileSync(f, 'utf8'))
  else {
    const line = copyright.find(([name]) => name.test(p.name))?.[1]
    if (/MIT/.test(p.license) && line) use(who, mit(line))
    else if (p.license === 'Apache-2.0') use(who, standard('Apache-2.0'))
    else missing.push(`${who} ${p.license}`)
  }
}

// 2. What Rust itself puts into every program
const linked = new Set()
for (const target of Object.values(systems)) {
  const folder = join(sysroot, 'lib/rustlib', target, 'lib')
  if (existsSync(folder)) for (const f of readdirSync(folder)) { const m = f.match(/^lib(.+)-[0-9a-f]{16}\.rlib$/); if (m) linked.add(m[1].replaceAll('_', '-')) }
}
const plain = s => s.replace(/<[^>]+>/g, '').replace(/&#(\d+);/g, (_, n) => String.fromCodePoint(n)).replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&amp;/g, '&')
const rust = `Rust ${version}, standard library`
use(rust, mit('Copyright (c) The Rust Project Developers (see https://thanks.rust-lang.org)')); use(rust, standard('Unicode-3.0')); use(rust, `${standard('Apache-2.0')}\n\n${standard('LLVM-exception')}`)
for (const part of readFileSync(join(books, 'COPYRIGHT-library.html'), 'utf8').split('📦').slice(1)) {
  const title = part.split('<')[0].trim(), name = title.replace(/-\d.*$/, '').replaceAll('_', '-')
  if (!linked.has(name) && name !== 'libm') continue
  const licence = plain(part.match(/License:<\/b>([^\n]+)/)[1]).trim(), files = Object.fromEntries([...part.matchAll(/<summary>(.*?)<\/summary>\s*<pre>(.*?)<\/pre>/gs)].map(m => [plain(m[1]), plain(m[2])]))
  for (const f of chosen(licence, Object.keys(files))) use(`${title.replace(/-(\d)/, ' $1')} (in Rust's standard library)`, files[f])
}
if (missing.length) { console.error('No licence text for:\n' + missing.join('\n')); process.exit(1) }

const line = '='.repeat(100)
const result = `Licences of the code by others that is built into Elsecove

${list.length} crates, and the standard library of Rust ${version}. Not every crate is in the app for every system.
Where the authors let you choose between licences, the text here is the MIT License.
Made by docs/licences/make.mjs from the files that come with each crate.

${list.join('\n')}

${[...texts.values()].map(({ text, users }) => `${line}\n${users.join('\n')}\n${'-'.repeat(100)}\n${text}\n`).join('\n')}`
if (process.argv.includes('--check')) {
  const same = existsSync(out) && readFileSync(out, 'utf8') === result
  console.log(same ? `Up to date: ${list.length} crates` : 'Out of date: run node docs/licences/make.mjs'); process.exit(same ? 0 : 1)
}
writeFileSync(out, result); console.log(`${list.length} crates, ${texts.size} different texts, ${Math.round(result.length / 1024)} KB`)
