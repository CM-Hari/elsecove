// The tools themselves, and what is said about right and wrong arguments. Arguments are kept as text, because 3 and 3.0 are different texts and the same number.
export default async ({ load, save }) => {
  const { TOOLS, wrong } = await load('core/tools.mjs'); save('tools.json', TOOLS);
  const good = { string: ['"e12"', '""', '"日本 😀"'], boolean: ['true', 'false'], integer: ['0', '7', '-1', '3.0', '1e3', '9007199254740993'], number: ['25', '0.5', '-0.0'] };
  const odd = ['null', '1', '1.5', '1e-7', '-3', '"1"', '""', '"none"', '"safari"', '"Safari"', '"iphone-18-pro"', '"working"', 'true', 'false', '[]', '["none"]', '{}', '{"type":"string"}', '1e300'];
  const text = o => `{${Object.entries(o).map(([k, v]) => `${JSON.stringify(k)}:${v}`).join(',')}}`, rows = [], ask = (name, args) => rows.push([name, args, wrong(name, JSON.parse(args))]);
  for (const t of TOOLS) {
    const { properties, required } = t.inputSchema, fit = p => (p.enum ? p.enum.map(v => JSON.stringify(v)) : good[p.type]), full = Object.fromEntries(Object.entries(properties).map(([k, p]) => [k, fit(p)[0]])), least = Object.fromEntries(required.map(k => [k, full[k]]));
    for (const a of ['null', '[]', '[1]', '"text"', '""', '5', '0', 'true', 'false', '{}', text(full), text(least)]) ask(t.name, a);
    for (const [k, p] of Object.entries(properties)) for (const v of [...fit(p), ...odd]) { ask(t.name, text({ ...least, [k]: v })); ask(t.name, text({ ...full, [k]: v })); }
    for (const k of required) { const { [k]: _, ...rest } = full; ask(t.name, text(rest)); ask(t.name, text({ ...full, [k]: 'null' })); }
    for (const k of ['extra', '', ' ', 'URL', '__proto__', 'constructor', 'toString', 'hasOwnProperty', '日本', '“x”\n', '0', '12', '01', '-1', '4294967294', '4294967295', '4294967296', '1.0']) ask(t.name, `{${JSON.stringify(k)}:1${required.map(r => `,${JSON.stringify(r)}:${full[r]}`).join('')}}`);
    ask(t.name, `{"b":1,"a":2,"10":3,"9":4${required.map(r => `,${JSON.stringify(r)}:${full[r]}`).join('')}}`); // names that are numbers come first
  }
  for (const n of ['', 'nothing', 'List_apps', 'list_apps ', 'toString', '__proto__', '日本']) for (const a of ['{}', 'null', '[]']) ask(n, a);
  save('wrong.json', rows);
};
