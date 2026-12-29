// Every device as it is, and with every browser, held both ways, scrolled or not, and with a page that asked for the whole screen.
export default async ({ load, save }) => {
  const D = await load('core/devices.mjs'), both = [false, true];
  save('devices.json', D.GROUPS.flatMap(([group, list]) => list.map(d => ({ group, device: d, edges: D.edges(d), folded: D.folded(d)?.id ?? null, tips: D.tips(d), offers: D.offers(d), suited: ['safari', 'chrome', 'brave', 'netscape', ''].map(b => D.suited(d, b)) }))));
  save('layouts.json', D.DEVICES.flatMap(d => Object.keys(D.BROWSERS).flatMap(b => both.flatMap(turned => both.flatMap(folded => both.map(cover => [d.id, b, turned, folded, cover, D.arrange(d, b, { turned, folded, cover })]))))));
  save('agents.json', D.DEVICES.flatMap(d => Object.keys(D.BROWSERS).map(b => [d.id, b, D.agent(d, b)])));
  const colours = [...new Set(D.DEVICES.flatMap(d => d.metals))].concat('tin'); save('metals.json', colours.map(m => [m, D.metal(m) ?? null]));
  save('device-facts.json', [['browsers', D.BROWSERS], ['versions', D.VERSIONS], ['first', D.FIRST], ['groups', D.GROUPS.map(([n, l]) => [n, l.map(d => d.id)])], ['unknown', D.device('nokia-3310').id]]);
};
