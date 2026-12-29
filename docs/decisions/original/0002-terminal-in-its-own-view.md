# ADR-0002: A terminal that only the keyboard can reach

**Date:** 2026-12-25
**Status:** Accepted
**Deciders:** Elsecove maintainers
**Technical story:** Run commands on this computer or the connected server without leaving the browser.

Evidence marks: 🟢 tested here, 🟡 read in source code or documentation, 🔴 assumed.

## Context

A shell inside a browser is the most dangerous thing in it. Anything that can type into it can do whatever you can.

## What mattered

- No website, and no AI tool, may reach it.
- No second login for the server, and nothing to install there.

## Options

| Option | For | Against | Effort over three years |
|---|---|---|---|
| Do nothing: use another terminal app | No risk | It is what the request wanted to avoid | None |
| Terminal inside the main interface | Simple | One flaw in the interface becomes a shell 🟡 | Low, with the highest risk |
| **Its own view with its own message channel** | A flaw elsewhere does not reach it 🟢 | A second small page to look after | Low 🔴 |

For the server's shell: **the system's `ssh` over the login that is already open** 🟢, or a new channel written by hand on the same connection 🟡. The first needs no code of ours to speak the protocol. The research preferred the second, because it needs no extra process. It can replace the first later without changing anything you see.

## Decision

`xterm.js` in its own view, `node-pty` for the shells, and `ssh` over the open login for servers. AI tools get no access at all. They have their own shell, and its approval prompts must stay in charge.

## Consequences

- Good: a server shell opens without asking for anything again 🟢.
- Bad: `node-pty` is pinned to a beta (1.2.0-beta.19), because the stable version leaks file handles and ships a helper that cannot run on macOS 🟡. Move to 1.2.0 when it is out.
- Bad: the terminal's page has to allow inline styles, which `xterm.js` needs. It loads no website content, so this is acceptable.
- Bad: a shell ends when the connection drops. SSH cannot resume one.
- **To undo:** delete `app/terminal.mjs` and `app/term/`. Nothing else depends on them.

## Links

[Security](../../../SECURITY.md)
