# To do

The aim: the same app as the original, with the same screens, and every line of our own code in Rust. A box is ticked only when it was seen working.

## 1. Foundations
- [x] Folder, workspace and Rust tools inside the folder (`./dev` runs cargo)
- [x] The product's name in one place
- [x] Shared interface for a machine: a server over SSH, or this computer
- [x] Engine tried out and chosen: [decision 1](docs/decisions/0001-use-the-macs-own-webkit.md)
- [x] What the screens expect, written down: `docs/port/screens.md`
- [x] Phones, comments, requests and AI tools, written down: `docs/port/devices-and-tools.md`

## 2. Core, without a window
- [x] `link`: login through the system's `ssh`, channels, reconnecting, names looked up on the server
- [x] `gate`: who may reach what, the proxy that only this app can use, error pages, cookies and WebSockets for `localhost`
- [x] `facts`: apps on the server, live processor, memory, disk and network numbers
- [x] `tools`: all phones and foldables, the 18 AI tools, hiding secrets, Custom cURL, typed addresses
- [ ] Every ported function gives the same answers as the original, checked against saved answers

## 3. Engine: `crates/engine`
- [x] Window with the Mac's own buttons in the original's place
- [x] Views: place, order, round corners, show and hide
- [x] The app's own pages under `app://`, with a bridge that only they get
- [x] One separate, lasting profile per space
- [x] localhost reaches the proxy and never this Mac: [decision 2](docs/decisions/0002-localhost-through-the-proxy.md)
- [x] The same check at every start, before a page of a server opens
- [x] WebSockets to `localhost` from pages, then from workers
- [ ] `https://localhost` of a server: refused for now
- [x] Titles, icons, back and forward, new windows, find in page
- [x] Downloads, certificate errors; no camera or microphone for pages
- [x] Web Inspector docked at the bottom and at the right
- [x] Menus, dialogs, clipboard, sleep and wake
- [x] Check at start that every non-public call exists

## 4. App
- [x] The original's screens, unchanged
- [x] The state they show and every action they call
- [x] Tabs: open, close, reopen, move, pin, sleep; favourites and history
- [x] Spaces: servers, this computer, colours, where websites open from
- [x] Connecting: password question, port question, reconnecting
- [x] Start page with the machine's live numbers
- [x] Address bar and search, with private text kept from the search engine
- [x] Settings kept in the same form as the original

## 5. Developer features
- [x] Terminal in the panel, on this Mac
- [x] Terminal on a server, over the login the app already has
- [x] Requests list, sending a request again, Custom cURL
- [x] Phones and tablets in their own window: size, touch, bars, keyboard
- [x] Foldables: open, closed, turned, cover screen (iPhone Duo, Galaxy Z Fold and Flip, Pixel Fold)
- [x] Select UI and comments
- [x] AI connection: all 18 tools, permission questions
- [x] Room for one add-on

## 6. Proof
- [ ] The original's security rules, each with a test: [SECURITY.md](SECURITY.md) lists which have one
- [x] Pages that go through a server cannot connect directly (WebRTC, WebTransport), on the page, in frames, in workers and on the phone: `crates/app/tests/calls.mjs`
- [ ] Find out whether WebKit looks up names early, and where it asks
- [x] Side by side with the original: start page, page, find, terminal, look of a space, servers
- [x] Side by side: phones, Connections, Custom cURL, comments, AI tools
- [x] Side by side: light mode, menus, a page that loads, folding and turning of all three kinds of foldables
- [x] Smallest build that is not slower: `opt-level = "s"`, one unit, full link-time optimization
- [x] Size, memory and start time measured against the packaged original: [differences](docs/differences.md)
- [x] A list of the known differences: [differences](docs/differences.md)

## 7. Linux
- [x] A second engine with the same names, on WebKitGTK and GTK 4: [decision 3](docs/decisions/0003-webkitgtk-on-linux.md)
- [x] localhost of a server reaches the proxy and never this computer: the same probe as on the Mac, `GOOD`
- [x] All tests, the AI tools, the add-on over a private SSH server, and every way to close a phone
- [x] With a real pointer and real keys: typed addresses, menus, terminal, developer tools, Select UI, a phone
- [x] Foldables: open, closed and turned
- [x] Ctrl instead of ⌘ in every menu and hint
- [x] A package for Debian and Ubuntu and an archive for the others: `./pack`
- [x] Pages that go through a server cannot connect directly: calls (WebRTC) and WebTransport
- [ ] The same with a WebKit for Linux that has calls. Ubuntu 24.04 and Fedora 45 build it without them, so the switch for calls has never been seen working there
- [ ] A real desktop: GNOME and KDE, Wayland, a graphics card, two screens
- [ ] WebKit's sandbox with the package's AppArmor file, on an Ubuntu that is not a container
- [ ] Sound and video, saving files, sleep and wake
- [ ] Processors other than x86-64
- [ ] Memory: the start page takes about 390 MB without a graphics card. Measure it with one, then find out what holds it

## 8. Windows
- [x] A third engine with the same names, on WebView2: [decision 4](docs/decisions/0004-webview2-on-windows.md)
- [x] localhost of a server reaches the proxy and never this computer: the same probe as on the Mac, `GOOD`
- [x] SSH done by the app itself, with your config, keys and known servers
- [x] All tests that make sense there, the AI tools, the add-on, and every way to close a phone
- [x] Pages that go through a server cannot connect directly: `calls.mjs`
- [x] Ctrl instead of ⌘ in every menu and hint
- [x] With a real pointer and real keys: typed addresses, terminal, developer tools, a phone that opens, moves and closes
- [x] The same for a server's terminal, ssh's questions, menus, what a page asks, saving a file, Select UI, and a window that is moved, resized, snapped, maximized, minimized and closed
- [ ] The app's shortcuts while the keyboard is in the developer tools, which are a window of the engine
- [ ] The app's own screens on a Windows that is set to dark. Websites and phones do turn dark
- [x] An archive with the program, its icon and its version: `./pack-windows`
- [ ] An installer, and a signature, so that Windows does not warn
- [ ] A computer with an Intel or AMD processor and a graphics card, two screens, sleep and wake. Look at the round corners of pages there
- [ ] Measure memory, size and start time on a real computer
- [ ] Build it on Windows itself

## 9. Finished apps
- [x] A finished app for the Mac: `./pack`
- [x] Licence texts of the crates, `LICENSE`, `NOTICE` and the licence of xterm.js inside every finished app: `docs/licences/make.mjs` collects them
- [x] Every way to close a phone takes its window off the screen, with the round buttons in it: `crates/app/tests/windows.mjs`
- [x] The address field and what ssh asks lie in front of the page that is open, also when a shortcut opens them: `crates/app/tests/front.mjs`
- [ ] Built and tested once with Rust 1.95, the oldest version `Cargo.toml` promises
- [ ] Signed by a registered developer, so that it opens on other Macs without a warning
