# ADR-0011: The start page shows the machine, live

**Date:** 2026-12-26
**Status:** Accepted
**Deciders:** Elsecove maintainers
**Technical story:** After [ADR-0010](0010-rows-instead-of-cards.md) the start page was three tables under each other. It was easy to compare things, but it read as plain text and said little about the machine you were on.

Evidence marks: 🟢 tested here, 🟡 read in documentation or seen in another product, 🔴 assumed.

## Options

| Option | For | Against |
|---|---|---|
| Keep the three tables | Nothing to build | Looks like a list, and the machine is three small percentages |
| A grid of equal cards with a small chart in each | Looks like a dashboard at once | Nothing leads, and most of the charts would be decoration |
| **One live chart of the machine, then places to go, each in its own shape** | One thing leads, and everything on it is read from the machine | Reads the machine every few seconds while you look |

## Decision

- **The machine comes first.** One line shows its processor over the last five minutes. Beside it are memory, disk and network. Point at the line to read any moment of it. Cartapel's machine page shows the same four things, and Fredy's start page gives every section a shape of its own 🟡.
- **"Processor" is how busy it really is.** Before, the page showed the load average and called it CPU, so a busy moment could say 100% while half the processor was free. The rows of connected servers still show the load, and call it load.
- **Reading stops when you look away.** It runs only while the window is on screen and the start page of that machine is in front. The line has a gap for the time in between.
- **No reading, no panel.** Servers that are not Linux have no panel, and no made-up figures.
- **A server you are not connected to has the same panel** with its address, when you last used it, where it is listed and how many tabs wait for it. Old readings are not kept, so none are shown.
- **Servers and running apps have two lines** and stand side by side. A connected server shows its load, memory and number of apps, or its disk in red once that is 90% full. A server that did not connect says why, in full. A running app shows how much memory it holds and how long it has been up.
- **Recent pages are tiles,** as in other browsers. Pages that only check whether you are a robot are left out, also the ones saved earlier.

This replaces what ADR-0010 says about running apps and recent pages on the start page. Its other decisions stay: one colour for each space, no glass and no pictures of your apps on the start page, and rows in the windows and panels.

## Consequences

- Good: the chart changes in place, so the page, the scroll and the keyboard stay where they were 🟢
- Good: a server is read over the connection it already has 🟢
- Bad: on a Mac, two small programs start every three seconds while you look at the page.
- Bad: the first minute shows a short line. The chart starts at one minute and widens to five.
- Bad: servers that run macOS or BSD show no figures yet.
- **To undo:** the change is in `app/ui/machine.js`, `app/ui/home.js`, `app/ui/style.css`, `core/pulse.mjs`, `core/apps.mjs`, `core/health.mjs`, `app/history.mjs`, `Space.look()` in `app/server.mjs`, and the start page's part of `app/main.mjs`.

## Links

[ADR-0007](0007-one-colour-for-a-space-everywhere.md), [ADR-0010](0010-rows-instead-of-cards.md)
