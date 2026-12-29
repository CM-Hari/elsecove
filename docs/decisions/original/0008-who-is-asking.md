# ADR-0008: Judge a request by who is asking, and let hidden work rest

**Date:** 2026-12-25
**Status:** Accepted
**Deciders:** Elsecove maintainers
**Technical story:** A focused security review, done by one reader with Cloudflare's security-audit skill as its guide, found ways for a public website to reach apps on the person's own computer. Measuring the load afterwards showed that a quiet Elsecove started about 80 programs on a server every four seconds.

Evidence marks: 🟢 tested here, 🟡 read in documentation, 🔴 assumed.

## Part 1: who is asking

### What was wrong

The old rule looked at the page a request seemed to come from. Sandboxed frames, `data:` frames, WebSockets, workers and redirects name no page, or the wrong one, so they passed 🟢. Chromium's own Local Network Access checks do not cover Electron's pages, with or without its flags 🟢.

### Options

| Option | For | Against |
|---|---|---|
| Block every request to a private address | Simple | Breaks your own apps and your router's page |
| Rely on Chromium | Nothing to maintain | Does not work in Electron today |
| **Give every place a closeness, and never let a request go closer than its sender** | One rule for frames, workers and sockets | Elsecove has to look up names itself |

### Decision

- **Three places:** the internet, the network around this computer, and this computer. A page may call what is as close as itself or further away, never closer.
- **An unknown sender is refused.** So is a redirect that leads closer.
- **A name keeps the closest place it was ever seen at,** so a public name that later points to this computer gains nothing. Typing the address yourself starts it afresh.
- **Elsecove's own requests carry a random mark** that is checked and removed before anything is sent.
- **The same rule covers HTTPS on a server,** where the proxy cannot see which page is calling.
- `198.18.0.0/15` and `64:ff9b::/96` count as the internet, because VPN apps and mobile networks use them for ordinary sites.

## Part 2: hidden work rests

| What | Before | Now |
|---|---|---|
| Looking for running apps on a server, once | about 80 programs, 564 ms | 7 programs, 102 ms |
| Looking for running apps on a Mac, once | 434 ms | 169 ms |
| Six busy tabs behind a quiet page | 3.6% processor, 719 wake-ups a second | 0.2%, 33 |

Measured on one Mac and one Ubuntu 24.04 server 🟢. The commands were timed on the real server. Everything that causes load was measured on a pretend one.

- **Pages nobody sees slow down,** as in other browsers. The page an AI tool is working in stays awake for half a minute after its last action.
- **The start page looks for apps every four seconds,** about every sixteen once nothing has changed for a while, and not at all when you look elsewhere.
- **Commands use the login that is already open** instead of starting an `ssh` program for each one.
- **The interface redraws at most about thirty times a second,** and the disk is written only when something changed.

## Consequences

- Good: 19 ways for a website to reach a local app are tried in every test run, and none arrives 🟢
- Good: your own local pages keep their workers, frames and sockets 🟢
- Bad: a page in the background that must keep full speed, such as a game, now slows down.
- Bad: a very short gap remains between checking a name and connecting to it.

## Links

[SECURITY.md](../../../SECURITY.md)
