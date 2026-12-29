# 1. Use the Mac's own WebKit, from Rust

27 December 2026. Chosen, and open to change if the comparison with the original shows a gap that cannot be closed.

## The question
The original app is JavaScript on Electron, which carries a copy of Chromium. This version must keep the same screens and features, with all of our own code in Rust. Which web engine should show the pages?

## What was tried on macOS 27.3
Small test programs, each run on a real WebKit view:

| Need | Result |
|---|---|
| Websites, private addresses and `*.localhost` through our proxy with a password | Works |
| `localhost`, `127.0.0.1` and `::1` through a proxy | WebKit never does this. Six ways were tried |
| Our own code answering `http://` pages instead | Works. The page keeps its real address, and the engine still applies its cross-origin rules |
| Post bodies, redirects, server-sent events, fetch from workers | Work |
| Cookies on those requests | Not added by WebKit. We have to add and store them |
| WebSockets to `localhost` | Work from a page, under another name through the proxy. Not from a worker yet |
| Knowing which page is asking | Works. Every request carries the `Sec-Fetch` headers, also from other sites and sandboxed frames |
| Developer tools docked inside our window | Works. They are Safari's Web Inspector |

## The choice
- The app uses the WebKit that is part of macOS, called from Rust through `objc2`. Nothing of Chromium is shipped.
- Only `crates/engine` talks to WebKit and only it may contain `unsafe`. The rest of the app knows a small interface, so another engine can be added later.

## What it costs
- **Pages are drawn by WebKit, not Chromium.** A site can look or behave differently from the original app.
- **The developer tools are Safari's**, in the same place, with other panels.
- **Some calls are not public**: taking over `http://`, the docked inspector, redirects and the asking frame. Apple can change them in any update, so each must be checked when the app starts, with a clear message when one is missing. Apps in the Mac App Store may not use such calls.
- **macOS 14 or later**, because the proxy setting is that new.
- **Linux and Windows need their own engine.** The tricks above are for the Mac only. Linux has one since 28 December 2026: [decision 3](0003-webkitgtk-on-linux.md).

## What was not chosen
- **Chromium through CEF:** closest to the original, but it ships Chromium again, which this project wants to leave.
- **Servo:** the whole engine in Rust, and the best fit for the idea. It does not show every site correctly yet. It is the first candidate for a second engine.
