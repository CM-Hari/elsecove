# What is different from the original

The original is the Electron version of this app. This one keeps its screens and its behaviour, and changes what is underneath. This page lists every difference that we know of. If you find another one, please open an issue.

## Because pages are drawn by WebKit

| | Original | Here |
|---|---|---|
| Web engine | Chromium, shipped with the app | WebKit, part of macOS. On Linux, WebKitGTK from your distribution. On Windows, WebView2, see [below](#on-windows) |
| Developer tools | Chrome's | Safari's Web Inspector, in the same place |
| A page in full screen | Fills the app's window | Gets a full screen of its own, as in Safari |
| Phones: size, corners, cut-outs, folding, user agent | Yes | Yes |
| Phones: touch events | Made by the engine | Made by a script, so a page can tell that they are not from a finger (`isTrusted` is false). No pinching |
| Phones: `<meta name="viewport">`, `env(safe-area-inset-*)`, `pointer: coarse` | Made by the engine | Copied by changing the page's width and its style sheets. A page that asks in an unusual way can get a Mac's answer |
| Phones: Chrome on Android | The same engine as on a real phone | Only its name and sizes. It is still WebKit |
| Video calls (WebRTC) and WebTransport on pages that go through a server | Only when they could go through the server too | Off. SSH cannot carry them, and they would show a website your own address |
| "Custom cURL" button in the developer tools' Network tab | Yes | No. It is in Connections, on each request |

A site can look or behave a little differently, as it does between Chrome and Safari.

## Not possible yet

- **`https://localhost` of a server.** `http://localhost` works, with WebSockets, uploads, streams and workers.
- **All details of requests to secure websites.** For pages on `localhost` and `http`, Connections sees every request. For `https` websites it only knows what the page's own scripts ask for, and fewer headers.
- **The Mac's own proxy settings.** Pages that go through the app's gate do not follow them.

## On Linux

The same screens and the same features, with these differences from the Mac:

| | On a Mac | On Linux |
|---|---|---|
| Shortcuts | `⌘T`, `⇧⌘M` and so on | `Ctrl+T`, `Ctrl+Shift+M` and so on. Spaces are on `Alt+1` to `Alt+9`. In a terminal, copy and paste are `Ctrl+Shift+C` and `Ctrl+Shift+V` |
| Menu bar | At the top of the screen | None. `F10` opens the whole menu |
| Clicks and keys of an AI tool | Look like yours to the page | A page can tell that they come from a script (`isTrusted` is false) |
| Where a phone's window opens | Beside the app | Where your desktop puts it. It can move a little when the phone changes its width |
| Dark mode of a phone | Only that phone | Not possible for one page. The phone's own bars turn dark, the page follows your desktop |
| Memory of a single page | Shown | Not known |
| Video calls (WebRTC) in your own spaces | Pages can use them, without camera and microphone | Not there on Ubuntu 24.04 and Fedora 45, whose WebKit is built without them. An app that you build with them cannot be tried there |
| Without a graphics card | Does not happen | WebKit's older way of drawing is used. The usual one gives a phone less than one picture a second there |

**Memory and start on Linux.** On a fresh Ubuntu 24.04 without a graphics card, the start page took 386 to 446 MB in three runs (shared memory counted once) and was there after 5.1 s the first time, then after 2.1 and 2.6 s. That is far more memory than on a Mac. More than half of it is in the app's own process, probably because pictures are drawn there without a graphics card. It has not been measured with one, and not compared with the Electron version on Linux.

It was tried on Ubuntu 24.04 on 28 and 29 December 2026, on a test screen (Xvfb) without a graphics card: all tests, the AI tools, the add-on, a private SSH server, folding and turning phones, and closing them, with a real pointer and real keys. **Not tried yet:** a real desktop such as GNOME or KDE, Wayland, a graphics card, WebKit's sandbox (the test ran in a container that does not allow one), sound and video, and other distributions.

## On Windows

Pages are drawn by WebView2, Microsoft's engine, which is built from Chromium. So websites look as they do in Edge and Chrome, the developer tools are Edge's, and Chrome on an Android phone is closer to the real one. Touch and the sizes of phones are made by scripts, as on a Mac.

| | On a Mac | On Windows |
|---|---|---|
| Shortcuts | `⌘T`, `⇧⌘M` and so on | `Ctrl+T`, `Ctrl+Shift+M` and so on. Spaces are on `Alt+1` to `Alt+9` |
| Menu bar | At the top of the screen | None. `F10` opens the whole menu |
| SSH | The system's `ssh` | Done by the app, with your config, keys and known servers. [What it cannot do](../crates/link/README.md#on-windows) |
| Terminal on this computer | Your shell | PowerShell |
| While you type in the developer tools | The app's shortcuts work | They go to the tools. Click into the page or the sidebar first |
| Window buttons | The three round ones, on the left | The same, not the ones Windows usually has |
| Frames from another website | Their errors are listed too | Not listed |
| Warnings about dangerous websites | None | None. Microsoft's SmartScreen is off, because it would send the addresses you visit to Microsoft |

It was tried on 28 December 2026 on Windows 11 for Arm, in a virtual machine without a graphics card, with the x64 program. **Not tried yet:** Windows set to dark, a computer with an Intel or AMD processor, a graphics card, more than one screen, sleep and wake. Memory and speed were not measured, because the numbers of such a machine would say nothing about a real one.

## Changed on purpose

- For a page on `localhost`, the original's address bar shows the word "null" after the address. That was a mistake and is gone here.
- The back arrow of a phone is grey until there is a page to go back to. In the original it always leads back to an empty page.
- A new install starts with a welcome. On the Mac its film has a window of its own over the whole screen; on Linux and Windows it plays in the app's window. The original opens its start page straight away.
- An add-on is built into the app instead of being loaded from a folder. So a finished app never runs code that it finds on the disk.

## Smaller things

- On a Mac, the three round window buttons have the size and place of the original, but are flat, without the glass edge of newer versions of macOS. That comes with the older way of loading pages, see decision 2.
- While a phone turns or folds, you see a picture of its page, and the page itself takes its new shape behind it.
- While other windows cover the app completely, macOS may throw away what was drawn, to save memory. It is back within 0.2 seconds once you can see it.
- In Low Power Mode, WebKit draws what moves in a page 30 times a second. Chromium keeps to 60.
- A page that asks for something it may not reach gets an answer with status 403. In the original, the request fails.
- On `http` pages of your home network, the rule `no-referrer` works as `same-origin`.
- When a website has several addresses and the first does not answer, the next one is tried after 4 seconds.
- If the app is stopped by force, its `ssh` stays logged in until you end it or the server does. On Windows the login ends with the app.

## Measured

On one Mac (Apple silicon, 8 cores, 16 GB, macOS 27.3, on battery in Low Power Mode), on 27 December 2026, with empty settings. Each number is the middle one of at least three runs. Both apps were packaged as they would be given to people, and both were measured in the same way from outside.

| | Original | Here | Less |
|---|---|---|---|
| Finished app | 266 MB | 7 MB | 97% |
| The same, zipped | 120 MB | 3.3 MB | 97% |
| Memory: start page | 164 MB | 79 MB | 52% |
| Memory: one small page | 189 MB | 140 MB | 26% |
| Memory: five small pages | 334 MB | 262 MB | 22% |
| Memory: five small pages and a phone | 442 MB | 386 MB | 13% |
| First screen, when the app was open a short while ago | 0.38 s | 0.33 s | 13% |
| Processor while nothing happens | about 1% | about 1% | none |

- Memory includes every helper process, the Mac's own WebKit helpers too. Except for the size, the numbers come from test builds that run out of sight. The finished apps, with their windows open, used 175 MB and 90 MB on the start page.
- The gain gets smaller with every page, because the memory of a page belongs to the web engine and not to the app. Large websites were not measured.
- The very first start takes one to three seconds in both, and varies too much to compare.

## What to know about the way it works

It uses a few calls of WebKit that Apple does not document, and an older way of loading pages that Apple calls deprecated, so a later macOS may no longer have it. [Decision 1](decisions/0001-use-the-macs-own-webkit.md) and [decision 2](decisions/0002-localhost-through-the-proxy.md) explain which and why. So a macOS update can break something, and the app cannot be sold in the Mac App Store. Before it opens a page of a server, the app checks that such pages really come from the server. If not, it does not connect.
