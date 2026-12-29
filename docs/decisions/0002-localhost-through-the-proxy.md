# 2. localhost reaches the server through our own proxy

**Decided 27 December 2026.** Tested on macOS 27.3 only.

## The problem
In a server's space, `http://localhost:3000` has to mean port 3000 of the server. The app has a proxy that carries such requests over SSH. But WebKit never sends localhost to a proxy: it connects to this Mac.

## What we do
1. **We link the app as if it was made with the macOS 14.5 SDK** (`crates/app/build.rs`). WebKit then uses its older network code, which does send localhost to a proxy. Nothing in memory is changed.
2. **Each profile has a proxy port of its own.** The proxy is set with a call of WebKit that is not public (`Profile::through`). Its dictionary has six entries. A seventh about exceptions, even an empty one, sends localhost around the proxy again.
3. **The proxy only accepts this app.** Its password does not work with the older network code, so the proxy asks the Mac which process owns each connection (`owns`) and closes all others.
4. **What still goes around the proxy is blocked** (`Fence`): `https://` and WebSockets to localhost. WebSockets are renamed by a script, so they do arrive. `https://localhost` of a server cannot be opened yet.
5. **Every answer carries a mark.** A localhost page without it is refused, so this Mac's own localhost can never pose as the server's.

## What it costs
- Apple calls the older network code deprecated. A later macOS may remove it. Then server pages must stay shut until there is another way, never show this Mac's pages instead.
- The older SDK number switches off newer behaviour of pages. We turn back on the three differences that were measured (`MODERN` in `page.rs`). There may be more.
- These calls are not allowed in the Mac App Store.

## How to check it
```
./dev run -p engine --example probe
```
A server that must never be reached listens on this Mac, and a page tries every way to localhost. The last line has to be `GOOD`. Run it on every new version of macOS.

## What was tried and did not work
The public proxy setting, `matchDomains`, SOCKS, and passwords in six forms. Taking over `http://` completely does work, but loses file uploads, service workers and the cache.
