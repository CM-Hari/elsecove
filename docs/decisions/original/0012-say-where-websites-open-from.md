# ADR-0012: Say where websites open from, and let your own spaces use a server

**Date:** 2026-12-27
**Status:** Accepted
**Deciders:** Elsecove maintainers
**Technical story:** A server's space already sent every website through that server. Spaces on this computer do not, and nothing on the screen said which of the two you were in. It was easy to believe that a website saw the server while it saw your own computer.

Evidence marks: 🟢 tested here, 🟡 read in documentation or seen in another product, 🔴 assumed.

## Options

| Option | For | Against |
|---|---|---|
| Only say where websites open from | Small, and it clears up the mistake | Whoever wants every website to see the server has to remember to open its space |
| Send everything through a server as soon as one is connected | Nothing to choose | Your router and devices at home stop opening without a word, and with two servers it is a guess which one is meant |
| A choice for each space | The most freedom | Spaces on this computer share their logins, so one login would show up from two places |
| **Say it, and add one setting for all spaces on this computer, off at first** | One sentence explains it, and nobody is surprised | One setting for all of them |

## Decision

- **The way out has a name on the screen.** It stands beside the space's name and in the start page's search field, and in the address bar while the sidebar is collapsed.
- **Closing the Servers window early is answered.** Once the server is connected, a message says that you are still where you were. It stays until you go there or close it.
- **Open websites from** is in the menu of every space on this computer. It lists this computer and your servers.
- **It connects first and changes afterwards.** If the login fails, everything stays as it was.
- **It fails closed.** While the chosen server is not connected, those spaces have a way out that leads nowhere. After a start nothing connects by itself: the first website you open asks for the login.
- **`localhost` does not change sides.** It is still this computer's. What a local page loads from the internet goes through the server.
- **Websites sign in to the server's proxy as public pages,** never as your apps, so they do not get closer to the server than any other website.
- **Early name lookups are off everywhere.** Chromium looked up the names of links on this computer, also for pages that came through a server 🟢.

## Consequences

- Good: in Chromium's own network log, nothing left this computer except through the server, in a server's space and in your own 🟢. The same test fails on the code from before this change, because of the early lookups 🟢.
- Good: with SSH killed, disconnected or not yet connected, pages wait or fail 🟢
- Bad: with the setting on, your router, devices at home and names from the hosts file do not open in your own spaces.
- Bad: some websites trust the addresses of servers less, and ask more often whether you are human 🟡.
- Bad: changing the setting cuts what is under way. A video call that is running keeps its old way until its page is loaded again 🟢.
- Bad: the name of a call's relay server is still looked up on this computer 🟢.
- Bad: without early lookups, the first click on a link to a new website can take a moment longer 🔴.
- Not tested: a server on another network, and what happens after your computer wakes up. The tests use an SSH server on the same computer.
- **To undo:** the setting is `Local.leave()` in `app/server.mjs`, the part "where the pages of your own spaces leave from" in `app/main.mjs`, `calls()` in `app/tab.mjs`, `wayOut` in `app/requests.mjs`, and `shut()` in `app/agent.mjs`. The early lookups are one line at the top of `app/main.mjs`.

## Links

[ADR-0007](0007-one-colour-for-a-space-everywhere.md), [ADR-0011](0011-the-start-page-shows-the-machine.md)
