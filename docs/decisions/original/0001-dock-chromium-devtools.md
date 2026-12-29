# ADR-0001: Dock Chromium's own developer tools

**Date:** 2026-12-25
**Status:** Accepted
**Deciders:** Elsecove maintainers
**Technical story:** Developers want the console, the elements and all traffic in the browser's own window.

Evidence marks: 🟢 tested here, 🟡 read in source code or documentation, 🔴 assumed.

## Context

Debugging an app should not need a second window. The request was for something like Chrome's console, with traffic in both directions.

## What mattered

- Everything developers know from Chrome should work.
- Little to maintain. This is a small open-source project.
- Websites and AI tools must gain nothing from it.

## Options

| Option | For | Against | Effort over three years |
|---|---|---|---|
| Do nothing: a separate DevTools window | Free | It is what the request wanted to avoid | None |
| **Dock Chromium's DevTools in the panel** | Every tool, always current 🟢 | Relies on a little-used Electron feature 🟢 | Days, then a check at each Electron update 🔴 |
| Build a console | Full control | Never catches up with Chromium | Months, then constant work 🔴 |

## Decision

Dock Chromium's DevTools in its own view, made new each time it opens, because a reused view stays empty 🟢. Beside it, a small **Connections** pane shows what DevTools cannot: requests made before it was opened, why the proxy stopped a request, and which programs on the machine are listening or connected.

## Consequences

- Good: the first request is always visible, on this computer or the server 🟢.
- Bad: requests from *other* clients, such as webhooks, show as connections, not contents. Showing contents needs a relay in front of the app. Left for later.
- Bad: an Electron update could break docking. A test opens, moves and closes it on every run.
- **To undo:** delete the dock and open DevTools in a window. One day 🔴.

## Links

[Security](../../../SECURITY.md)
