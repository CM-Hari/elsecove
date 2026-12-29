# ADR-0005: Draw the phone around the live page

**Date:** 2026-12-25
**Status:** Accepted. Where the phone is shown was changed by [ADR-0006](0006-give-the-phone-its-own-window.md)
**Deciders:** Elsecove maintainers
**Technical story:** See the site inside a real-looking phone or tablet, with the bars of Safari, Chrome or Brave, instead of in a bare box with a width and a height.

Evidence marks: 🟢 tested here, 🟡 read in source code or documentation, 🔴 assumed.

## Context

Chromium's device mode changes the size of the page and little else. The bars of a mobile browser take away about a fifth of the screen and move while you scroll, so a page that looks right in that box can still be wrong on a phone.

## Options

| Option | For | Against | Effort over three years |
|---|---|---|---|
| Do nothing, use Chromium's device mode | Free, already docked | No body and no bars, so the page height is wrong | None |
| Open the page in the iOS Simulator | Real Safari | Needs Xcode and a Mac, has no Chrome or Brave, and cannot reach a server's `localhost` without opening a port on this computer 🟡 | Medium 🔴 |
| Draw the body around a separate native view | No `<webview>` | A native view cannot be clipped to a phone's corners, scaled and turned together with the drawing 🟡 | High 🔴 |
| **Draw the body in our own page, with the site in a `<webview>` inside it** | Clips, scales and turns as one 🟢 | Electron advises against `<webview>` 🟡 | Medium 🔴 |

## Decision

A tab in the device view shows Elsecove's own page, `app://device`, with the site inside the drawn screen.

- **The page is really that size.** Width, height, pixel ratio, touch, safe areas, rotation and browser identity are set through Chromium's debugging protocol and compared with the data in tests 🟢. The bars take their room from the page and give it back as you scroll.
- **Only the page gets a finger.** Chromium's own switch turns the mouse into a finger on everything around the page too, which broke the toolbar 🟢. Elsecove turns a press into a touch only where the page is, and follows it off the phone.
- **The site stays as locked in as in a normal tab.** Same login space, sandbox and network rules. The drawing accepts one `<webview>`, made by Elsecove, and refuses a second 🟢. The site cannot reach the drawing 🟢.
- **A small script runs beside the site**, in a world its code cannot see. It reports scrolling, the colours at the edges and which field is in use, never what is typed. For Apple devices a second script, which the page can see, hides what only Chrome has.
- **Own drawings, plain names, no logos.** The reasons are in [device data](../../devices.md).

## Consequences

- Good: works for `localhost` on a server with nothing to install, and with developer tools, Select UI, Connections and AI tools 🟢.
- Bad: it is not Safari. Layout, touch and sizes are close, but the engine is Chromium. Real Safari still has to be checked before shipping.
- Bad: some sizes are estimates, mostly Samsung's and those of Chrome on iPhone. They are marked in the data.
- Bad: new phones and browser versions need new rows about twice a year 🔴.
- Bad: `<webview>` may change with an Electron update. The four `device` test parts would show it.
- **To undo:** remove `app/device.mjs`, `app/device/` and `core/devices.mjs`. Saved tabs open as normal pages.

## Links

[Device data](../../devices.md), [Security](../../../SECURITY.md)
