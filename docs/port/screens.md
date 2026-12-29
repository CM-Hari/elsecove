# What the screens expect from the main process

Written from the Electron app (version 0.1.0, Electron 45.8.2). The screens in `app/ui` and `app/term` are reused unchanged, so everything here is a contract: a name, a type, a `null` or a missing field that differs will show on screen or break it.

**How to read it**

- `main.mjs:394` means `app/main.mjs`, line 394. `ui/side.js:16` means `app/ui/side.js`. `core/…` is `core/…`.
- "This Mac" is the value of `LOCAL` on macOS. On other systems it is `This computer` (`server.mjs:20`). `thisMac` is the same text with a small first `t`: `this Mac`, `this computer` (`main.mjs:108`).
- "Own space" is a space on this computer (`local: true`). There is always the main one, called `This Mac`, and any number of others whose name is `~` plus an id. Every other space is a server.
- "Page" is a tab's website. A phone window holds a second page for the same tab, its `twin` (`tab.mjs:1`).
- **UNCLEAR** marks what the code does not settle, or what looks like a mistake that a port has to decide about. They are listed together in [section 10](#10-unclear-points-and-oddities).
- **CHECKED** marks something that was seen by running the unmodified `app/main.mjs` in plain Node against a small stand-in for Electron. That confirms the data, the texts and the arithmetic. It does not confirm anything about Electron or Chromium themselves. Everything else comes from reading.

| | Count |
|---|---|
| Actions (`acts`) | 82 |
| Fields at the top of the state | 22 (125 with everything nested) |
| Events | 11 |
| Menus in the menu bar | 9 on a Mac, 8 elsewhere |
| Context menus | 8 |
| Native dialogs | 4 |
| Shortcuts in the menu bar | 28, and 18 more on hidden numbered items |

**Contents:** [1 Bridge and pages](#1-the-bridge-and-the-pages) · [2 Actions](#2-every-action) · [3 State](#3-the-state) · [4 Events](#4-every-event) · [5 Saved files](#5-the-saved-files) · [6 Layout](#6-layout) · [7 Menus, dialogs, keys](#7-menus-dialogs-and-keys) · [8 Easy to miss](#8-behaviour-that-is-easy-to-miss) · [9 Terminal](#9-the-terminals-own-page) · [10 Unclear points](#10-unclear-points-and-oddities)

---

## 1. The bridge and the pages

### 1.1 `window.bridge`

`app/preload.cjs:1-6` puts one object into the interface page, and nothing else:

| Member | Call | What happens | Returns |
|---|---|---|---|
| `act(type, data)` | `bridge.act('go', { text: 'a', fresh: true })` | Sends one request to the main process: `ipcRenderer.invoke('act', type, data)` | A `Promise` with whatever the action returned |
| `onState(f)` | `bridge.onState(s => …)` | Calls `f(state)` for every message on the channel `state` | Nothing useful. The screens ignore it |
| `onEvent(f)` | `bridge.onEvent((name, data) => …)` | Calls `f(name, data)` for every message on the channel `event` | Nothing useful |

`onState` and `onEvent` add a listener each time they are called. There is no way to take one off. The interface calls each exactly once (`ui/ui.js:27-28`). `ui/dom.js:3` wraps `act`: `act = (type, data) => window.bridge.act(type, data)`.

**The receiving end** (`main.mjs:511`):

```js
ipcMain.handle('act', (e, type, data) => { if (!from(e, ui, 'ui') || !Object.hasOwn(acts, type)) throw new Error('not allowed'); return acts[type](data); });
```

1. The request counts only if it comes from the interface's own view, from its main frame, and if that frame's origin is exactly `app://ui` (`pages.mjs:37`). Otherwise the promise rejects with `not allowed`.
2. `type` must be an action's own name. Inherited names such as `toString` reject too. **CHECKED**
3. The action gets **one** argument, `data`. It is `undefined` when the screen left it out.
4. A promise is awaited. A thrown error rejects the screen's promise. Most screens do not catch that, so it ends as an unhandled rejection and nothing visible happens. `ui/curl.js:107` and `ui/net.js:21,53` do catch it.

**Values cross by structured clone, not by JSON.** The screens depend on the difference between `undefined`, `null` and `''`. If the new bridge uses JSON, take care of these:

| Where | What matters |
|---|---|
| `join` | `{}` means connected, `{ failed: '' }` means you cancelled, `{ failed: 'text' }` means it failed (`ui/servers.js:17-20`) |
| `net` | `machine` must be **missing** when it was not asked for. `null` means "could not be read" and is drawn (`ui/net.js:23`) |
| `go` | `null` is success. Any string, **also an empty one**, opens the command bar again (`ui/command.js:77`) |
| `pickSave` | A string is shown as the problem. Nothing at all means it was saved (`ui/pick.js:49`) |
| `pickTry` | `null` as a value puts the page's own value back. A missing key changes nothing (`pick.mjs:84-85`) |
| `answer` | `null` cancels, `''` is an empty password (`main.mjs:508`) |
| `find` in a tab | `of` is missing until the first result, and `0` means no matches (`ui/ui.js:51`) |

Functions and class instances never cross. No `Date`, `Map` or binary value is sent either: times are milliseconds since 1970, pictures are `data:` addresses.

### 1.2 The view that shows the interface

One view covers the whole window at all times (`main.mjs:547-556`): sandboxed, isolated from its preload, no Node, transparent background (`#00000000`), in the session described below. It loads `app://ui/index.html`. `lockDown` (`pages.mjs:38`) refuses every new window, every navigation the page starts, and every `<webview>`.

The window behind it is see-through with the material `fullscreen-ui` (`main.mjs:546`), and the page's own background is transparent. What you see as the coloured frame is `#tint`, an element with a hole cut out where the page is (see [6.6](#66-what-the-interface-does-with-the-same-numbers)).

`-webkit-app-region: drag` and `no-drag` in `ui/style.css:31-32, 65-66, 160` are how the window is moved: by the sidebar and by the top 8 px. **A web view that does not know this property needs another way to do it.** While the command bar or a dialog is open nothing drags.

### 1.3 The `app://` scheme

Registered before the app is ready as `standard`, `secure` and `stream` (`pages.mjs:22`). So each host is an origin of its own (`app://ui`, `app://term`, `app://device`), relative addresses and ES modules work, and it counts as a secure context.

The session is called `own` and lives in memory only (`pages.mjs:25-35`):

- The only permission granted is `clipboard-sanitized-write`, for a request and for a check.
- Every request whose address does not match `^(app|data|blob:app):` is cancelled. Nothing in these pages can touch the network.

**What a request gets** (`pages.mjs:30-33`), in this order:

1. If an add-on answers for that host, its `Response`, when it gives one.
2. The key is host plus path, for example `ui/index.html`. **The query is ignored.** `app://ui/` has no file and is a 404; there is no index page. **CHECKED**
3. Any method but `GET`, or an unknown key: status 404, an empty body, none of the headers below. **CHECKED**
4. Otherwise status 200 with exactly these headers:

| Header | Value |
|---|---|
| `content-type` | the type from the table below, then `; charset=utf-8`, also for pictures |
| `x-content-type-options` | `nosniff` |
| `cache-control` | `no-store` |

There is **no** content security policy header. Each page carries its own in a `<meta>` tag.

| Ending | Type (`pages.mjs:8`) |
|---|---|
| `.html` | `text/html` |
| `.js`, `.mjs` | `text/javascript` |
| `.css` | `text/css` |
| `.webp` | `image/webp` |
| `.woff2` | `font/woff2` |
| `.wasm` | `application/wasm` |

Any other ending would get the type `undefined`. No such file is in the list.

### 1.4 Every file

`pages.mjs:9-18`. Nothing outside this list can be read, and the preload files are not in it.

| Address | File |
|---|---|
| `app://ui/look.css`, `app://term/look.css`, `app://device/look.css` | `app/look.css` |
| `app://ui/tell.mjs`, `app://term/tell.mjs`, `app://device/tell.mjs` | `core/tell.mjs` |
| `app://ui/quote.mjs`, `app://term/quote.mjs`, `app://device/quote.mjs` | `core/quote.mjs` |
| `app://ui/brand.mjs` | **made, not a file**, see 1.5 |
| `app://ui/…` | every file in `app/ui`, listed once when the app starts: `answer.js` `command.js` `connect.js` `curl.js` `dock.js` `dom.js` `full.html` `home.js` `index.html` `json.js` `machine.js` `net.js` `notes.js` `pick.js` `servers.js` `side.js` `style.css` `ui.js` |
| `app://term/index.html`, `term.js`, `term.css` | `app/term/` |
| `app://term/xterm.mjs` | `node_modules/@xterm/xterm/lib/xterm.mjs` (6.0.0) |
| `app://term/xterm.css` | `node_modules/@xterm/xterm/css/xterm.css` |
| `app://term/addon-fit.mjs` | `node_modules/@xterm/addon-fit/lib/addon-fit.mjs` (0.11.0) |
| `app://term/addon-web-links.mjs` | `node_modules/@xterm/addon-web-links/lib/addon-web-links.mjs` (0.12.0) |
| `app://device/index.html`, `device.css`, `device.js`, `body.js`, `bars.js`, `keys.js`, `system.js`, `glass.webp` | `app/device/` |
| `app://device/dye.js` | `app/dye.js` |
| `app://device/dom.js` | `app/ui/dom.js` |
| `app://device/devices.mjs` | `core/devices.mjs` |

`app/ui/json.js` is also imported by the main process (`requests.mjs:12`), for `tidyJson`. A Rust side needs its own version that gives the same text.

### 1.5 The made file `ui/brand.mjs`

Its whole body is one line, without a line break at the end (`pages.mjs:18`). **CHECKED**

```js
export const NAME = "Elsecove";
```

The name is `productName` in `package.json`, written as JSON. Imported by `ui/net.js:2`, `ui/connect.js:2`, `ui/home.js:3` and `ui/curl.js:2`. Without it the interface does not start at all, because a failed import stops every module that depends on it.

Other names made from `package.json` (`core/brand.mjs`): `ID` = `elsecove`, `VERSION` = `0.1.0`, and `ELSECOVE_` in front of the environment variables `DATA` (folder for the saved files), `TEST`, `HIDDEN` (the window is shown without taking the focus), `SSH_ARGS`, `EXTRA`, `SOCK`.

### 1.6 The content security policies

| Page | Policy, exactly |
|---|---|
| `ui/index.html:5` | `default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data: app:` |
| `ui/full.html:4` | `default-src 'none'; style-src 'unsafe-inline'` |
| `term/index.html:5` | `default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'` |
| `device/index.html:5` | `default-src 'none'; script-src 'self'; style-src 'self' 'sha256-XNfYdUW7S7AWSxlvq47SGsGIxvvzKwvUGdsFQQ/zXf4='; img-src 'self' data:` |

`ui/index.html` allows no inline style. The screens set styles only through the object model (`style.setProperty`), which the policy permits. A script that a new host injects as an inline `<script>` tag would be **blocked** in all four. The bridge has to be put in by the host itself, before the page's own scripts run. `script-src 'self'` must match `app://ui`, so the scheme needs a real origin.

### 1.7 The other pages

- `app://ui/full.html` is a small notice for a page that fills the window. It has no bridge. The main process changes its text by running a line of script in it (`full.mjs:12`), see [6.7](#67-a-page-that-fills-the-window).
- `app://term/index.html` has a bridge of its own, `window.shell`, see [section 9](#9-the-terminals-own-page).
- `app://device/index.html` draws a phone. Its bridge is `window.device` with `send(what, data)` and `on(name, f)` for the names `device`, `page`, `press`, `flash`, `loose` (`device/preload.cjs`). It is the only page that may hold a `<webview>`. Its messages are answered in `device.mjs:154-181`. They are outside this document.
- An add-on can bring pages under a name of its own with `serve` and `answer` (`pages.mjs:19-21`). `ui`, `term` and `device` are taken and throw `The name ui is taken.`

---

## 2. Every action

All 82 are members of `acts` (`main.mjs:393-510`). `closeTab`, `connect`, `join`, `serverList`, `newSpace`, `forget` and `pane` are written there in shorthand; the functions are further up. **CHECKED**: the count and the names.

Used below:

- **push** means `push()`: the whole state is sent soon, see [3.4](#34-when-a-push-happens).
- **toast** means the event `toast`, see [4](#4-every-event). Unless it says otherwise, a toast has no button.
- **current tab** is `tabs.find(t => t.id === front[space])` (`main.mjs:53`), or nothing on a start page.
- "Returns nothing" means `undefined`.
- An action that is marked *no screen* is reached only from a menu.

### 2.1 Two functions most of them use

**`open(url, options)`** (`main.mjs:256-272`) opens an address in a tab. Options: `tab` (default the current tab), `profile`, `fresh`, `server`, `space`, `mine`, `by`, `port`.

1. With `space`: that space must be in `saved.order`, or it returns `That space is gone.`
2. Without a tab, or with `fresh`: a new tab in `server`, or in the space you are in (`newTab`, `main.mjs:235`). It goes to the **top** of the list, its space becomes the one you see, it becomes the front tab, and there is a push.
3. The tab becomes the leader of its phone, if it has one (`phones.used`).
4. A tab that is asleep gets `url`, and a `title` made from the address if it had none. Push.
5. If the space's server is not `up`, it connects. When that fails, it returns `s.error`. That is **`''` when you cancelled the login**. On success it stores `saved.servers[name].last = now`, saves, and starts `refresh()`. If the tab was closed meanwhile it returns `null`.
6. For an own space with a chosen way out (`saved.exit`) and an address that is not localhost: `going` is set if there is a page already, `loading = true`, `error = null`, push, then it waits for `wayOut` ([8.9](#89-the-way-out)). If that gives a reason, the tab gets `error: { url, text }`, `going: ''`, push, and `open` returns `null`: the error is shown by the tab, not by the return value.
7. The profile is `dev` for localhost, always. Otherwise `profile`, or `web`.
8. If it is localhost and `mine` or `port` is set, the port is allowed from now on: `server.grants.add(port)`. This is not saved.
9. The page is loaded ([8.3](#83-loading-and-errors)). Push. If the tab is the current one and the interface is not raised, the page gets the focus.
10. It waits **until the page has finished loading or failed** and returns `null`. A page that fails is still `null`.

**`toUrl(text, engine)`** (`address.mjs:9-21`) turns typed text into an address, in this order:

| Typed | Becomes |
|---|---|
| nothing, or spaces only | `null` |
| 1 to 5 digits, with or without `:` in front | `http://localhost:<digits>/` |
| starts with `http://` or `https://` | that address, or `null` if it cannot be read |
| no spaces, and the host is a loopback name or address | `http://` + text |
| no spaces, and the host looks like `a.b` | `https://` + text, or `http://` for an IPv4 address. Not when the text is **only** a file name such as `node.js` or `package.json` (list at `address.mjs:7`) |
| no spaces, and starts with a scheme such as `file:` or `javascript:` followed by anything but a digit | `null` |
| anything else | the search address of the engine, with the text encoded by `encodeURIComponent` |

**UNCLEAR**: `javascript:1` is a search, because a digit after the colon is read as a port. **CHECKED**

### 2.2 The window and the interface

| Action | Argument | What it does | Returns | Called by |
|---|---|---|---|---|
| `ready` (`main.mjs:394`) | none | push | nothing | `ui/ui.js:98` once at the start; `ui/net.js:12,17` and `ui/notes.js:18` to be drawn again |
| `raise` (`main.mjs:395`) | `'focus'`, `'over'` or `false` | Sets `raised` to it and does the layout **at once**, without a push. A truthy value puts the interface on top of the page. `'focus'` also focuses the interface. A falsy value gives the focus back to the add-on or the current page ([8.1](#81-focus)) | nothing | `ui/command.js:74,77,89`; `ui/servers.js:19,23,52,56`; `ui/connect.js:25,26`; `ui/side.js:128` (`'over'`), `130` |
| `side` (`main.mjs:471`) | none | Flips `saved.side`. The next layout glides. `raised = false`. **Saves at once.** Push | nothing | `ui/side.js:157`, `ui/command.js:17`, menu ⌘S |
| `width` (`main.mjs:471`) | number, the pointer's x | `saved.width = min(420, max(210, round(+n) or 248))`. Layout at once, then push. **Not saved by itself** ([5.3](#53-when-it-is-written)) | nothing | `ui/side.js:149` for every pointer move, `150` with `248` |
| `reveal` (`main.mjs:474`) | path, a string | If it is a string and the file exists, shows it in Finder | nothing | toasts with `act: 'reveal'` |

`raise` does not check its argument. `'over'` is only different from `'focus'` in that this action does not move the focus.

### 2.3 Tabs

#### `closeTab` (`main.mjs:397`, `239-247`)
- **Argument**: the tab's id, a number.
- **Does**: unknown id: nothing. Closes its phone window. If it has an address, it is put on the list of closed tabs as a group of one: `{ space, kind, ok, url, title, icon }`, where a favourite is kept as `today`. Then:
  - A **pinned tab that is awake goes to sleep** instead: its view is closed, `url = base`, `title = baseTitle`, `loading = false`, and `error`, `notice` and `find` are `null`.
  - Any other tab is removed. That includes a pinned tab that is asleep already.
  - If it was in front of its space, the next tab that is **awake** comes to the front: first those after it in the order favourites, pinned, today, then those before it, nearest first. If there is none, the start page.
  - Push.
- **Returns** nothing. **Changes** `tabs`, `active`.
- **Called by** `ui/side.js:17` (middle click), `ui/side.js:21` (the cross), menu ⌘W.
- The next page does **not** get the focus.
- **UNCLEAR**: a pinned tab that you close is also put on the closed list. *Reopen closed tab* then finds the sleeping one and wakes it.

#### `selectTab` (`main.mjs:397`, `248-252`)
- **Argument**: id.
- **Does**: its space becomes the one you see, it becomes the front tab, push. Asleep with an address: opens it, with `port: t.ok`, so that a port you had allowed is allowed again. Otherwise the page gets the focus.
- **Returns** nothing, and does not wait for the page.
- **Called by** `ui/side.js:17,18`, `ui/command.js:42`.

#### `go` (`main.mjs:398`)
- **Argument**: a string, or `{ text, fresh }`. With `fresh` true it opens in a new tab, otherwise in the current one.
- **Does**: `toUrl`, then `open(url, { fresh, mine: true })`.
- **Returns**: a promise. `null` when the page has loaded, failed, or was refused in the tab. `That kind of address cannot be opened here.` when `toUrl` gave nothing. The server's error, or `''`, when it could not connect.
- **Called by** `ui/command.js:38,85`. The command bar opens again when it gets a string and the best match was chosen (`ui/command.js:77`).

#### `openUrl` (`main.mjs:399`)
- **Argument**: address. Anything that does not start with `http:` or `https:` is ignored.
- **Does**: `open(url, { fresh: true, mine: true })`. **Returns** its promise, or nothing. **Called by** `ui/home.js:92`, a recent page.

#### `openPort` (`main.mjs:400`)
- **Argument**: port, a number or a string of digits.
- **Does**: looks for a tab of this space that shows localhost on that port and selects it. Otherwise opens `http://localhost:<port>/` in a new tab, `mine`.
- **Returns** a promise with `null` or an error string, or nothing for a tab that was awake.
- **Called by** `ui/side.js:68`, `ui/home.js:86,88`, `ui/command.js:43`.

#### `home` (`main.mjs:401`)
- **Does**: `front[space] = null`, `homeRev++`, push, then `refresh()` of the machine. Leaves the add-on's view too. **Returns** nothing.
- **Called by** `ui/side.js:69` (*more*), `ui/side.js:96` (a click on the space you are in), `ui/home.js:31`, `ui/command.js:23`, menu ⇧⌘H.

#### `back`, `forward` (`main.mjs:402`, `337`)
- **Do**: the tab becomes the leader of its phone; if the page can go that way, it does. **Return** nothing. **Called by** `ui/side.js:158`.

#### `reload` (`main.mjs:403`)
- **Does**: no tab: `refresh()` of the machine, returning its promise of `true` or `false`. A tab: `phones.reload` (`phone.mjs:86`): the page, and the phone in step with it. A page with an error is **opened** again with `error.url`, any other is reloaded.
- **Called by** `ui/side.js:158`, `ui/home.js:31` (*Try again*), menu ⌘R.

#### `stop` (`main.mjs:404`)
- **Does**: stops loading. **Returns** nothing. **Called by** `ui/side.js:158`, the same button while the page loads.

#### `reopen` (`main.mjs:405-409`)
- **Does**: takes the last group off the closed list. Nothing there: toast `No closed tabs to reopen`. For each entry, from last to first: skipped when its space is gone; a pinned one that is still there is used again; otherwise a sleeping tab is made and put at the top. If the group gave exactly one tab it is selected, which loads it. Otherwise push.
- **Returns** nothing. **Called by** `ui/command.js:32`, the *Undo* button of a toast, menu ⇧⌘T.
- The list lives in memory only and has no limit. A `clearToday` of tabs that never had an address leaves an empty group on it, so the next *Reopen closed tab* does nothing you can see.

#### `clearToday` (`main.mjs:410-414`)
- **Does**: closes every tab of kind `today` in this space, as **one** group on the closed list. None: nothing happens. Toast `1 tab closed` or `<n> tabs closed` with the button `Undo` → `reopen`.
- **Returns** nothing. **Called by** `ui/side.js:161`, `ui/command.js:33`.

#### `moveTab` (`main.mjs:415-422`)
- **Argument**: `{ id, kind: 'pin' | 'today' | 'fav', before?: id }`. An unknown id, another kind, or `id === before`: nothing.
- **Does**, by kind:
  - `fav`: adds `{ url, title, icon }` to the favourites, unless the address is there already or there are 12. `t.fav = url`, `base = ''`.
  - `pin`: if it was not pinned, `base = url` and `baseTitle = title`. `fav = null`.
  - `today`: `base = ''`, `fav = null`.
  - Then the tab is taken out and put before `before`, or at the end of the list. Push.
- **Returns** nothing. **Called by** `ui/side.js:59`, dropping a tab.
- **UNCLEAR**: with 12 favourites a tab still becomes a `fav`, though no favourite was added for it. The sidebar shows no row for such a tab, so it disappears from sight while it is open.

#### `pin` (`main.mjs:423`)
- **Argument**: id, or nothing for the current tab. No address: nothing.
- **Does**: pins it, or unpins it if it was pinned. An unpinned tab goes before the first of today's tabs. Toast `Tab pinned` or `Tab unpinned`.
- **Called by** `ui/command.js:24`, the tab's menu, menu ⌘D.

#### `copyLink` (`main.mjs:424`)
- **Does**: copies the current tab's address, toast `Link copied`. No address: nothing. **Called by** `ui/side.js:160`, `ui/command.js:25`, menu ⇧⌘C.

#### `tabMenu` (`main.mjs:425-430`)
- **Argument**: id. **Does**: opens the tab's menu at the mouse ([7.2](#72-context-menus)). **Called by** `ui/side.js:18`.

#### `openFav` (`main.mjs:431`)
- **Argument**: the favourite's address. **Does**: selects the tab of this space with that `fav`. Otherwise a new tab of kind `fav`, with the favourite's icon, opened with `mine`. **Returns** nothing, without waiting. **Called by** `ui/side.js:76`.

#### `favMenu` (`main.mjs:432`)
- **Argument**: address. **Does**: opens the favourite's menu. **Called by** `ui/side.js:76`.

#### `find` (`main.mjs:472`)
- **Argument**: `{ text, back?, again? }`. No page: nothing.
- **Does**: with text: `find.text` is set (the old `at` and `of` stay until the next result), and the page is searched forwards, or backwards with `back`. Without `again` it is a new search; with it, the next match. In Electron's terms `findInPage(text, { forward: !back, findNext: !again })`, where **`findNext: true` starts a new search**. With an empty text the search ends, the marks go, and `find` is `{ text: '' }`. Push.
- The answer comes later, from the page: `find.at` and `find.of`, and a push (`tab.mjs:51`). Only final results count.
- **Called by** `ui/ui.js:93, 95, 96, 97`.

#### `findOpen` (`main.mjs:473`)
- **Does**: no page: nothing. `find` becomes `{ text: '' }` unless it is open. Push. The interface gets the focus. Event `focusFind`. **Called by** `ui/command.js:26`, menu ⌘F.

#### `findDone` (`main.mjs:473`)
- **Does**: `find = null`, ends the search and keeps what was found selected, focuses the page, push. **Called by** `ui/ui.js:94, 97`.

### 2.4 Spaces and servers

#### `connect` (`main.mjs:133-142`)
- **Argument**: the server's name as typed. It is made a string and trimmed.
- **Does**: not a server: returns the text below. Adds the name to `saved.order` if it is new. **Goes to that space at once.** Push. Connects. On success: `last = now`, saves, waits for `refresh()`, push.
- **Returns**: a promise with `null`, also when it failed, because the start page shows why. `Type a server as name, user@host or user@host:22.` when the name cannot be one.
- What counts as a server is decided by `serverFor` (`main.mjs:89-104`): a name from the person's SSH config, or text that `destination` accepts (`core/hosts.mjs:36-41`).
- **Called by** `ui/home.js:57`, the space's menu.

#### `join` (`main.mjs:144-152`)
- **Argument**: as above.
- **Does**: you **stay where you are**. `homeRev++`, push, connects. Only on success is it added to `saved.order`, with `last = now`; then it saves, `homeRev++`, push, and refreshes without waiting.
- **Returns**: `{}` on success. `{ failed: '<why>' }`, or `{ failed: '' }` when you cancelled. An own space or a name that cannot be a server: `{ failed: 'Type a server as name, user@host or user@host:22.' }`. **CHECKED**
- **Called by** `ui/servers.js:17`.

#### `space` (`main.mjs:435`, `131`)
- **Argument**: a space's name. Not in `saved.order`: nothing.
- **Does**: `space = name`, `homeRev++`, push, starts `refresh()`, redraws the terminal for that machine. It **connects to nothing**, and does not move the focus. **Returns** nothing.
- **Called by** `ui/side.js:96`, `ui/command.js:21`, the *Open* button of the toast from `ui/servers.js:20`.

#### `serverList` (`main.mjs:153-157`)
- **Returns** at once an array. It holds the hosts of the SSH config, the servers in `saved.servers`, and any that are not `idle`. Hosts whose user is `git` are left out.

```json
{ "name": "devbox", "at": "ana@203.0.113.10", "hue": 172, "tone": 1, "icon": "", "mine": true,
  "last": 1798362000000, "status": "up", "error": "", "load": 12, "memory": 41, "disk": 38, "listed": true, "apps": 1 }
```

| Field | Meaning |
|---|---|
| `at` | `user@host:port` from the SSH config, `''` when it says nothing about it |
| `mine` | you have used it, or it is not in the SSH config |
| `last` | when you last connected, `0` for never |
| `listed` | it is in the SSH config |
| `load`, `memory`, `disk` | 0 to 100, or `null` when unknown |
| `apps` | how many **likely** apps run there, or `null` when unknown |

- Order: connected ones first, then by `last`, latest first. **CHECKED**
- **Called by** `ui/servers.js:48`, again after every state while that window is open.

#### `newSpace` (`main.mjs:159-164`)
- **Does**: an own space with the id `~` + the time in base 36, the title `Space <n>` (n starts at 2, the first that is free), and the first colour no space uses. Saves. Goes there. Focuses the interface. Then, one turn later, the event `look` with the id, so that its name can be typed over.
- **Returns** the id, for example `~my5ecggu`. **Called by** `ui/side.js:98`, `ui/command.js:20`, menu ⌘N.
- **CHECKED**: the state with the new space comes before the event. If another push happened less than 30 ms earlier, the event comes **first**, and `openLook` (`ui/side.js:121`) finds no such space and does nothing. See [10](#10-unclear-points-and-oddities).

#### `forget` (`main.mjs:175-186`)
- **Argument**: a space's name. The main space, or one that was never used: nothing.
- **Does**: asks with a native dialog ([7.4](#74-native-dialogs)) if it is a server, or if it has tabs with an address. An empty own space goes without asking. Then asks about unsaved documents of an add-on. Then: the add-on's view is dropped; if it was the way out, that is reset to this Mac; its tabs, phones and shells are closed; it is disconnected; a server's cookies, cache and logins are wiped; its comments, history and saved entries are removed; saved. If you were there you go to This Mac, otherwise push.
- **Returns** a promise of nothing. **Called by** `ui/side.js:127` (*Delete space*), the space's menu.

#### `disconnect` (`main.mjs:436`)
- **Argument**: name. Own space or unknown: nothing.
- **Does**: asks about unsaved documents. Drops the add-on's view. Every tab of it goes to **sleep** (kept in the list, `error`, `notice` and `find` cleared, not loading), and its phones close. Its front becomes the start page. Disconnects, which also cancels a login that is under way. Push.
- **Called by** `ui/home.js:37`, `57` (*Cancel*), `ui/servers.js:32`, the space's menu.

#### `exit` (`main.mjs:438-445`)
- **Argument**: the server that your own spaces leave through, or `''` for this Mac.
- **Does**: remembers which choice is the latest, so an older one that is still connecting is dropped. The same as now, or not a server: nothing. Choosing what is set already therefore also drops a choice that is still connecting.
  1. Not connected: toast `Connecting to <name>…`, then connects. If that fails: a toast that stays, `<name> did not connect, so websites still open from <what it was>. <error>`, and nothing changes. On success `last` is set.
  2. `saved.exit = name`, saved, `homeRev++`, push.
  3. The pages of all own spaces are sent the new way ([8.9](#89-the-way-out)). If that fails: a toast that stays, `Websites do not open yet: Elsecove could not send them through <name>.` with the button `Use this Mac` → `exit('')`.
  4. Push. Toast `Websites in your own spaces now open from <name or this Mac>.` If a server was chosen and a website is open in an own space, it adds ` Reload open tabs to end running calls too.` with the button `Reload tabs` → `renew`.
- **Returns** a promise of nothing. **Called by** the exit menu and toasts.

#### `renew` (`main.mjs:446`)
- **Does**: reloads every page of an own space that is not localhost and is awake or shows an error. A phone in step with its tab is reloaded with it, not twice. **Called by** the toast of `exit`.

#### `exitMenu` (`main.mjs:447`)
- **Does**: opens the exit menu. **Called by** `ui/command.js:22`, the Spaces menu.

#### `setLook` (`main.mjs:448-449`)
- **Argument**: `{ name, hue?, tone?, icon?, title? }`. Each is used only if it is valid: `hue` any finite number; `tone` finite, kept between 0 and 1.6; `icon` 0 to 8 small letters; `title` only for an own space, trimmed, at most 40 characters, not empty. The name of the main space can be changed too: its label changes, its `name` stays.
- **Does**: stores them in `saved.spaces[name]`, tells the add-on, push. Written to disk by the push ([5.3](#53-when-it-is-written)).
- **Called by** `ui/side.js:122`, for every movement of a slider.

#### `spaceMenu` (`main.mjs:450-455`)
- **Argument**: name. **Does**: opens the space's menu. **Called by** `ui/side.js:89, 160`.

#### `extra` (`main.mjs:433`, `170-174`)
- **Argument**: nothing, or the id of one of the add-on's start buttons.
- **Does**: without an add-on nothing. In an own space: toast `<name> belongs to a server. Connect to one first.` Connects if needed. Starts the add-on's view, puts it in front (`front[space] = 'extra'`), runs the button, `homeRev++`, push, and focuses it 60 ms later. **Called by** `ui/side.js:156`, `ui/home.js:49`.

### 2.5 The command bar and the start page

#### `look` (`main.mjs:457-466`)
- **Argument**: what is typed. **Returns** at once:

```json
{ "first": { "search": true, "text": "cart", "url": "www.google.com/search?q=cart" },
  "engine": "Google",
  "tabs":  [ { "id": 1, "title": "acme/shop", "site": "github.com/acme/shop", "icon": "", "space": null } ],
  "apps":  [ { "port": 3000, "title": "shop" } ],
  "pages": [ { "url": "http://localhost:3000/cart", "title": "Cart", "site": "localhost:3000/cart", "icon": "" } ] }
```

- `first` is `null` for an empty text, and for one that cannot be opened. `text` is the trimmed text, `search` whether it would be searched for.
- `tabs`, at most 4: tabs with an address, without the current one. With words: every word must be in the title or the address, in **any** space. Without: the tabs of this space. `space` is `null` in this space, else the other space's label.
- `apps`, at most 4: likely apps that match and are not open in a listed tab. `title` is the folder, or the program's name.
- `pages`, at most 4: from up to 5 found in the history, without those that are already listed as a tab or are `first`.
- Every word must match, in any order, small and capital letters alike. **CHECKED** with a stand-in.
- **Called by** `ui/command.js:62`, for every key.

#### `guess` (`main.mjs:467`)
- **Argument**: what is typed. **Returns** a promise of at most 6 strings, or `[]`.
- Asks the search engine only if suggestions are on, the space is `up`, there are at least 2 characters, and `maySuggest` agrees (`address.mjs:26-27`): it would be a search, it holds nothing that looks like a key or a password, and no word looks private (an `@`, a port, a path, an IP address, a long code). It goes out through the space's own `web` profile, without cookies, and waits 2.5 s at most (`search.mjs:11-17`).
- **Called by** `ui/command.js:63`, 90 ms after the last key.

#### `startPage` (`main.mjs:469`)
- **Returns** at once:

```json
{ "recent": [ { "url": "https://github.com/acme/shop", "title": "acme/shop", "at": 1798348635698, "n": 1, "shown": "github.com/acme/shop", "icon": "" } ],
  "servers": [], "mine": { "name": "devbox", "…": "as in serverList" },
  "machine": { "beats": [ { "at": 1798348630000, "cpu": 0.12 } ], "now": { "cores": 4, "memory": { "total": 8340000000, "used": 3420000000 }, "net": { "in": 1200, "out": 800 } } } }
```

- `recent`: at most 6, latest first, one per title. `n` is how often you were there.
- `servers`: the list of `serverList` in an own space, `[]` on a server.
- `mine`: `null` in an own space. On a server its entry, or `null` when it has none.
- `machine.beats`: the last 5 minutes, one every 2 s on a server and every 3 s here. `cpu` is 0 to 1. `now` is `null` before the first reading; `memory` in it can be `null`. `net` is in bytes per second. All own spaces share the readings of one machine.
- **Called by** `ui/home.js:22`, whenever the start page is drawn.

### 2.6 The panel

| Action | Argument | What it does | Called by |
|---|---|---|---|
| `pane` (`main.mjs:354-359`) | `{ name: 'dev'\|'term'\|'net'\|'notes', stay?, fresh? }` | Asking for the pane that is open **closes** the panel, unless `stay`. Otherwise `open = true`, `pane = name`, saves, push. `term`: shows the terminal and starts a shell if this machine has none, or with `fresh` always. `dev`: opens the developer tools of the page and focuses them once they are ready, but not while a phone window has the focus | `ui/side.js:7`, `ui/dock.js:9` (`stay: true`), `ui/command.js:28-31`, a toast from `agent.mjs:119`, menus |
| `newShell` (`main.mjs:476`) | none | `pane({ name: 'term', stay: true, fresh: true })` | `ui/dock.js:10` |
| `dockShut` (`main.mjs:476`, `360`) | none | `open = false`, saves, **closes the developer tools of every page**, push, focuses the page. Shells keep running | `ui/dock.js:14` |
| `dock` (`main.mjs:476`) | none | Closes the panel, or opens it with the last pane | *no screen*, only menu ⌘J |
| `dockSide` (`main.mjs:476`) | none | `bottom` ↔ `right`, saves, push | `ui/dock.js:10` |
| `dockSize` (`main.mjs:477`) | number of pixels | Not finite: nothing. Kept between 140 and 4000, rounded, stored as `tall` at the bottom or `wide` at the right. Push, and saved within 1.2 s. The layout then limits what is shown ([6.2](#62-the-formulas)) | `ui/dock.js:20`, for every pointer move |
| `device` (`main.mjs:479`) | none | No address: toast `Open a page first, then see it on a phone or tablet.` Otherwise opens a phone window for the tab, or closes it | `ui/side.js:7`, menu ⇧⌘M |
| `aim` (`main.mjs:480`, `338`) | `'page'` or `'phone'` | Which of the two the developer tools look at. Push | `ui/dock.js:13` |

They all return nothing.

### 2.7 Select UI

`main.mjs:482`, `pick.mjs`. One step at a time, in the order they were asked for (`pick.mjs:34`). All return a promise. What the screens see is `state.pick` and the events `picked`, `traced` and `unpick`.

| Action | Argument | What it does | Called by |
|---|---|---|---|
| `pick` | ignored | Starts pointing in the current page (`pick.mjs:50-55`). While it is on, this **stops** it. No page, or one with an error: toast `Open a page first, then select something on it.` | `ui/side.js:7`, `ui/notes.js:35`, `ui/command.js:27` |
| `pickStop` | none | Takes back what was tried, ends it, focuses the page (`pick.mjs:56`) | `ui/pick.js:10, 52` |
| `pickMove` | `'up'`, `'down'` (anything else is up) | Takes back what was tried and goes to the element around it, or back in (`pick.mjs:75-80`) | `ui/pick.js:13` |
| `pickTry` | `{ set?: { <css property>: value or null }, words? }` | Tries it on the page. `null` puts back what was there. Only the properties and values of `TRY` (`pick.mjs:14-17`) count: sizes as `<number>px`, colours as `#rrggbb`, weight `100` to `900`, `text-align` left, center or right. `words` only where the text can be edited, at most 2000 characters | `ui/pick.js:18` |
| `pickSave` | the comment | Saves it with the changes and a picture, toast `Comment <n> saved`, and goes on pointing. Nothing written and nothing tried: **returns** `Write what should change first.` | `ui/pick.js:49` |
| `pickCancel` | none | While editing: takes back what was tried and goes on pointing. Otherwise stops | `ui/pick.js:16, 51, 54` |

### 2.8 Comments

| Action | Argument | What it does | Returns | Called by |
|---|---|---|---|---|
| `notes` (`main.mjs:483`) | none | | The comments, **latest first**, see below | `ui/notes.js:34` |
| `noteShow` (`main.mjs:484`) | id | Goes to the page of the comment, or opens it, waits up to 4 s, scrolls to the part and marks it for 2.6 s (`pick.mjs:110-122`). Not found: toast `That part is no longer on the page.` | a promise of nothing | `ui/notes.js:28` |
| `noteDone` (`main.mjs:484`) | `{ id, done }` | `done`, or open again. Push | nothing | `ui/notes.js:28` |
| `noteEdit` (`main.mjs:484`) | `{ id, text }` | Trimmed, at most 4000 characters, ignored when empty. The comment is **open** again. Push | nothing | `ui/notes.js:26` |
| `noteAnswer` (`main.mjs:484`) | `{ id, text }` | The same limits. Adds a reply by the person, and it is open again. Push | nothing | `ui/notes.js:25` |
| `noteDelete` (`main.mjs:485`) | id | Deletes it with its picture, **without asking**. Push | nothing | `ui/notes.js:28` |
| `notesClear` (`main.mjs:485`) | none | Deletes those that are done, without asking. Push | nothing | `ui/notes.js:37` |
| `notesDrop` (`main.mjs:486`) | none | Asks with a native dialog, then deletes all. Push | a promise of nothing | `ui/notes.js:37` |
| `copyPrompt` (`main.mjs:487`) | none | Copies the text below, toast `Copied. Paste it into your AI tool.` | nothing | `ui/notes.js:37` |

The text of `copyPrompt`: `Read my open comments in Elsecove with list_comments, then each one with get_comment. Make the changes in this project, check them in the browser, and mark each comment needs_check.`

One comment, as `notes` returns it. The first group is what is stored (`pick.mjs:104`, `notes.mjs:24`), the second is added for the screen:

| Field | Type | |
|---|---|---|
| `id` | number | counts up from 1 |
| `at` | time | |
| `status` | `open` `working` `check` `question` `done` | |
| `replies` | `[{ at, by: 'person'\|'tool', who?, text }]` | `who` only for a tool |
| `author` | `'person'` | |
| `comment` | string | can be `''` when only changes were tried |
| `changes` | `[{ what, from, to }]` | `what` is a CSS property, or `text` |
| `space`, `place` | string | the space's name, and its machine |
| `url`, `title` | string | the address without codes and logins |
| `port` | number or `null` | for localhost |
| `folder` | string | the project's folder, when the port's app is known |
| `element` | object | `tag id classes role name text selector html framework components[] source styles view inFrame inShadow size{width,height}`. `source` is `null` or `{ file, line, column, exact }` |
| `picture` | boolean | |
| `finished` | time | only once it has been marked; missing again when it is reopened |
| `state` | string | `open`, `being worked on`, `needs a check`, `waiting for an answer`, `done` (`notes.mjs:6`) |
| `label` | string | the space's label, or the machine when the space is gone |
| `local` | boolean | it is an own space |
| `shown` | string | the address as the address bar shows it |
| `made` | string | `file:line`, `file`, or `''` |
| `shot` | string | `data:image/jpeg;base64,…`, or `''` |

### 2.9 Connections and Custom cURL

#### `net` (`main.mjs:489-492`)
- **Argument**: `{ rev?, machine? }`. The screen asks for the two parts apart: `{ rev }` every second, `{ machine: true }` every 4 s, and only while the pane is visible (`ui/net.js:22-23`).
- **Returns** a promise of `{ rev, list, machine }`:
  - `rev`: the number of the list as it is now. It goes up with every change.
  - `list`: `null` when `machine` was asked for or `rev` is the current one. Otherwise all kept requests, oldest first, at most 400:

| Field | |
|---|---|
| `id`, `at`, `method`, `url` | `url` is cut at 4000 characters |
| `type` | Chromium's word as Electron spells it: `mainFrame` `subFrame` `stylesheet` `script` `image` `font` `object` `xhr` `ping` `cspReport` `media` `webSocket` `other`. The screen maps some of them and counts `xhr` as an API call (`ui/net.js:7, 28`) |
| `status` | `0` until there is an answer |
| `error` | without `net::`, or `''` |
| `why` | why the app or its proxy stopped it, or `''` |
| `ms` | `null` while it is waiting |
| `size` | from `content-length`, or `null` |
| `cached`, `mine` | `mine`: you sent it with Custom cURL |
| `got` | the response was kept and can be shown |
| `shown` | the short address, at most 300 characters |
| `tab` | the title of the page it came from, or `''` |

  - `machine`: **missing** unless it was asked for. `null` when the space is not `up`, or the list could not be read. Otherwise `{ ports: [{ port, name, open, service }], live: [{ way: 'in'|'out', port, peer, name, waiting, count, service }] }` (`core/traffic.mjs:52-67`). `open` means that other machines can reach the port. `peer` is `''` for the same machine.
- **Called by** `ui/net.js:22, 23`.

#### The others

| Action | Argument | What it does | Returns | Called by |
|---|---|---|---|---|
| `netClear` (`main.mjs:493`) | none | Empties the list of this space. No push | nothing | `ui/net.js:17` |
| `netOne` (`main.mjs:493`, `requests.mjs:39-42`) | id | | `null` when it is no longer kept, else `{ draft, sent, got }`. `sent` and `got` are the headers as `[[name, value]]` | `ui/net.js:53` |
| `curlDev` (`main.mjs:495`, `requests.mjs:44-51`) | none | Takes the request chosen in the developer tools' Network tab and opens it as a draft: event `curl`. Toasts when there is none (4 s at most) or it is not http | a promise of nothing | `ui/dock.js:11`, and the button in the Network tab |
| `curlNew` (`main.mjs:495`, `requests.mjs:53`) | none | A blank draft: `GET`, the origin of the first page that is awake in this space, or `''`, and the header `Accept: application/json`. Opens the pane, event `curl` | nothing | `ui/net.js:17`, menu |
| `curlSend` (`main.mjs:495`, `requests.mjs:62-88`) | `{ space, profile, method, url, headers, body }` | Stops one that is running, checks it (`core/curl.mjs:11-20`), and sends it the way that space's pages go, without the browser's cookies and without following a redirect | a promise of an **answer**, `{ failed: '<why>' }`, or `{ stopped: true }` | `ui/curl.js:107` |
| `curlStop` (`main.mjs:495`) | none | Stops it. The waiting `curlSend` gives `{ stopped: true }` | nothing | `ui/curl.js:106` |
| `curlSave` (`main.mjs:495`, `requests.mjs:90-96`) | an answer's id | Native save dialog. JSON is laid out. Toast `Saved <file>` with `Show`, `The response could not be saved there`, or `That response is no longer kept. Send the request again.` | a promise of nothing | `ui/curl.js:116` |
| `curlCopy` (`main.mjs:495`, `requests.mjs:97`) | a draft or a request | Makes a curl command (`core/curl.mjs:26-31`) and copies it. Toast `Copied with its cookies and logins. Share it with care.` if a header's name has cookie, auth, token, key or secret in it, else `Copied as cURL`. A bad request: a toast with why | the command, or nothing | `ui/net.js:50`, `ui/curl.js:42` |
| `curlCopyAnswer` (`main.mjs:495`, `requests.mjs:120`) | an answer's id | Copies the text, laid out if it is JSON. Toast `Response copied` | nothing | `ui/curl.js:116` |
| `curlCookies` (`main.mjs:495`, `requests.mjs:98`) | `{ space, profile, url }` | | a promise of `[[name, value]]`, `[]` when there are none | `ui/curl.js:57` |

A **draft** is `{ space, place, profile: 'dev'|'web', method, url, headers: [[name, value]], body, lost, reply }`. `lost` says why the payload is not there: `''`, `file`, `binary`, `large`, `old`. `reply` is an answer or `null`.

An **answer** (`requests.mjs:32-35`) is `{ id, status, word, ms, size, headers, type, to, text, cut, picture }`. `text` is `null` when it is not text and is cut at 2,000,000 characters, then `cut` is true. `to` is where a redirect points, or `''`. `picture` is a `data:` address for png, jpeg, gif and webp under 3 MB, or `''`. Only the last **6** answers are kept.

The screen also reads `r.skipped` (`ui/curl.js:118`). Nothing ever sends it.

### 2.10 Questions and AI tools

#### `notice` (`main.mjs:496-506`)
- **Argument**: `{ id, yes }`. Answers the question a **page** asked. It counts only if the current tab has a notice with exactly that `id`.
- **Does**: clears the notice. With `yes`, by kind:
  - `port`: allows the port on that server, **stored for good** in `saved.servers[name].allowed`, saved, and the page is reloaded.
  - `local`: opens the address with `mine`, in the same tab, or in a new one if the page wanted that.
  - `window`: opens it in a new tab with `mine`.
  - `files`: the page may save files until it goes somewhere else, and the ones that were held back are downloaded now, at most 20.
  - Push, except for `local` and `window`, where opening does it.
- **Returns** a promise of nothing, or of what `open` gives. **Called by** `ui/ui.js:49`.

| Action | Argument | What it does | Returns | Called by |
|---|---|---|---|---|
| `prompt` (`main.mjs:507`) | `{ id, yes }` | Answers the question of an AI tool. An unknown id does nothing | nothing | `ui/ui.js:49` |
| `answer` (`main.mjs:508`) | `{ id, answer }` | Answers a question of ssh. `null` cancels, anything else becomes a string | nothing | `ui/ui.js:85` |
| `setup` (`main.mjs:509`, `agent.mjs:166-171`) | `'claude'`, `'codex'`, `'json'` | | the text to paste, or `null` for another kind | `ui/connect.js:15` |
| `copySetup` (`main.mjs:509`) | the same | Copies it | the text, or `null`. The screen says *Copied* only for a truthy answer | `ui/connect.js:16` |
| `dropTool` (`main.mjs:509`) | a tool's id | Cuts its connection. The push comes from the closing | nothing | `ui/connect.js:22` |

`setup` writes, on one line: `claude mcp add --scope user elsecove -- env ELECTRON_RUN_AS_NODE=1 '<the app's program>' '<app folder>/bin/mcp.mjs'`. For Codex the start is `codex mcp add elsecove -- `. For `json` it is `{ "mcpServers": { "elsecove": { "command", "args": [script], "env" } } }` with an indent of 2. With another data folder than the usual one, `ELSECOVE_SOCK='<socket>'` goes along. **UNCLEAR for the port**: `ELECTRON_RUN_AS_NODE` and the path of `mcp.mjs` make no sense in Rust, so these texts have to change, though the screen does not care what they say.

---

## 3. The state

Sent on the channel `state`, always whole, never as a difference. Built in `main.mjs:371-378`. The screens keep the last one and compare it with the one before (`ui/ui.js:27`). They index into it without checking, so **every field below must be there every time**.

### 3.1 The top level

| Field | Type | Meaning |
|---|---|---|
| `mac` | boolean | Runs on macOS. Makes room for the window's own buttons |
| `full` | boolean | The window is in full screen (`isFullScreen()`), not a page that fills the window |
| `side` | boolean | The sidebar is open. `false` is the narrow strip |
| `width` | number | Width of the open sidebar, 210 to 420 |
| `dock` | object | The panel, below |
| `notes` | number | How many comments are not done yet (`notes.waiting`) |
| `notesRev` | number | Goes up when any comment changes. Starts at 1. The Comments pane asks for the list again when it differs (`ui/notes.js:34`) |
| `pick` | `''`, `'picking'`, `'editing'` | What Select UI is doing |
| `picks` | `'page'`, `'phone'` | Which page it is doing it in. `'page'` also when it is off |
| `space` | string | Name of the space you see. Always one of `spaces[].name` |
| `homeRev` | number | Goes up when the start page has to be asked for again (`ui/home.js`). Starts at 0 |
| `spaces` | array | Every space, in the order of the sidebar, below. Never empty |
| `tabs` | array | Every tab of **every** space, in list order, below |
| `active` | number or `null` | Id of the tab in front. `null` on a start page and in the add-on's view |
| `extra` | object or `null` | The add-on, below. `null` when none is installed |
| `favs` | array | `[{ url, title, icon }]`, at most 12. Shared by all spaces |
| `engine` | object | `{ id, name }` of the search engine |
| `tools` | array | `[{ id, name }]`, the AI tools connected now |
| `here` | object | The machine of the space you see, below |
| `exit` | object | `{ name, up }`: the server your own spaces leave through, `''` for this Mac, and whether it is connected. `up` is `false` for `''` |
| `ask` | object or `null` | The first question of ssh, below |
| `prompt` | object or `null` | The first question of an AI tool: `{ id, text, yes }`, `yes` being the text of the button |

That is 22. With the fields inside them, 125.

### 3.2 The parts

**`dock`**

| Field | Type | |
|---|---|---|
| `open` | boolean | The panel **is on screen**: `dockSize > 0`. It is `false` while a page fills the window, though `saved.dock.open` is `true` |
| `side` | `'bottom'`, `'right'` | |
| `pane` | `'dev'` `'term'` `'net'` `'notes'` | Also when it is closed |
| `size` | number | Height or width in px after the limits of the layout. `0` when not open |
| `live` | boolean | A native view fills it (developer tools or terminal), so the interface must leave a hole there |
| `on` | `'page'`, `'phone'` | What the developer tools look at |
| `phone` | string | Name of the device in the current tab's phone window, or `''` |

**`spaces[]`**

| Field | Type | |
|---|---|---|
| `name` | string | `This Mac`, `~<id>`, or the server's name. The key for every action |
| `label` | string | What is shown |
| `local` | boolean | On this computer. `false` for a name that no server could be made for |
| `main` | boolean | It is the first one, which cannot be deleted |
| `status` | string | `idle` `connecting` `up` `down` `failed`. An own space is always `up`. `down` means the connection was lost and it is trying again by itself |
| `hue` | number | 0 to 360. Default 240 for the main space, else one of `172, 240, 75, 140, 210, 55, 110, 265` by its place in the list of known servers (`server.mjs:19`) |
| `tone` | number | 0 to 1.6. Default 0.35 for the main space, else 1 |
| `icon` | string | Name of an icon, or `''` for the first letter |

**`tabs[]`** (`tab.mjs:184-188`), 23 fields

| Field | Type | |
|---|---|---|
| `id` | number | From 1, counted up for as long as the app runs. **Phone pages take numbers too**, so there are gaps |
| `space` | string | Name of its space |
| `kind` | `'fav'` `'pin'` `'today'` | |
| `fav` | string or `null` | Address of the favourite it belongs to |
| `asleep` | boolean | It has no page yet. Also true for an instant while a new tab waits for its server |
| `moved` | boolean | A pinned tab that is awake and no longer at its own address (`#` and `/` at the end are ignored) |
| `title` | string | The page's title, else the short address, else `New tab`. Never empty |
| `url` | string | The full address of the page you see. `''` for a new tab |
| `shown` | string | The short address (`pretty`): no `https://`, no user name, no `http://` for localhost, no lone `/` at the end |
| `site` | string | Host and port, without `www.` |
| `secure` | boolean | It starts with `https:` |
| `local` | boolean | It is localhost |
| `find` | object or `null` | `{ text, at?, of? }` while the find bar is open |
| `icon` | string | A `data:` address, or `''` |
| `loading` | boolean | |
| `going` | string | Site on its way while another page is still shown, else `''` |
| `error` | object or `null` | `{ url, text }`. The page is hidden, and the interface draws the text |
| `notice` | object or `null` | `{ id, kind, text, yes }`, a question about the page. `kind` is `port` `local` `window` `files` |
| `ai` | boolean | An AI tool is working in it, or did so in the last 4 s (`agent.mjs:143`) |
| `phone` | string | Name of the device in its phone window, or `''` |
| `tools` | `'page'`, `'phone'` | |
| `back`, `forward` | boolean | |

**`extra`**: what the add-on says about itself (`about`, handed on as it is), plus `on`: its view is in front. The screens use `name`, `keys` (an accelerator such as `CmdOrCtrl+E`), `hint`, `start` (`[{ id, name, picture }]`, may be missing) and `on`. No add-on is part of the source, so these come from the way `ui/side.js` and `ui/home.js:49` read them.

**`here`**

| Field | Type | |
|---|---|---|
| `name`, `label` | string | As in `spaces` |
| `place` | string | The machine: `This Mac` for every own space, else the server's name |
| `main`, `local` | boolean | |
| `status` | string | As in `spaces` |
| `error` | string | Why it is `failed`, else `''` |
| `apps` | array or `null` | What listens on a port. `null` until the first answer, and after a disconnect. `[]` means none |
| `appsError` | string | Why the list could not be read, else `''` |
| `health` | object or `null` | `null` until the first answer |
| `route` | object | `{ text, hint }`, where websites leave from |

`here.apps[]` (`core/apps.mjs:34`): `port` number; `pid` string or `null`; `name` program or `''`; `folder` name of the project's folder or `''`; `path` or `''`; `memory` bytes or `null`; `since` time or `null`; `likely` boolean, a web app rather than a service.

`here.health` (`core/health.mjs:12,20`): `load` 0 to 100; `cores` number; `room` `{ total, free }` in bytes, or `null`; `memory` 0 to 100, **always `null` on a Mac**; `disk` 0 to 100 or `null`; `up` seconds; `os` string.

`here.route` (`main.mjs:124-128`), names cut at 40 characters:

| When | `text` | `hint` |
|---|---|---|
| a server | `Through the server` | `Websites opened here see the address of the server.` |
| own space, no way out chosen | `From this Mac` | `Websites opened here see the address of this Mac.` |
| own space, way out up | `Through <name>` | `Websites opened here see the address of <name>.` |
| … connecting | `Connecting to <name>` | `Websites open here only through <name>.` |
| … down | `Reconnecting to <name>` | the same |
| … idle or failed | `Not connected to <name>` | the same |

**`ask`**

| Field | Type | |
|---|---|---|
| `id` | number | From the same counter as `prompt` and `notice` |
| `busy` | boolean | You were typing somewhere else within the last 3 s when it came up |
| `server` | string | The server being connected to |
| `prompt` | string | ssh's own words, at most 2000 characters |
| `confirm` | boolean | A yes or no question, such as a new host key |
| `notice` | boolean | Only a message, such as *touch your key* |

### 3.3 Two examples

**CHECKED**: both came out of the real `main.mjs`. Long pictures are cut with `…`.

**(a) A fresh start**, the first state, before anything was read from the machine:

```json
{
  "mac": true, "full": false, "side": true, "width": 248,
  "dock": { "open": false, "side": "bottom", "pane": "dev", "size": 0, "live": false, "on": "page", "phone": "" },
  "notes": 0, "notesRev": 1, "pick": "", "picks": "page",
  "space": "This Mac", "homeRev": 0,
  "spaces": [
    { "name": "This Mac", "label": "This Mac", "local": true, "main": true, "status": "up", "hue": 240, "tone": 0.35, "icon": "" }
  ],
  "tabs": [], "active": null, "extra": null,
  "favs": [
    { "url": "https://github.com/", "title": "GitHub", "icon": "data:image/svg+xml,%3Csvg%20xmlns%3D%22h…" },
    { "url": "https://developer.mozilla.org/", "title": "MDN", "icon": "data:image/svg+xml,%3Csvg%20xmlns%3D%22h…" },
    { "url": "https://stackoverflow.com/", "title": "Stack Overflow", "icon": "data:image/svg+xml,%3Csvg%20xmlns%3D%22h…" },
    { "url": "https://www.npmjs.com/", "title": "npm", "icon": "data:image/svg+xml,%3Csvg%20xmlns%3D%22h…" }
  ],
  "engine": { "id": "google", "name": "Google" },
  "tools": [],
  "here": {
    "name": "This Mac", "label": "This Mac", "place": "This Mac", "main": true, "local": true,
    "status": "up", "error": "", "apps": null, "appsError": "", "health": null,
    "route": { "text": "From this Mac", "hint": "Websites opened here see the address of this Mac." }
  },
  "exit": { "name": "", "up": false },
  "ask": null, "prompt": null
}
```

A moment later the first `refresh()` is back: `homeRev` is 1, `apps` is `[]` or a list, and `health` is, for example, `{ "load": 38, "cores": 8, "room": { "total": 245107195904, "free": 71738675200 }, "memory": null, "disk": 71, "up": 323885, "os": "macOS" }`. If servers were used before, they are in `spaces` with `"status": "idle"`.

**(b) A connected server with two tabs**, one open and one pinned that is asleep:

```json
{
  "mac": true, "full": false, "side": true, "width": 248,
  "dock": { "open": false, "side": "bottom", "pane": "dev", "size": 0, "live": false, "on": "page", "phone": "" },
  "notes": 0, "notesRev": 1, "pick": "", "picks": "page",
  "space": "devbox", "homeRev": 6,
  "spaces": [
    { "name": "This Mac", "label": "This Mac", "local": true, "main": true, "status": "up", "hue": 240, "tone": 0.35, "icon": "" },
    { "name": "devbox", "label": "devbox", "local": false, "main": false, "status": "up", "hue": 172, "tone": 1, "icon": "" }
  ],
  "tabs": [
    { "id": 2, "space": "devbox", "kind": "today", "fav": null, "asleep": false, "moved": false,
      "title": "Cart", "url": "http://localhost:3000/cart?step=2", "shown": "localhost:3000/cart?step=2", "site": "localhost:3000",
      "secure": false, "local": true, "find": null, "icon": "", "loading": false, "going": "", "error": null, "notice": null,
      "ai": false, "phone": "", "tools": "page", "back": true, "forward": false },
    { "id": 1, "space": "devbox", "kind": "pin", "fav": null, "asleep": true, "moved": false,
      "title": "acme/shop: The shop", "url": "https://github.com/acme/shop", "shown": "github.com/acme/shop", "site": "github.com",
      "secure": true, "local": false, "find": null, "icon": "data:image/png;base64,iVBORw0KGgo…", "loading": false, "going": "", "error": null, "notice": null,
      "ai": false, "phone": "", "tools": "page", "back": false, "forward": false }
  ],
  "active": 2, "extra": null,
  "favs": [ { "url": "https://github.com/", "title": "GitHub", "icon": "data:image/svg+xml,%3Csvg%20xmlns%3D%22h…" } ],
  "engine": { "id": "google", "name": "Google" },
  "tools": [],
  "here": {
    "name": "devbox", "label": "devbox", "place": "devbox", "main": false, "local": false,
    "status": "up", "error": "",
    "apps": [
      { "port": 3000, "pid": "4121", "name": "node", "folder": "shop", "path": "~/work/shop", "memory": 188743680, "since": 1798355100000, "likely": true },
      { "port": 5432, "pid": null, "name": "", "folder": "", "path": "", "memory": null, "since": null, "likely": false }
    ],
    "appsError": "",
    "health": { "load": 12, "cores": 4, "room": { "total": 84413050880, "free": 52311736320 }, "memory": 41, "disk": 38, "up": 1209600.52, "os": "Debian GNU/Linux 13 (trixie)" },
    "route": { "text": "Through the server", "hint": "Websites opened here see the address of the server." }
  },
  "exit": { "name": "", "up": false },
  "ask": null, "prompt": null
}
```

The server and its answers were stand-ins, and `homeRev` and the shortened `favs` depend on what happened before. The window's title was `Cart in devbox`.

### 3.4 When a push happens

`push()` (`main.mjs:364-383`) does not send at once:

1. If a push is queued already, or there is no window, it does nothing at all. Otherwise it queues one, and calls `watchMachine()` at once, which starts or stops reading the machine of the start page.
2. If the last one was sent **30 ms** ago or more, it is sent on the next turn (`setImmediate`). Otherwise a timer waits for the rest of the 30 ms. So at most about 33 a second, and the state is always built **when it is sent**, not when it was asked for. Many changes in one go become one state.
3. When it fires, in this order: Select UI checks that its page is still there (`picker.follow`); the layout is done, gliding if the sidebar was just folded; the requests of the Connections pane are watched only while it is visible; the phones are drawn; the state is sent; the window's title is set; and `saveSoon(false)` may start the timer that writes `state.json`.

The layout therefore always comes before the state that describes it, in the same turn. `raise`, `width`, the window's `resize` and the AI tools also do a layout **without** waiting for a push.

The window's title: `<tab title> in <label>`, or `<add-on> of <label>`, or `<label>` on a start page.

**What pushes**: nearly every action, as said in section 2, and

| Cause | Where |
|---|---|
| Anything a page does: starts, finishes, title, address, icon, result of find, error, full screen, a question | `tab.mjs:47-71`, `main.mjs:197` |
| A page opened a window | `main.mjs:213` |
| A space changed: status, apps or health. `homeRev` goes up as well | `main.mjs:83` |
| ssh asks something, or a question ends | `main.mjs:188-193` |
| An AI tool asks, comes, goes, or works in a page, and 30.1 s after it last did | `main.mjs:315-319`, `agent.mjs` |
| A shell started or ended | `terminal.mjs` |
| A phone opened, closed, changed, got the focus, or moved to another screen | `phone.mjs`, `device.mjs` |
| The window got the focus, went in or out of full screen, or was resized so that the panel's size changed | `main.mjs:550` |

**What does not push**: `raise`, `reveal`, `netClear`, `curlSend`, `curlStop`, a readout of the machine (that is the event `pulse`), a request in the Connections list (the screen asks), and *Suggest as I type*.

---

## 4. Every event

Sent on the channel `event` as `(name, data)`, at once, with no limit and no queue (`tell`, `main.mjs:50`). Nothing is sent when there is no window. The interface answers them in `ui/ui.js:28-35` and ignores any other name.

| Event | Data | Sent when | What the screen does |
|---|---|---|---|
| `toast` | `{ text, action, stay }` | See 4.1 | Shows it in the sidebar, or at the top right when the sidebar is folded |
| `servers` | none | ⌘K, or *Add a server…* in the exit menu (`main.mjs:129, 530`) | Opens the Servers window |
| `tools` | none | *AI tools…* in the menu (`main.mjs:528`) | Opens the AI tools window |
| `command` | `{ fresh: boolean, text: string }` | ⌘T sends `{ true, '' }`, ⌘L sends `{ false, <address of the tab or ''> }` (`main.mjs:514`) | Opens the command bar, or **closes it if it is open** |
| `look` | the space's name | *New space*, and *Change … colour and icon* (`main.mjs:162, 452`) | Closes the windows and the command bar, opens the card for that space. Nothing if the space is not in the last state |
| `pulse` | `{ beats, now }`: `beats` holds only the **latest** `{ at, cpu }`; `now` as in `startPage` | At each reading of the machine you look at: every 2 s on a server, 3 s here (`main.mjs:84`) | Adds it to the line on the start page |
| `focusFind` | none | After `findOpen` (`main.mjs:473`) | Focuses the find field 30 ms later and selects its text |
| `picked` | see below | You pointed at a part of a page and clicked (`pick.mjs:71`) | Opens the card to write a comment |
| `traced` | `{ tag, name, components, source }` | The source of that part was found, a moment later (`pick.mjs:70`) | Fills in where it comes from |
| `unpick` | none | Select UI ended, or went back to pointing (`pick.mjs:48, 56`) | Closes the card |
| `curl` | a draft (section 2.9) | *New cURL request*, or a request taken from the developer tools (`requests.mjs:52`) | Opens the Custom cURL form with it |

`picked` (`pick.mjs:71`, values read by `element.js:45-61`):

| Field | Type | |
|---|---|---|
| `tag` | string | Name of the element, such as `button` |
| `name` | string | What it is called: its label, at most 120 characters, or `''` |
| `components` | `[string]` | Names of the components it is part of, at most 6, innermost first |
| `source` | string | `file:line`, `file`, or `''` when it is not known. It may be corrected by `traced` |
| `words` | string | Its text, when `plain`, else `''`. At most 2000 characters |
| `plain` | boolean | It holds text and nothing else, so the text can be tried out |
| `flex` | boolean | It is a flex or grid box, so it has a gap |
| `sides` | object | Numbers in px for `padding-top` `padding-right` `padding-bottom` `padding-left` `margin-top` `margin-bottom` `border-top-left-radius` `border-top-right-radius` `border-bottom-left-radius` `border-bottom-right-radius` `row-gap` `column-gap` `font-size`. Always all 13 |
| `styles` | object | What the browser computed for `color` `background-color` `font-size` `font-weight` `font-family` `line-height` `letter-spacing` `text-align` `padding` `margin` `gap` `display` `flex-direction` `align-items` `justify-content` `width` `height` `border` `border-radius` `box-shadow` `opacity`. Left out when it is empty, `none` or `normal` |
| `up`, `down` | boolean | There is an element around it, or you came from one inside it |
| `at` | object | `{ x, y, width, height }` **in the window**, not in the page. For a phone it is where the phone's body is, seen from the app's window |

Before it, the interface is raised with `'over'`. A picture of the part has been taken by then.

**Order.** An event is not held back for the state. `command` comes at once, though the state may be up to 30 ms late, so the bar opens with the old one. `look` and `curl` are sent with `setImmediate` after a push, so that the state normally comes first; [section 10](#10-unclear-points-and-oddities), point 1, says when it does not.

### 4.1 Toasts

`text` is a string. `action` is missing, `null`, or `{ label, act, data? }`: a button that calls `act(act, data)`. `stay` is missing or `true`.

How they behave is the screen's work (`ui/side.js:135-146`): 2.2 s, or 6 s with a button. One with `stay` remains until it is answered or closed. A short one in between hides it only for as long as it lasts. A kept one also goes by itself when it is no longer true: one whose button is `space` when you went there or that server is neither up nor down; one whose button is `exit` when the way out is up, or is this Mac again. One without a button has to be closed.

| Text | Button | Stays | Where |
|---|---|---|---|
| `Downloaded <file>` | `Show` → `reveal`, path | | `main.mjs:86` |
| `<file> did not download` | | | `main.mjs:86` |
| `<server> is not connected, so websites do not open in your own spaces.` | `Use this Mac` → `exit`, `''` | yes | `main.mjs:114` |
| `<add-on> belongs to a server. Connect to one first.` | | | `main.mjs:171` |
| `Link copied` | | | `main.mjs:220, 326, 424, 428, 432` |
| `No closed tabs to reopen` | | | `main.mjs:406` |
| `1 tab closed`, `<n> tabs closed` | `Undo` → `reopen` | | `main.mjs:413` |
| `Tab pinned`, `Tab unpinned` | | | `main.mjs:423` |
| `Connecting to <server>…` | | | `main.mjs:440` |
| `<server> did not connect, so websites still open from <server or this Mac>. <error>` | | yes | `main.mjs:440` |
| `Websites do not open yet: Elsecove could not send them through <server>.` | `Use this Mac` → `exit`, `''` | yes | `main.mjs:442` |
| `Websites in your own spaces now open from <server or this Mac>.` | | | `main.mjs:444` |
| … ` Reload open tabs to end running calls too.` | `Reload tabs` → `renew` | | `main.mjs:444` |
| `History cleared` | | | `main.mjs:453` |
| `Open a page first, then see it on a phone or tablet.` | | | `main.mjs:479` |
| `Copied. Paste it into your AI tool.` | | | `main.mjs:487` |
| `Open a phone window first.` | | | `main.mjs:519` |
| `The page did not respond.` | | | `pick.mjs:12` |
| `The page did not answer.` | | | `pick.mjs:36` |
| `Open a page first, then select something on it.` | | | `pick.mjs:51` |
| `That part of the page cannot be selected.` | | | `pick.mjs:64` |
| `Comment <n> saved` | | | `pick.mjs:105` |
| `That part is no longer on the page.` | | | `pick.mjs:119, 121` |
| `<tool> has a question about comment <n>`, `Comment <n> is ready to check` | `Show` → `pane`, `{ name: 'notes', stay: true }` | | `agent.mjs:119` |
| `Click a request in the Network tab first` | | | `requests.mjs:46` |
| `Only http and https requests can be sent again` | | | `requests.mjs:47` |
| `That response is no longer kept. Send the request again.` | | | `requests.mjs:91` |
| `Saved <file>` | `Show` → `reveal`, path | | `requests.mjs:95` |
| `The response could not be saved there` | | | `requests.mjs:95` |
| `Copied with its cookies and logins. Share it with care.`, `Copied as cURL` | | | `requests.mjs:97` |
| `Response copied` | | | `requests.mjs:120` |
| `The phone stopped working, so its window was closed.` | | | `device.mjs:43` |
| `The picture could not be taken.` | | | `device.mjs:140` |
| `Picture saved in Downloads` | `Show` → `reveal`, path | | `device.mjs:143` |
| `12 shells are open already. Close one first.` | | | `terminal.mjs:51` |
| `The terminal could not start (<why>).` | | | `terminal.mjs:54` |

`ui/servers.js:20` makes one itself: `Connected to <server>`, or `Connected to <server>. You are still on <label>.` with `Open` → `space`, which stays.

---

## 5. The saved files

All in the user's data folder: Electron's `userData`, or `ELSECOVE_DATA` when it is set.

### 5.1 `state.json`

JSON with an indent of **one** space, file mode `0600`. It is written to `state.json.new` and then renamed over the old one (`main.mjs:40`). If it is missing or cannot be read, everything starts from the defaults, silently.

| Field | Default | Meaning and limits |
|---|---|---|
| `servers` | `{}` | `{ <name>: { last?: time, allowed?: [port] } }`. `allowed`: ports on that server's localhost that you allowed in a notice |
| `spaces` | `{}` | One entry per name in `order`, below |
| `exit` | `''` | The server your own spaces leave through |
| `engine` | `'google'` | `google` `duckduckgo` `bing` `brave`. An unknown one acts as Google |
| `suggest` | `true` | Suggestions while you type |
| `side` | `true` | The sidebar is open |
| `width` | `248` | 210 to 420. Not checked when it is read |
| `dock` | `{ open: false, side: 'bottom', tall: 330, wide: 480, pane: 'dev' }` | Missing members are filled in. `tall` and `wide` are 140 to 4000 |
| `order` | `['This Mac', …servers, latest first]` | Names of the spaces, in order |
| `favs` | GitHub, MDN, Stack Overflow, npm | `[{ url, title, icon }]`, at most 12. An empty list stays empty |
| `bounds` | missing | `{ x, y, width, height }`, only after the window was closed once |
| `device` | `{ model: 'iphone-18-pro', browsers: {}, metals: {}, zoom: 'fit', keys: true, action: 'silent' }` | The phone window: the last device, the browser and colour chosen for each, its size (`fit`, `real` or a number), the keyboard, the action button. `at` `{ x, y }` once it was moved (`device.mjs:26`, `phone.mjs:41`) |

Defaults come from `main.mjs:42-44`. `??=` is used, so a stored `null` counts as missing.

An entry of `spaces`:

| Field | |
|---|---|
| `local` | `true` for an own space other than the first. Without it a name with `~` is not opened |
| `title` | Name of an own space, also of the first one |
| `hue`, `tone`, `icon` | Only what was chosen |
| `pins` | The pinned tabs: `[{ ok?, url, title, icon }]`. `url` and `title` are those it was **pinned** with, not where it is now |
| `tabs` | Today's tabs, at most 60, the same fields with the page it is on |
| `extra` | Belongs to an add-on |

`ok: true` marks a localhost address whose port was allowed, and is left out otherwise. Only tabs with an address are kept. **A tab that was opened from a favourite is not kept at all.** Whether a page may be opened again is checked when it is read: only `http:` and `https:` (`main.mjs:544`).

The icon of a favourite is replaced by the one of an open tab of the same site (`main.mjs:387`).

An old field `ai` could hold keys. If it is there, it is removed and the file is written **at once**, at the start (`main.mjs:41`).

### 5.2 A sample

**CHECKED**: the shape and the order of the fields are from a file the app wrote. Icons are cut.

```json
{
 "servers": { "devbox": { "last": 1798362000000, "allowed": [8080] } },
 "spaces": {
  "This Mac": { "pins": [], "tabs": [] },
  "devbox": {
   "pins": [ { "url": "https://github.com/acme/shop", "title": "acme/shop: The shop", "icon": "data:image/png;base64,iVBORw0KGgo…" } ],
   "tabs": [ { "ok": true, "url": "http://localhost:3000/cart?step=2", "title": "Cart", "icon": "" } ]
  }
 },
 "exit": "", "engine": "google", "suggest": true, "side": true, "width": 248,
 "dock": { "open": false, "side": "bottom", "tall": 330, "wide": 480, "pane": "dev" },
 "order": [ "This Mac", "devbox" ],
 "favs": [ { "url": "https://github.com/", "title": "GitHub", "icon": "data:image/svg+xml,%3Csvg…" } ],
 "device": { "model": "iphone-18-pro", "browsers": {}, "metals": {}, "zoom": "fit", "keys": true, "action": "silent" }
}
```

### 5.3 When it is written

- **At once** (`save()`): a server connected (by `connect`, `join`, `open`, or as the way out); a new space; `forget`; the panel opened, closed or changed sides; the way out chosen; `side`; the search engine and *Suggest as I type*; a port allowed; a change of the phone by you, or its window moved; the window closed.
- **Within 1.2 s after a push** (`saveSoon`, `main.mjs:363`): only if the tabs, favourites, looks or the order changed since the last look (`remember()` compares the JSON of `[spaces, favs, order]`), or the panel's size changed. The timer is **not** started again by later pushes, so a page that changes its title all the time cannot hold it off.
- **Never by itself**: `width`. It is written along with the next thing that is.
- `save()` alone does not collect the open tabs. `remember()` does, and it runs only in `saveSoon` and when the window closes.

### 5.4 The other files

| File | What |
|---|---|
| `history.json` | `{ spaces: { <name>: { <url>: { n, at, title? } } }, icons: { <host>: <data address> } }`, mode 0600, by way of `.new`. When a space has more than 1500 addresses the 100 oldest go. At most 200 icons. Addresses over 2000 characters are not kept, titles are cut at 200. Parameters that start with `__cf_chl_` are taken out, and the title `Just a moment…` is not kept. Written 5 s after a change, at once when it is cleared, at the close and at the end (`history.mjs`) |
| `comments/comments.json`, `comments/<id>.jpg` | `{ next, list }` and the pictures. At most 500 comments. Those that are done go after 30 days. At most 40 replies each (`notes.mjs`) |
| `ai.sock` | The socket for AI tools (`main.mjs:554`) |

Pages keep their logins in partitions: `persist:this-computer-dev` and `persist:this-computer-web` for all own spaces together, `persist:<name>-dev` and `persist:<name>-web` for a server, where the name is encoded with `encodeURIComponent` and each `%` becomes `_` (`server.mjs:23`).

---

## 6. Layout

All of it is in `layout()` (`main.mjs:276-313`). **The same sums are made a second time in the interface**, from the state, to draw the frame, the bars and the holes (`ui/ui.js:52-64`, `ui/style.css`). The two must agree to the pixel, or a gap of the wrong colour shows, or a click lands in the wrong view.

Everything is in CSS pixels, counted from the top left of the window's content.

### 6.1 The numbers

| Name | Value | What | Where |
|---|---|---|---|
| `GAP` | 8 | Space around the page, and between the page and a panel at the right | `main.mjs:28`, `ui/ui.js:13`, `ui/style.css` |
| `BAR` | 44 | Height of the question, find and Select UI bar | the same |
| `STRIP` | 56 | Width of the folded sidebar | the same |
| `TOP` | 48 | Height of the bar on top when the sidebar is folded | the same |
| `HEAD` | 40 | Row of buttons on top of the panel | the same |
| Corners | 10 | Of the page and of the native view in the panel. 0 for a page that fills the window | `main.mjs:287, 300, 306` |
| Glide | 260 ms | When the sidebar is folded or opened. Native: `ease-out`. CSS: `cubic-bezier(0.5, 1, 0.89, 1)`. The class `gliding` goes after 320 ms | `main.mjs:300, 306`, `ui/ui.js:39`, `ui/style.css:4` |

The window (`main.mjs:546`): 1320 x 860, at least 760 x 500, then the saved `bounds` over it. Title bar `hiddenInset`, the three window buttons at 18, 18, material `fullscreen-ui`, background `#00000000`.

### 6.2 The formulas

`w`, `h` are the content size. `t` is the current tab, `top` the add-on's view if it is in front.

```text
wide  = no AI question is waiting  and  ( (t fills the window and t has no notice)  or  (top fills the window) )
bar   = 52 (BAR + GAP) if an AI question, a notice of t, find in t, or Select UI is showing, else 0

x     = sidebar open ? width : 56
y     = (sidebar open ? 8 : 48) + bar
roomW = w - x - 8
roomH = h - y - 8

panel = saved.dock.open and not wide
size  = no panel        → 0
        at the bottom   → max(140, min(tall, roomH - 120))
        at the right    → max(200, min(wide, roomW - 240))

page  = wide            → 0, 0, w, h                      corners 0
        otherwise       → x, y,
                          max(50, roomW - (right ? size + 8 : 0)),
                          max(50, roomH - (bottom ? size : 0))      corners 10

inner = at the bottom   → x,            h - 8 - size + 40,  roomW,  size - 40
        at the right    → w - 8 - size, y + 40,             size,   roomH - 40
                                                              corners 10
```

(`wide` in `min(wide, …)` is `saved.dock.wide`, the stored width of the panel.)

- `inner` is the native view in the panel: the developer tools of the page they look at, once they are live and the page has no error; or the terminal. For `net` and `notes` there is none, and the interface draws there itself. `state.dock.live` is "there is an `inner`".
- There is **no gap** between the page and a panel at the bottom. The panel's row of 40 px sits in between.
- In a small window the lower limits win, so the panel can cover more than its share. With the smallest window (760 x 500) it still fits.
- The interface always gets the whole window: 0, 0, w, h.

### 6.3 Worked examples

**CHECKED** at 1320 x 860 with a sidebar of 248:

| Case | Page | Native view in the panel |
|---|---|---|
| Sidebar open | 248, 8, 1064 x 844 | |
| Sidebar folded | 56, 48, 1256 x 804 | |
| Open, with a bar | 248, 60, 1064 x 792 | |
| Open, panel at the bottom, 330 | 248, 8, 1064 x 514 | 248, 562, 1064 x 290 |
| Open, panel at the right, 480 | 248, 8, 576 x 844 | 832, 48, 480 x 804 |
| The same with a bar | 248, 60, 576 x 792 | 832, 100, 480 x 752 |
| Panel at the right, pulled as wide as it goes | 248, 8, 232 x 844 | size 824 |
| A page that fills the window | 0, 0, 1320 x 860, corners 0 | |

### 6.4 The order of the views

From the back to the front (`main.mjs:308-310`):

| When | Order |
|---|---|
| Usually | interface, panel view, page |
| `raised` is set, or ssh asks something | panel view, page, **interface** |
| A start page and no panel view | interface |

Views are only put in again when their order differs from the wanted one. Doing it every time would make them flicker and lose the focus. The notice of a page that fills the window goes above all of them (`full.mjs:17`).

**The interface lies under the page most of the time.** So whatever the interface draws within the page's rectangle cannot be seen or clicked unless it is raised. That is why the command bar, the Servers and AI tools windows, the look card beside the folded sidebar and the Select UI card all call `raise` or are raised by the main side, and give it back when they close. When it is raised, its `#page` is transparent and lets nothing through to the page below: a click there reaches the interface.

### 6.5 Which views are there

- A tab's view is put into the window the first time it is shown, and then only hidden and shown (`setVisible`). Only the current tab without an error is visible. A page with an error is hidden, and the interface draws the error in its place.
- The page's size is only set when it changed (`v.at`). It glides only if it was visible before.
- Developer tools are opened from inside the layout, when the panel shows `dev` and the page has an address and no error (`main.mjs:284`). They are closed when the panel closes, not when you go to another pane: then their view is hidden.
- The terminal has one view for all shells and all machines.
- `v.rest(…)`: a page nobody sees is slowed down. The page in front stays awake while an AI tool works, even if the window is covered.
- Where a page is not wide, and on a Mac, the three window buttons are shown. With a page that fills the window they are hidden (`main.mjs:312`).

### 6.6 What the interface does with the same numbers

On every state (`ui/ui.js:52-55`) it sets on the root element:

| CSS variable | Value |
|---|---|
| `--w` | `width` in px |
| `--bar` | `52px` when there is a question, find or `pick`, else `0px` |
| `--dock` | `dock.size` in px |
| `--below` | `dock.size` if open at the bottom, else `0px` |
| `--beside` | `dock.size + 8` if open at the right, else `0px` |
| `--hue`, `--tone` | from the space you see |

and these classes on `body`:

| Class | When | Effect |
|---|---|---|
| `mac`, `full` | the fields of that name | Room of 76 px (84 when folded) for the window buttons, only with `mac` and without `full` |
| `strip` | `side` is false | Folded sidebar |
| `loading-page` | the tab is loading | |
| `driven` | the tab's `ai` | A coloured line around the page |
| `live` | there is a tab and it has no error | `#page` becomes transparent and takes no clicks |
| `paned` | `dock.live` | The same for the panel |
| `gliding` | 320 ms after `side` changed | |
| `commanding` | the command bar is open | Nothing drags the window |

`hole()` (`ui/ui.js:58-64`) cuts a hole with corners of 10 px for the page, and one for the panel's native view if `live`, out of `#tint`. It runs on every state and at `resize`, using the **last state's** `width`, `side` and `dock.size`. While the window is being resized the state may be older than the layout for a moment.

**The question of transparency**: when the interface is raised it is see-through where the page is. A web view engine that cannot draw with a transparent background over other native views cannot do this layout.

**The folded sidebar** (`ui/style.css:134-157`): the row of buttons goes to the top as a bar of 48 px. The address is in the middle at `top: 8px`, 32 px high, as wide as `min(560px, 100vw - 552px)`. The developer buttons are 80 px from the right, *Servers* 40, *AI tools* 8. Below 940 px of width the short text of the way out is left out, below 640 px of height the running apps are. The look card opens at 64 px from the left, 248 px wide.

### 6.7 A page that fills the window

When a page asks for full screen (a video, a game), the **page** fills the window, not the window the screen (`tab.mjs:48`). For 5 s a small view says so (`full.mjs`):

- 460 x 40, or the window's width less 32 if that is smaller. In the middle, 16 px from the top, corners of 12.
- `<site> fills the window. Press Esc to leave`. Of a site longer than 40 characters the last 39 are shown after `…`. Without a site: `This page fills the window. Press Esc to leave`.
- Shown again when another page fills the window. Not for an add-on.
- An AI question, or a notice in that tab, ends the full view for as long as it is there, so that it can be read.

### 6.8 Phone windows

Not part of this window. Each is a see-through window of its own that holds one view (`phone.mjs:38-44`). While the app is in front, the phone of the current tab floats above it. Otherwise it is an ordinary window. Its numbers are in `phone.mjs:7`: the bar 44, the gap below it 10, room for the shadow 34, distance to the edge of the screen 12, bar at least 392 wide.

---

## 7. Menus, dialogs and keys

Shortcuts are written as on a Mac. `CmdOrCtrl` in the code is ⌘ there and Ctrl elsewhere. The texts the screens show themselves always use the Mac's signs.

### 7.1 The menu bar

`menu()` (`main.mjs:517-535`), built once at the start. **CHECKED**: the texts and the keys. "Front" is `inFront()`: the page in the focused phone window, or else the current tab.

On a Mac the first menu is the app's own, made by the system (`role: 'appMenu'`): About, Services, Hide, Hide Others, Show All, Quit. Elsewhere it is missing, and with it the only *Quit* in the menus.

| Menu | Item | Key | Does |
|---|---|---|---|
| **File** | New tab | ⌘T | The command bar, for a new tab |
| | New space | ⌘N | `newSpace` |
| | Open address | ⌘L | The command bar with the tab's address |
| | Reopen closed tab | ⇧⌘T | `reopen` |
| | — | | |
| | Copy link | ⇧⌘C | `copyLink` |
| | Pin or unpin tab | ⌘D | `pin` |
| | — | | |
| | Close | ⌘W | Closes the phone window if that is in front, else the tab. On a start page nothing: **it never closes the window** |
| **Edit** | Undo, Redo, —, Cut, Copy, Paste, Select All, — | the system's | roles |
| | Find in page | ⌘F | `findOpen` |
| **View** | Collapse or expand sidebar | ⌘S | `side` |
| | *(name of the add-on)* | *(its own)* | Only with an add-on. Opens it, or goes to the start page if it is in front |
| | — | | |
| | Reload | ⌘R | The page and the phone in step with it. On a start page it looks again |
| | Reload without cache | ⇧⌘R | Only the front page |
| | — | | |
| | Zoom in | ⌘= | Zoom level + 0.5. In a phone window the phone gets bigger instead |
| | Zoom out | ⌘- | − 0.5 |
| | Actual size | ⌘0 | 0 |
| | — | | |
| | Toggle Full Screen | the system's | role `togglefullscreen` |
| **Develop** | Developer tools | ⌥⌘I | Looks at the front page. Closes the panel if it was open on the same page |
| | Terminal | ⌃` | `pane` `term` |
| | Connections | | `pane` `net` |
| | Comments | | `pane` `notes` |
| | — | | |
| | New cURL request | | `curlNew` |
| | Select UI | ⌥⌘C | Starts it in the front page, or stops it |
| | — | | |
| | Show or hide the panel | ⌘J | `dock` |
| | — | | |
| | AI tools… | | Event `tools` |
| **Phone** | Phone window | ⇧⌘M | Closes the focused one, else `device` |
| | Rotate | ⌥⌘R | The focused phone, else that of the current tab |
| | Home, Lock or wake, Volume up, Volume down | | Presses that button. None open: toast `Open a phone window first.` |
| | — | | |
| | More… | | The phone's menu. None open: opens one |
| **Spaces** | Next space | ⌥⌘→ | Goes round |
| | Previous space | ⌥⌘← | |
| | Start page | ⇧⌘H | `home` |
| | — | | |
| | Connect to a server… | ⌘K | Event `servers` |
| | Open websites from… | | `exitMenu` |
| | *Space 1* to *Space 9* | ⌃1 to ⌃9 | **Hidden**, the keys still work |
| **History** | Back | ⌘[ | |
| | Forward | ⌘] | |
| **Window** | Minimize, Zoom, — | the system's | roles |
| | Next tab | ⌃Tab | Goes round, see below |
| | Previous tab | ⌃⇧Tab | |
| | *Tab 1* to *Tab 9* | ⌘1 to ⌘9 | **Hidden**. 9 is the last tab. Favourites do not count |

Counted: 28 named items with a key of their own, and 18 on the hidden items, so 46. An add-on brings one more. The keys of the roles come from the system.

- *Next tab* and *Previous tab* go through the tabs of the space in the order favourites, pinned, today. Of the favourites and pinned ones only those that are awake, of today's all (`main.mjs:515`).
- The menu is never rebuilt. No item is greyed out or ticked, and an item that cannot do anything does nothing.
- The keys work while a page has the focus. The exceptions are in [7.6](#76-who-gets-a-key).

### 7.2 Context menus

All are native menus at the mouse. "—" is a line. An item in *italics* is there only under the condition given.

**1. A page** (`main.mjs:218-225`):
- *On a link that starts with http*: `Open link in new tab`, `Copy link`, —
- *In a field*: Cut, Copy, Paste (roles), —
- *Otherwise with text selected*: Copy (role), `Search <engine> for “<first 30 characters>”`, —
- `Back` (grey when there is nowhere to go), `Reload`, —, `Inspect`

`Open link in new tab` keeps the page's profile and asks first if the link is closer to home than the page (`follow`, `main.mjs:228`).

**2. A tab** (`main.mjs:427-429`): `Pin tab` or `Unpin tab`; *not for a favourite* `Add to favourites`; —; `Copy link`; `Duplicate`; —; `Close tab`, or `Remove` for a pinned one that is asleep.

**3. A favourite** (`main.mjs:432`): `Copy link`; `Remove from favourites`. Tabs that belong to it become tabs of today.

**4. A space** (`main.mjs:450-455`):
- `Change name, colour and icon`, or for a server `Change colour and icon`
- `Search with` ▸ one of `Google`, `DuckDuckGo`, `Bing`, `Brave Search`; —; tick `Suggest as I type`
- *Own space*: `Open websites from` ▸ menu 5
- —
- `Clear history in <label>`
- *Server*: —, `Connect` when it is idle or failed, else `Disconnect`
- *Own space that is not the first*: —, `Delete this space…`
- *Server*: `Remove this space…`

**5. Where websites leave from** (`main.mjs:129`): one of `This Mac` and every server known. Without any server: `This Mac`, —, `Add a server…` (event `servers`).

**6. A phone** (`main.mjs:340-350`):
- `Browser` ▸ one of `Safari`, `Chrome`, `Brave`; those the device does not have are grey
- `Size` ▸ one of `Fit the screen`, `Real size`, `50%`, `75%`, `100%`, `125%`
- ticks `Dark mode`, `On-screen keyboard`, `In step with the tab`
- —, `Home`, `Lock or wake`, `Volume up`, `Volume down`
- *If the device has it*: `Action button: <what it does>` (in small letters), `Ring or silent`, `Camera`
- `Rotate` (shows ⌥⌘R), *for a foldable* `Fold` or `Unfold`
- —, `Save a picture`, `Select UI on the phone`, `Developer tools for the phone`
- —, `Close the phone`

**7. The phone's camera button** (`device.mjs:162`): `Device and page`; `Page only, full resolution`; `Whole page, top to bottom`.

**8. The phone's action button** (`device.mjs:168`), one of: `Hold for silent mode`, `Hold for dark mode`, `Hold for save a picture`, `Hold for rotate`, `Hold for reload`.

Nothing appears on a right click elsewhere in the interface: the screens only call `tabMenu`, `favMenu` and `spaceMenu`, and there is no menu for fields in the interface itself.

### 7.3 Windows and cards inside the interface

These are HTML and come along unchanged. What the new side has to do is what they call.

| What | Opens by | Calls |
|---|---|---|
| Command bar `#command` | ⌘T, ⌘L, a click on the address, typing on the start page | `raise`, `look`, `guess`, `go`, `selectTab`, `openPort` and the commands |
| Servers `#servers` | ⌘K, the button, the start page | `raise`, `serverList`, `join`, `disconnect`, `space` |
| AI tools `#tools` | the menu, the button, the start page, the Comments pane | `raise`, `setup`, `copySetup`, `dropTool` |
| Login `#ask` | `state.ask` | `answer` |
| Look card `#look` | event `look`, a click on the space's name | `setLook`, `forget`, and `raise('over')` with a folded sidebar |
| Select UI card `#pickcard` | event `picked` | `pickTry`, `pickMove`, `pickSave`, `pickCancel` |
| Question bar `#notice` | `state.prompt`, or the tab's `notice` | `prompt`, `notice` |
| Find bar `#find` | the tab's `find` | `find`, `findDone` |
| Select UI bar `#pickbar` | `state.pick` | `pickStop` |

Only one of the last three shows at a time: an AI question before a page's notice, before find, before Select UI (`ui/ui.js:46-47`).

The commands of the command bar, with the text and the key they show (`ui/command.js:16-35`): `Collapse the sidebar` or `Expand the sidebar` ⌘S; `Connect to a server` ⌘K; `Connect an AI tool`; `New space` ⌘N; `Go to <label>` for each other space; *in an own space* `Open websites from this computer or a server`; `Start page of <label>` ⇧⌘H; *with a tab* `Pin this tab` or `Unpin this tab` ⌘D, `Copy link` ⇧⌘C, `Find in page` ⌘F; `Select UI` ⌥⌘C; `Developer tools` ⌥⌘I; `Terminal` ⌃`; `Connections`; `Comments`; `Reopen closed tab` ⇧⌘T; `Clear tabs`.

**The login window** (`ui/ui.js:74-89`): the title is `Is this really <who>?` for a yes or no question, `<server> is waiting for you` for a message, else `Log in to <who>`. `<who>` is read out of ssh's own words, because the way to a server can lead through another one. The buttons are `Cancel` and `Yes, connect` or `Log in`. A message has only `Cancel`. For a new host key the text is `You have not connected to it from this computer before. Compare its fingerprint with the one from whoever runs the server.`, then the fingerprint, and `It is on the way to <server>.` when it is another host. It answers `'yes'` or `'no'`, the text of the field, or `null`.

### 7.4 Native dialogs

All belong to the main window. The first button is number 0.

| | Text | Detail | Buttons | Return, Esc |
|---|---|---|---|---|
| Unsaved documents (`main.mjs:166-169`) | `A document in <add-on> is not saved.` / `<n> documents in <add-on> are not saved.` | `If you go on, their changes are lost.` | `Keep working`, `Discard changes` | Keep working |
| Delete an own space (`main.mjs:178`) | `Delete <label>?` | `Its tab and its history are deleted.` / `Its <n> tabs and its history are deleted.` then ` Your other spaces and your logins stay.` | `Delete`, `Cancel` | Cancel |
| Remove a server (the same) | `Remove <name> from Elsecove?` | `Its tabs, history and logins in Elsecove are deleted from this computer. Nothing changes on the server.` and, if it is the way out, ` Websites in your own spaces open through it now. After this they open from this Mac again.` | `Remove`, `Cancel` | Cancel |
| Delete all comments (`main.mjs:486`) | `Delete the comment?` / `Delete all <n> comments?` | `Their pictures are deleted too. This cannot be undone.` | `Delete`, `Cancel` | Cancel |
| Save a response (`requests.mjs:94`) | the system's save window | Starts in Downloads with `<last part of the address>.<ending>`, or the host, or `response` | | |

Those are four kinds: unsaved, forget (two texts), comments, save. The question kinds are of type `warning`. **CHECKED**: the two of `forget`.

Electron's own dialogs also show: the first file a page saves asks where to put it, and a page can ask before it is left (`beforeunload`).

### 7.5 Keys inside the screens

| Where | Key | Does |
|---|---|---|
| Command bar | ↓ or ⌃N or Tab, ↑ or ⌃P or ⇧Tab | Move, goes round |
| | Return, Esc | Open, close. Return before the list has caught up opens what is typed |
| Start page | any letter, digit or sign | Opens the command bar with it. Not in a field, not with ⌘, ⌃ or ⌥ |
| Find | Return, ⇧Return, Esc | Next, previous, close |
| Servers | ↑ ↓, Return, Esc | Move, open the first or the chosen one, close. Letters go to the search field |
| A tab in the sidebar | Return or space; middle click; drag | Select; close; reorder, pin, or make a favourite |
| Sidebar | swipe sideways, 70 px | The next or previous space (`ui/side.js:108-114`) |
| | double click on its edge | Width 248 |
| Look card | Return, Esc | Done, close |
| Select UI | Esc | Stops while pointing, else back to pointing |
| Its card | ⌘Return or ⌃Return | Save |
| A comment | Esc, ⌘Return or ⌃Return | Cancel, save |
| Custom cURL | ⌘Return or ⌃Return | Send |
| Terminal | ⌘K, ⌘T, ⌘W (⌃⇧ elsewhere) | Clear, new shell, close the shell |

### 7.6 Who gets a key

A menu key normally wins over a page. `keys(wc, own, command)` (`main.mjs:233`) turns that off for a single key press, if the view has the focus, `own` matches the key, ⌥ is not held, and ⌘ (with `command`) or ⌃ without ⌘ (otherwise) is:

| View | Keys it keeps |
|---|---|
| Developer tools (`tab.mjs:110`) | ⌘ with `f` `p` `g` `k` `o` `d` `[` `]` `-` `=` `+` `0` |
| Terminal (`terminal.mjs:40`) | ⌃ with any single character but `` ` `` and the digits; ⌘ with `k` `w` `t` |

So in the terminal ⌃C reaches the program, ⌃` closes the panel and ⌃1 changes the space.

**UNCLEAR**: the terminal gets **two** of these handlers. Each sets the switch for every key press, and the second one has the last word. Read literally, ⌃ with a letter is let through by the first and then taken back by the second. On a Mac that makes no difference, because no menu key uses ⌃ with a letter. Elsewhere, where the menu uses Ctrl, `Ctrl+R` or `Ctrl+W` in the terminal would go to the menu. What was meant is the table above.

---

## 8. Behaviour that is easy to miss

### 8.1 Focus

- `raised` (`main.mjs:47`) is `false`, `'focus'` or `'over'`. It decides whether the interface lies on top. The screens set it with `raise`; ⌘T and ⌘L set `'focus'` **before** they send `command` (`main.mjs:514`), because the interface cannot be typed into while it is behind the page.
- When something in the interface closes, it calls `raise(false)`, and the focus goes to the add-on's view, or the current page, or nowhere on a start page (`refocus`, `main.mjs:60`). When one thing closes to make room for another, it closes with `stay` and does **not** call `raise`, or the page would come to the front in between.
- Folding the sidebar sets `raised = false` too, without moving the focus.
- A page gets the focus when: a tab is selected that is awake; `open` has started to load, if it is the current tab **and the interface is not raised**; find or the panel is closed; Select UI starts, stops or goes back to pointing; the add-on's view was opened (after 60 ms).
- It does not get it when a tab closes and another comes to the front, on `home`, or when the space changes.
- The interface gets it on `raise('focus')`, `findOpen`, `newSpace`, ⌘T, ⌘L, when Select UI has chosen a part, and whenever ssh asks something.
- The developer tools get it when the panel opens with them, but not while a phone window is in front. The terminal gets it when its pane opens, but not when the pane comes back at the start of the app.
- The interface can be clicked outside the page's rectangle while it lies **under** the page. No code gives the focus back to the page after such a click, unless the action does it, as `findDone` and `dockShut` do.
- ⌘T while a phone window is in front brings the main window forward first.

### 8.2 Questions

There are three kinds. All take their numbers from **one counter** (`nextAsk`, `main.mjs:47`), so a number is never used twice.

**ssh asks: `asks`** (`main.mjs:188-193`, `askpass.mjs`)
- For a password, a code, a new host key. Shown as a window in the middle. While there is one, the interface is on top and has the focus.
- Several wait in a line, and only the first is in the state. When ssh goes away, its question goes too.
- `busy` protects what you are typing for a page: if you pressed a key in any other view within 3 s before, the window takes keys and buttons only after **500 ms without a key** (`ui/ui.js:84-85`).
- Cancel gives `null`, and `'no'` for a yes or no question.

**AI tools ask: `prompts`** (`main.mjs:315-319`)
- In the bar above the page. Also in a line, only the first is shown.
- Without an answer it is a **no after 2 minutes**, counted from when it was asked, not from when it is seen.
- When the window is not in front, the Dock icon jumps once.
- It ends a page's full view, and goes before a page's own question.
- Texts (`agent.mjs:45, 81, 83, 157`):

| Text | Button |
|---|---|
| `A program calling itself “<tool>” wants to see and control this browser and read your comments.` | `Allow` |
| `<tool> wants to open <site>.` | `Open it` |
| `<tool> wants to open port <n> on <machine>.` | `Allow port <n>` |
| `<tool> wants to go on at <site>, where this tab went.` | `Allow` |

The other button is `Deny`.

**A page asks: `notice`** (`wonder`, `main.mjs:72`)
- One per tab. While there is one, a second is **dropped**, so that a page cannot swap the question under your mouse. Shown only while that tab is in front. A question from a phone's page goes to its tab.
- It goes away when it is answered, and when the page goes somewhere else in its main frame (`tab.mjs:53`). It does not run out.
- Texts:

| Kind | Text | Button | Where |
|---|---|---|---|
| `port` | `<page or This page> wants to use port <n> on <server>.` | `Allow port <n>` | `main.mjs:100` |
| `local` | `<page> wants to open <host> on <your own network, or the machine>.` | `Open it` | `main.mjs:216` |
| `window` | `<page> wants to open <host> in a new tab.` | `Open it` | `main.mjs:217` |
| `files` | `<page> wants to save more files.` | `Save them` | `main.mjs:81` |

The other button is `Not now`. Names in them are cut and freed of invisible characters.

For both kinds in the bar, a click counts only **400 ms** after the question appeared or changed (`READ`, `ui/ui.js:15, 49`).

A page may open one window, or save one file, because of a click or a key less than **5 s** ago, and each click pays for one (`tab.mjs:17, 98-99`). The first file of a page is free. Otherwise it asks.

### 8.3 Loading and errors

- While a new address loads, the tab keeps the old `url`, and the new site is in `going`. So the address bar never names a page you do not see (`tab.mjs:125`). In a tab without a page yet, `url` and `title` are set at once.
- A new navigation in the main frame clears `error`, `notice`, `find` and the page's log. `did-navigate` sets `url`, clears `going`, and takes the icon from the history until the page brings its own.
- An error hides the page and is drawn by the interface, with a button that calls `reload`.

| Text (`tab.mjs`) | When |
|---|---|
| `The page did not load (<Chromium's name>).` | Any other failure |
| `The site’s security certificate is not valid, so the page was not opened.` | The name has CERT in it |
| *why the proxy refused or failed* | Known for that host and port. The first letter is made a capital |
| `A website tried to open something on this computer or your own network, so Elsecove stopped it.` | Code -20 |
| `Websites here open through <server>, and it is not connected.` | Own space whose way out is gone |
| `This page stopped working. Reload to open it again.` | Its process ended |
| `The phone could not be started. Close it and open it again.` | Phone |

- Code **-3** (stopped, or it became a download) is not an error.

### 8.4 Tabs that sleep

A tab without a page is `asleep`: it has an address, a title and an icon, and costs nothing. Tabs sleep after a start, after a pinned tab was closed, after a server was disconnected by you, and when they come back with *Reopen closed tab* and there were several. A click loads the page again from its address; what was typed in it and its history are gone. **There is no timer that puts tabs to sleep.** Pages nobody sees are only slowed down.

Closing a pinned tab that is awake puts it to sleep at its own address. Closing it again removes it.

### 8.5 At the start

`main.mjs:537-567`, in this order:

1. Only one copy may run. A second one ends at once and makes the first come forward.
2. The helper that shows ssh's questions starts. The default session is cut off from the network.
3. The space of this computer starts and is told which way out was chosen, before anything can open.
4. Pinned and today's tabs of every space come back **asleep**.
5. The add-on, then the window (hidden), the interface's view, the socket for AI tools, the menu.
6. The interface loads. It asks for the state itself with `ready`.
7. If the terminal's pane was open, its view is made, but no shell starts.
8. The window is shown, and the machine is looked at for the first time.

It **always starts in This Mac, on its start page, and connects to nothing**, not even to the way out. The panel comes back open if it was.

### 8.6 The start page

- Every 4 s (`main.mjs:563`), only while the window has the focus and the start page is in front, the machine is looked at again. After 10 times without news this becomes every 14 s, until the window gets the focus again. On this computer's page, connected servers are asked for their figures if those are older than 15 s.
- `refresh()` (`server.mjs:55-63`) reads the apps every time and the health at most every 11 s. A new list of apps, an error, or any new health answer raises `homeRev` and pushes.
- The line of the processor is read only while the page can be seen: window shown, not minimised, no tab in front (`watchMachine`, `main.mjs:59`). 5 minutes are kept. A reading that broke off is tried again after 10 s.

### 8.7 When a server goes away

| What happens | Status | What you see |
|---|---|---|
| The connection breaks | `down` | Tabs stay as they are. It tries again by itself, after 250 ms at first and at most every 5 s, for as long as it takes |
| It is back | `up` | New addresses are looked up. Pages are not reloaded |
| You disconnect | `idle` | Its tabs go to sleep, and you see its start page |
| The first login fails | `failed` | `here.error` says why (`server.mjs:169-177`). No tries by itself |
| You cancel the login | `idle` | No error |

Opening a page of a server that is `idle` or `failed` connects first. While it is `connecting` or `down`, `connect()` returns the promise of the connection there is, so nothing is started twice.

After the computer wakes up, each connection is tested at once (`main.mjs:565`).

### 8.8 On close and quit

- ⌘W does not close the window. The red button does, and **that quits the app**, on a Mac as well (`main.mjs:553, 574`).
- An add-on with unsaved documents asks first.
- On close: the phones close, `bounds` and the open tabs are stored, `state.json` and the history are written.
- Before the end it waits until all shells have ended: they get a normal end, then SIGKILL after 0.6 s, 1.2 s at most. Ending the app before that crashed it (`terminal.mjs:88`).
- At the end the history is written again, servers are disconnected, and the login helper stops.
- `bounds` is stored at close only. ⌘Q closes the window first, so it is stored then as well.

### 8.9 The way out

An own space reaches websites straight from this computer, or through one server that you choose (`saved.exit`), for **all** own spaces together. Localhost always stays this computer's.

- When it is set and that server is not connected, websites **do not open**. They never go the direct way instead. This also holds after a restart.
- Opening a website connects the server first (`wayOut`, `main.mjs:117-123`). While that lasts the tab is `loading` and shows `going`.
- Refusals: `<host> is on your own network. Websites here open through <server>, which cannot reach it. To open it, choose this Mac under “Open websites from” in the menu of this space.` and `Websites here open through <server>, and it is not connected. <error>`
- When it is lost for good (`idle` or `failed`, not `down`) you are told **once** by a toast that stays (`turned`, `main.mjs:112`).
- `exit.up` in the state, and `here.route`, follow it.

### 8.10 Small things

- `state.tabs` has the tabs of **all** spaces, also of servers that are not connected. The screens pick those of `state.space`.
- The order of `tabs` is the order in the sidebar within each kind. New tabs go to the top; one that a page opened goes right under the page it came from, if that is a tab of today (`main.mjs:212-215`).
- A tab a page opened comes to the front only if its page is in front, and not with ⌘ click.
- `selectTab`, `openFav`, `disconnect` and others return before the work is done. The state tells the rest.
- *Reopen closed tab* brings back a favourite's tab as one of today.
- When `picks` or the current tab changes, Select UI ends (`picker.follow`). When the page reloads, pointing goes on.
- `state.pick` stays `''` until the page can really be pointed at, though `pick` was called.
- The Connections list is kept per server, and one for all own spaces together.
- Copying is switched off in tests (`main.mjs:52`).
- `win.setTitle` is called at every push. The title is not visible in the window, but the system shows it in lists of windows.
- Uncaught errors are written to the log, and the app goes on (`main.mjs:33`).

---

## 9. The terminal's own page

`app/terminal.mjs` is the main side, `app/term/` the page. One page shows all shells of all machines. It has its own bridge, so that the interface can open and close the pane but **cannot type into a shell or read from one**. AI tools cannot either, and websites cannot reach it.

### 9.1 The bridge

`app/term/preload.cjs` puts `window.shell` into the page. Everything goes over **one** channel, `term`, in both directions, as a list of values. Nothing is answered: `send`, not `invoke`.

| Call | Sent as | What the main side does (`terminal.mjs:68-81`) |
|---|---|---|
| `ready()` | `ready` | The page is there. Sends `state`. Shells that waited for the page can start |
| `start()` | `start` | A new shell on the machine you see |
| `type(id, text)` | `type`, id, text | Writes it to the shell. Ignored after it has ended |
| `seen(id, n)` | `seen`, id, n | `n` characters have been drawn, see 9.4 |
| `size(id, cols, rows)` | `size`, id, cols, rows | Whole numbers from 2 to 999. Sets the size of that shell, and is remembered for the **next** one that starts |
| `front(id)` | `front`, id | That shell is the one in front on its machine. Sends `state` |
| `title(id, text)` | `title`, id, text | Cut at 200, freed of invisible characters, cut at 40. If something is left and it is new: stored, `state` |
| `close(id)` | `close`, id | Ends the shell and takes it off the list |
| `again(id)` | `again`, id | The same, then starts a new one on the machine **you see** |
| `link(id, url)` | `link`, id, url | Only `http:` and `https:`. `0.0.0.0` and `[::]` become `localhost`. Opens in a new tab of the machine **the shell runs on**, as an address you chose |
| `on(f)` | | `f(what, a, b)` for every message to the page |

A message counts only if it comes from the main frame of this view at `app://term` (`terminal.mjs:69`). Except for `ready` and `start`, an unknown id is ignored.

### 9.2 Messages to the page

| Message | Data | The page |
|---|---|---|
| `state` | `{ place, up, hue, tone, icon, front, shells: [{ id, title, ended }] }` | Draws the tabs, shows the shell in front. Focuses it if `front` changed |
| `new` | id | Makes a screen for it |
| `data` | id, text | Draws it, then calls `seen(id, text.length)` |
| `gone` | id | Throws its screen away |
| `focus` | | Focuses the shell in front, or the button *New shell* |

```json
{ "place": "devbox", "up": true, "hue": 172, "tone": 1, "icon": "", "front": "7f0c6c5e-…",
  "shells": [ { "id": "7f0c6c5e-…", "title": "devbox", "ended": false } ] }
```

- `shells` holds only those of the machine you see, oldest first. `front` is `null` when there are none. If the one in front has gone, the **latest** takes its place.
- `place` is the machine. All own spaces share one, so they also share their shells.
- `up` is false when that server is not connected. The page then hides *New shell*.
- `state` is sent when the page is ready, a shell starts, ends, gets a name or comes to the front, when the space changes, and when the machine you see changes (`main.mjs:83, 131`). There is no limit on how often.
- Messages sent before the page has loaded are lost. So a shell starts only after `ready` (`terminal.mjs:52`), and `ready` itself brings the first `state`.

### 9.3 A shell's life

1. **Start** (`terminal.mjs:49-62`). Not if the machine is not `up`. With 12 shells open, on all machines together: toast `12 shells are open already. Close one first.` The view is made first if needed.
2. The id is a random UUID. The first title is the name of the shell's program, such as `zsh`, or the server's name.
3. **On this computer**: `$SHELL`, else the shell of the account, else `/bin/sh`, with `-l`. **On a server**: `ssh` with `-tt -e none`, the app's extra arguments, `-S <the connection the app already has>`, and options that make it join that login and never make a new one, then the host (`core/ssh.mjs:113`). It starts in your home folder with the last size known, at first 80 x 24.
4. The environment is yours, without what belongs to the app: names that start with `ELSECOVE_`, `ELECTRON_`, `ASKPASS_`, `SSH_ASKPASS`, `npm_`, `CHROME_`, and `NODE_OPTIONS`, `INIT_CWD`, `T`, `SHOTS`. Added: `TERM=xterm-256color`, `COLORTERM=truecolor`, `TERM_PROGRAM=Elsecove`, and `LANG=en_US.UTF-8` if it is not set (`terminal.mjs:15-18`).
5. It cannot be started: toast `The terminal could not start (<why>).`
6. **End.** After an ordinary `exit` it goes from the list, whatever its last command returned. It **stays**, marked `ended`, if it ended by a signal, if ssh returned 255, or if it failed within 1.5 s. The page then says `This shell has ended.` with `New shell`, which calls `again`.
7. Nothing asks before a running program is closed.

`show` (`terminal.mjs:86`) is called when the pane opens. It starts a shell if this machine has none and none is starting, or always with `fresh`; then it focuses the page and sends `focus`. With `wait` (the pane was open when the app started) it only makes the page.

A shell keeps running when the pane is closed, when you go to another space, and when the panel shows something else. When a server is disconnected its ssh ends by itself with 255, so the shell stays to be read. `forget` closes them. The end of the app waits for all of them ([8.8](#88-on-close-and-quit)).

### 9.4 The brake

A program can print faster than the page can draw. The main side counts what it has sent for each shell and takes off what the page reports with `seen`. Above **400,000** it stops reading from the program, and below **80,000** it goes on (`terminal.mjs:13, 55, 74`).

Traps for a port:

- Both sides count JavaScript's `length`: **UTF-16 units**, not bytes and not characters. If the main side counted bytes, the number would never come back down after text that is not plain ASCII, and the shell would stand still for good.
- `new` must reach the page **before** the first `data`. The page ignores data for an id it does not know, and then never reports it as seen. In Node both are sent in the same turn. With a reader in a thread of its own this has to be made sure of.
- Text arrives as UTF-8 in pieces that can end in the middle of a character. node-pty keeps such a rest for the next piece.

### 9.5 Rules of the page

All in `app/term/term.js`.

- **Look**: `ui-monospace, "SF Mono", Menlo, Consolas, monospace` at 12.5, line height 1.25, 5000 lines kept, a blinking cursor, contrast of at least 4.5. The 16 colours are in the file, one set for light and one for dark. Background, text and cursor come from `look.css` and the colour of the space, so `hue` and `tone` must be right (lines 11-14, 18).
- **Tabs** show only with two shells or more. Names of shells that have ended are crossed out (48-49).
- **Empty**: `No shell is open on <place>.` with `New shell`, or `Connect to <place> to open a terminal there.` (52).
- **Links** open only with ⌘ click (Ctrl elsewhere). Pointing at one shows its real address: `<address>  (⌘ click to open)`. That is because a program can print a link whose text says something else (20-22).
- **Colour questions**: a program can ask for the terminal's colours (OSC 4, 10, 11, 12 with `?`). It gets no answer, because the answer would be typed into the shell as if by you (25).
- **Paste**: line breaks are made alike, control and invisible characters go, and so do line breaks at the end (36). Several lines ask first, unless the shell handles pasted text itself (bracketed paste): `Paste <n> lines? Each one runs as soon as it is pasted.`, the text, `Cancel` (which has the focus) and `Paste`. Esc cancels (37-43).
- **Drop** does nothing (33).
- **Keys**: ⌘K clears, ⌘T a new shell, ⌘W closes it; ⌃⇧ elsewhere (26-30).
- A program's title is passed on 200 ms later, the last one only (23). The size is worked out 30 ms after a change, and only if the page is higher than 40 px (56).
- The clipboard cannot be set by a program, and nothing is downloaded.
- What the page holds is lost when it is loaded again. The main side keeps no copy of what was printed.

---

## 10. Unclear points and oddities

What a port has to decide about. "Keep" means that the screens or the person would notice a change. None of it was changed in the source.

1. **The event `look` can come before the state** (`main.mjs:159-164`). *New space* queues a push and sends `look` one turn later. If another state was sent less than 30 ms before, the push waits for the rest of the 30 ms, and the event comes first. The interface does not know the space yet, so the card to name it does not open. **CHECKED** on the main side. A port can send the state first and then the event. `curl` (`requests.mjs:52`) is sent in the same way, but the screen copes with it (`ui/ui.js:32`).
2. **The terminal's two key handlers** undo each other as written, see [7.6](#76-who-gets-a-key).
3. **With 12 favourites**, a tab dragged onto them becomes a favourite's tab without a favourite, and disappears from the sidebar (`main.mjs:417`).
4. **A login question while the command bar is open.** The interface closes the bar without calling `raise` (`ui/ui.js:77`), and nothing else sets it back. After the question the interface should then stay on top of the page until something else is opened and closed. From reading only.
5. **`go` with an empty string.** When you cancel a login that was started from the command bar, `go` returns `''`. That is a string, so the bar opens again, with your text and no message (`ui/command.js:77`). It may be meant.
6. **`javascript:1`** and the like are searched for, see [2.1](#21-two-functions-most-of-them-use). Harmless.
7. **A closed pinned tab** is on the list of closed tabs though it only went to sleep.
8. **An empty group** on that list after `clearToday` with tabs that had no address.
9. **`width`** is not saved by itself, `dockSize` is.
10. **`r.skipped`** in `ui/curl.js:118` is never sent.
11. **`setup`** names Electron and a Node script. The texts have to change.
12. **The add-on's fields** (`extra`) are known only from how the screens read them. None is in the source.
13. **Tabs opened from a favourite** are not saved, so they are gone after a restart. The favourite itself stays.
14. **`ui/index.html:5`** allows pictures from `app:`, but no screen uses one.
15. **What was not tried**: nothing here was compared with a running Electron window. Focus, the order of the views, transparency, how Chromium reports errors and the shape of its request types are from reading the code.
