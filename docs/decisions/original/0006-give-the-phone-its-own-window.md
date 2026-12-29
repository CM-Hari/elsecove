# ADR-0006: Give the phone its own window

**Date:** 2026-12-25
**Status:** Accepted
**Deciders:** Elsecove maintainers
**Technical story:** See the site in the browser and on a phone at the same time, like iPhone Mirroring, with the same logins.

Evidence marks: 🟢 tested here, 🟡 read in source code or documentation, 🔴 assumed.

## Context

The phone used to take the place of the tab. You could see the site as a page or on a phone, never both, and switching reloaded it.

## Options

| Option | For | Against | Effort over three years |
|---|---|---|---|
| Keep the phone in the tab | Nothing to build | Only one view at a time | None |
| Mirror one page in both places | Truly one page | One page has one width, so one of the two would be wrong 🟢 | Low, but does not do the job |
| Split the tab in two | No second window | Leaves little room for either, and the phone cannot stand beside another app | Medium 🔴 |
| **A second page in a window shaped like the phone** | Both are right at once, and the phone can go anywhere on the screen 🟢 | Two pages have to be kept in step | Medium 🔴 |

## Decision

- **Two pages, one login space.** The phone's page uses the tab's own session, so cookies and saved data are shared as they are 🟢. What a site keeps for one tab only is copied when the phone opens a page, as Chrome does when you duplicate a tab.
- **The one you used last leads.** The other opens what it opens. Following both ways at once would make a site that sends phones to another address pull the two back and forth for ever 🟢.
- **A typed address is opened by both, everything else is copied.** That way a phone gets the page meant for phones. A link that may work only once, such as a sign-in link from an email, is opened once, and the other gets the page it led to 🟢.
- **The window has no shape of its own.** It is transparent, and Elsecove lets clicks through wherever no part of the phone is drawn. It compares the pointer with the drawn shapes about 30 times a second, only while a phone is open.
- **The phone floats above Elsecove, and only above Elsecove.** A click on a page brings its window to the front and would hide the phone. So the current tab's phone floats while Elsecove is the active app, and is an ordinary window again in any other app 🟢.
- **Buttons change what the page can notice.** Locking the phone or going to the home screen really hides the page 🟢. The screens themselves are drawings.
- **A press belongs to where it began.** The page and the drawn phone around it are two separate programs to the mouse, and each keeps to itself what happens over it. So a finger that starts on the page is followed over the phone, and while you press something on the phone, the page cannot take the mouse. A release that still lands on the page is handed back. Without this, a swipe up from the bottom line stopped half way and left the screen small 🟢.
- **Phones are not reopened at the next start.** The choice of device is remembered.

## Consequences

- Good: both sizes side by side, with the same login, on this computer or on a server 🟢.
- Bad: the site is loaded twice, and the server sees two visits.
- Bad: scrolling and half-filled forms are not shared.
- Bad: click-through relies on macOS behaviour. It is untested on Windows and Linux 🔴.
- **To undo:** show the phone's view in the main window again. `app/phone.mjs` holds everything about the window and about keeping in step.

## Links

[ADR-0005](0005-draw-the-device-around-the-page.md), [Device data](../../devices.md), [Security](../../../SECURITY.md)
