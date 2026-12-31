# User guide

Everything Elsecove can do, and how. For what it is and how to start it, see the [README](../README.md).

[Spaces, tabs and servers](#spaces-tabs-and-servers) | [The panel](#the-panel) | [Custom cURL](#custom-curl) | [Phones and tablets](#phones-and-tablets) | [Select UI](#select-ui) | [With AI tools](#with-ai-tools) | [Known limits](#known-limits)

## Spaces, tabs and servers

Tabs live in a sidebar, grouped into **spaces**. Elsecove always starts on this computer and connects to nothing by itself. Every server you open gets a space of its own, with its own colour, tabs, logins and cookies, so two servers' `localhost:3000` never mix.

- **The first start.** A new install opens with a short film, on the Mac over your whole screen, and four steps: where your app runs, which app to open, three keys to try, and your AI tool. To see it again, choose **Welcome to Elsecove** in the Elsecove menu.
- **Search or go anywhere.** Press `⌘T` and type: words search the web, `3000` or `localhost:3000/admin` opens your app, and an address opens the site. The same box finds open tabs, running apps and pages you have visited.
- **Open a server** from the **Servers** window (`⌘K`, or the rack button at the bottom of the sidebar). It lists the servers in your SSH config, or you can type `user@host`. A server's dot is filled when you are connected and hollow when you are not. You stay on your page until the server answers. If SSH needs a password, a code or a fingerprint check, Elsecove asks.
- **Make a new space** with **+** at the bottom of the sidebar, or `⌘N`. It is on this computer, connects to nothing, and has its own name, colour, tabs and history. Spaces on this computer share logins, so you sign in to a site once.
- **See where websites open from.** Beside the space's name, and in the search field of the start page, it says **From this Mac** or **Through the server**. When the sidebar is collapsed, the address bar says it.
- **Send your own spaces through a server** if you want websites to see its address. Right-click the name of a space on this computer and choose **Open websites from**. It is off at first, it counts for all spaces on this computer, and it stays until you change it. `localhost` is still your own computer's. If that server is not connected, websites do not open. Video calls (WebRTC) and WebTransport are off for pages that go through a server, because they would go around it.
- **Click a running app.** A space's start page lists what is listening there, with its port, project, program, memory and how long it has been up.
- **See how busy the machine is.** The start page draws its processor live over the last five minutes, beside memory, disk and network. It works on this computer and on Linux servers, and reads them only while you look.
- **Keep what you need.** Drag a tab above the line to pin it. Pinned tabs sleep when you close them. Everything below the line can be cleared in one click, and undone.
- **Make room.** `⌘S` collapses the sidebar to one column of icons and moves the address and navigation buttons to a slim bar along the top.

If a page needs another port, such as an API on 4000, Elsecove asks once and remembers.

| Shortcut on a Mac | What it does |
|---|---|
| `⌘T`, `⌘L` | Search or open in a new tab, or in this tab |
| `⌘K` | Servers: connect, switch or disconnect |
| `⌘N` | New space on this computer |
| `⌘S`, `⌘J` | Collapse or expand the sidebar, or show or hide the panel |
| `⌥⌘I`, `` ⌃` `` | Developer tools, terminal |
| `⌥⌘C` | Select UI |
| `⇧⌘M`, `⌥⌘R` | Open or close the phone window, rotate the device |
| `⌘D` | Pin or unpin the tab |
| `⌘W`, `⇧⌘T` | Close a tab, or bring back the last one |
| `⌃1` to `⌃9`, `⌥⌘←` `⌥⌘→` | Switch space. A two-finger swipe on the sidebar works too |
| `⌘F`, `⇧⌘C` | Find in page, copy link |

On Linux and Windows, `Ctrl` takes the place of `⌘`, and spaces are on `Alt+1` to `Alt+9`. `F10` opens the whole menu.

Right-click a space's name to change its colour, icon or search engine, or to clear its history. While you type a search, the words go to that search engine for suggestions, by the same route as the space's pages. You can switch that off in the same menu.

## The panel

It opens below the page or beside it. `⌘J` shows or hides it.

| Part | What it is |
|---|---|
| **Developer tools** | WebKit's Web Inspector, the one Safari has: console, elements, network, sources, storage and the rest. On Windows, those of Edge |
| **Terminal** | A shell on this computer, or on the server you are looking at, over the login you already have. The tab says which |
| **Connections** | The requests your pages made, also from before you opened the panel, and why one was stopped. Beside it, what is listening on the machine, who is connected to it, and what it connects to. For `https` websites it knows less than for your own apps. That another client is connected, such as a webhook, is shown, but not what it sent |
| **Comments** | What you asked for on your pages, and what your AI tool did about it. What waits for you is at the top |

## Custom cURL

Click a request in Connections and press **Custom cURL**. It opens with its method, address, headers, cookies and payload filled in. Change the payload as a form or as JSON, press **Send** (`⌘↩`), and the response appears beside it. **Save response** writes a JSON file, and **Copy as cURL** gives the same request as a command.

It goes out from wherever the space's pages do, so `localhost` is the server's. Your saved cookies are not changed, and redirects are shown instead of followed. Sending a POST, PUT, PATCH or DELETE again can change real data, just as the page would.

## Phones and tablets

Press `⇧⌘M`, or the phone button, and the page you are on also opens on a phone, in a window of its own. The page on the phone is as wide and as tall as on that device, with the camera, the rounded corners and the browser's own bars, which shrink as you scroll. The two share cookies and logins and stay in step: open something on one and the other follows. The link button on the phone's bar separates them.

- **Choose a device** out of 35 iPhones, iPads, Pixels, Galaxys and other Android phones and tablets, each in its own colours, and a browser: Safari, Chrome or Brave, where the device has it.
- **Fold it.** The iPhone Duo, Pixel Fold and Galaxy Fold open like a book, and the Galaxy Z Flip flips open over the hinge on top. You see the page on the cover screen when the phone is shut.
- **Press its buttons.** The side button locks the phone, volume changes how loud the page is, and the Action button does what you choose.
- **Try it out.** Rotate it, switch it to dark mode, tap a field to bring up the keyboard, type another address, or show it at its real size.
- **Save a picture** of the device, of the page at full resolution, or of the whole page.

Developer tools, Select UI and AI tools work on the phone's page too. With a phone open, **Page** and **Phone** in the panel choose which one the developer tools look at. The phone shows layout, size and touch and does not replace a last check on a real phone: [what stays different](devices.md).

## Select UI

Press `⌥⌘C` and click anything on a page. A card opens beside it, where you can try a new text, colour, size, weight, alignment, spacing or corner on the live page, and write what should change. The page gets no click, and your changes to it are undone when you save. The comment stays in Elsecove, with a picture and, for React, Vue and Svelte development builds, the source file.

Then tell your AI tool, on this computer, *"do my Elsecove comments"*. It reads them, changes the code and marks each one **needs a check**. Only you can mark one done.

## With AI tools

Elsecove has no AI of its own and stores no API keys. Choose **AI tools** (the plug at the bottom of the sidebar), pick Claude Code, Codex, or Cursor and others, and copy the command or settings it shows. Elsecove asks you before it lets a tool in, before a tool opens a new port, and before it goes to a new website.

The tools are `list_apps`, `list_tabs`, `open_page`, `select_tab`, `view_on_device`, `read_page`, `click`, `type_text`, `press_key`, `screenshot`, `page_errors`, `reload`, `go_back`, `wait_for`, `list_comments`, `get_comment`, `update_comment` and `wait_for_comments`. None of them can reach the terminal, or see or send your requests.

## Known limits

- `https://localhost` of a server does not open yet. `http://localhost` does.
- A website that sees the server's address can still tell your system, your language and your time zone. If you are signed in, it knows what your account says about you.
- While your own spaces open websites through a server, they cannot open your router, other devices at home or names from your computer's hosts file.
- A frozen connection, for example after losing Wi-Fi, can take about 20 seconds to notice.
- Each new connection has to deliver a small amount of data before it is used. If it only trickles, Elsecove logs in again and keeps the first that works. This needs a login that asks no questions.
- If you force quit Elsecove on a Mac or on Linux, its SSH login stays open until the connection drops. Quitting normally closes it.
- Custom cURL cannot send files again, and Connections keeps responses only while it is open.
- Tabs you are not looking at slow down, as in other browsers, and the first load of a large app is as slow as your link to the server.
- The list of running apps needs `ss` or `lsof` on the server. Most have one of them, a very small container may not.
- There is no file browser for servers. Use the terminal, or a tool of your own, to move files.
- An AI tool has to run on the same computer as Elsecove, not on the server.
