# gate

Decides what a page may reach, and carries what is allowed through the server's machine. Nothing is ever dialled from this computer: every connection is opened by `Machine::open`, or fails.

There are two ways in and one set of rules. `Proxy` listens on 127.0.0.1 and takes what the engine sends. `Gate::carry` answers one request for the app itself.

## For the app

- **`Proxy::start(gate, profile, ours)`** opens one port for one profile. The port says who asks, so there is no password. `ours(address)` is asked about each connection before a byte is read. It may wait. On false the connection is closed without a word. Dropping the `Proxy` ends everything that goes through it.
- **The mark.** Every answer has the header `x-own-mark` (`MARK`), and `gate.mark(profile)` gives its value. It is new for each run and profile, and one that a server sends is removed. Refuse a localhost page without it. Three things to know: a page can read the mark of its own profile, a page kept in the engine's cache has the mark of the run that fetched it, and an answer made up by a service worker has none.
- **`SCRIPT`** has to run in every page and frame before their own scripts. It renames WebSockets to `lo--localhost.invalid`, `lo--127-0-0-1.invalid` or `lo--v6.invalid`, because the engine would send the real names around the proxy. The gate puts it in front of workers itself, and the script does so for `blob:` and `data:` workers.
- **`Setup::cookies` and `Setup::set_cookies`** stand in for the engine's cookies under those names. Both get the real address, such as `http://localhost:3000/live`.
- **`gate.pass(port, sealed)`** lets one request that the person typed through, to one port.

## The rules

- The dev profile reaches allowed ports on the server's localhost, and public websites. The web profile reaches public websites only.
- Names are looked up on the server, and the checked address is what gets dialled. One bad address condemns a name.
- Only a page of localhost may call localhost. The `Sec-Fetch` headers, `Origin` and `Referer` say who asks. Without them the answer is no. If the app names the page too, both have to agree.
- Under the other names only WebSockets pass, only the `Origin` counts, and it has to be there. The server sees the real `Host`. A Cookie header that came in is dropped.
- Inside a tunnel to localhost or to port 80, ordinary requests get the same checks. What is encrypted is passed on unseen.

`wss://` to localhost is not carried: the script leaves it alone, and the engine has to block it. To support it, the gate would have to end the encryption with a certificate that the engine trusts, and start it again towards the server.

## Tests

`./dev test -p gate`. The files in `tests/golden` hold what the original answered: 26,000 addresses, names and labels, and 266 whole requests through its proxy. To write them again: `node crates/gate/tests/golden/make.mjs <folder of the original>`.

The script needs a browser, so these tests only check where it is put. It was tried by hand in WebKit on macOS 27.3.

## Differences from the original

- One port for each profile and a check of the other side, and no password. No HTTP/2 or TLS towards the browser, so there is no certificate. No switch to turn the rules off.
- HTTP is read strictly. Two lengths, a length together with chunks, half line endings, a second `Host`, letters outside ASCII in the address and other encodings than `chunked` are refused: 400 for a page, 502 for a server. More than 2000 header lines give 431.
- A connection may rest for 60 seconds, and the head of a request has 60 seconds to arrive (408). Connections to servers rest for 120 seconds at most.
- A tunnel to localhost or to port 80 is accepted first and checked after, so that people see the error page. Others are answered 403 or 502 as before.
- WebSockets also work as ordinary requests. A strange page gets a 403, where the original hung up.
- `file:` addresses never count as pages of localhost.
- Workers are asked for uncompressed and never from the cache. JavaScript answers get `Vary: Sec-Fetch-Dest`, or the engine would use a cached copy without the script.
- No `Date` header is added.

## Your own spaces

With `Setup::home` the same gate serves pages whose localhost is this computer (`src/home.rs`). The rule is another one: a page may call things as close to home as itself, or further away (0 the internet, 1 the network around this computer, 2 this computer). Names are looked up here and count as the closest address they have; a page's own name keeps the lowest answer it ever gave.

- The engine says who asks (`Sec-Fetch-*`) only on the way to localhost. So the app tells the gate where its tabs and frames go (`Home::sends`, `Home::leaves`). Everything else near home needs an `Origin` or a `Referer`, and is refused without one. Pages on the home network that ask for `no-referrer` get `same-origin` instead, or they would be cut off from themselves.
- A tunnel to a name near home opens only after a tab was let through to that host. For written-out addresses the engine's own rules watch over it (`fenced`).
- `Home::leave` changes the way out: straight, through a server (its names, and the rules of its web profile), or not at all. Call `Gate::forget` and `Proxy::cut` with it, so that nothing goes on the old way.
- `tests/golden/home.mjs` asks the original guard; `src/home.rs` compares 7800 single requests and 300 runs of tabs with its answers.
