// How an address from somewhere else is put into words. The host is what says whose page it is, so it is never what gets cut off, and nothing in front of it can pose as it.
const HIDDEN = /[\p{C}\p{Default_Ignorable_Code_Point}\p{Zl}\p{Zp}]/gu;
export const visible = s => String(s).replace(HIDDEN, c => `⟨${c.codePointAt(0).toString(16)}⟩`);
// The end of a long host name says whose it is, so the start is what goes.
export const short = (host, most = 60) => (host.length > most ? `…${host.slice(-(most - 1))}` : host);
// The whole address, up to `most` characters. A name and password in front of the host are left out, because they can be made to look like one.
export function tell(url, most = 240) {
  let u; try { u = new URL(url); } catch { return visible(String(url).slice(0, most)); }
  if (!u.host) return visible(String(url).slice(0, most)); const rest = u.pathname + u.search + u.hash, head = `${u.protocol}//${short(u.host, 120)}`, room = Math.max(12, most - head.length);
  return visible(head + (rest === '/' ? '' : rest.length > room ? `${rest.slice(0, room - 1)}…` : rest));
}
