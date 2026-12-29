# ADR-0009: Treat everything that arrives as made by somebody else

**Date:** 2026-12-25
**Status:** Accepted
**Deciders:** Elsecove maintainers
**Technical story:** A full audit of the shipped code, with Cloudflare's security-audit skill, reported 81 findings: 1 high, 18 medium and 62 low. Fixing them turned up about a dozen more of the same kind.

Evidence marks: 🟢 tested here, 🟡 read in documentation, 🔴 assumed.

## What was wrong

The findings looked different and had one cause. Elsecove checked where something came from, then trusted what it said about itself: a folder's name, a file's size, a page's own title, the length a server gave for a packet.

The worst one: **Open in Terminal** typed the folder's name into your shell. A name can contain characters that act as pressed keys, so somebody else on the server could have made your shell run their command 🟢.

## Options

| Option | For | Against |
|---|---|---|
| Fix each finding where it is | Smallest change | The next name or size is trusted again |
| Read every document in a process of its own | A frozen file harms nothing else | Large change, slower to open, and names and addresses still need rules |
| **One rule for each kind of claim, used everywhere** | Few rules, each with a test | Some honest but extreme files are refused |

## Decision

- **Names** go through one file for display (`core/tell.mjs`) and one for commands (`core/quote.mjs`). A name that contains pressed keys is never typed.
- **Going closer to home asks.** A page may send a tab as far as it is itself, or further. The exceptions are a page this tab has already shown and a port you allowed, and only by opening it.
- **A click counts once.** A website gets one window or one file for it.
- **Sizes are measured, not believed.** This goes for packets, archives, pictures, sheets and lists.
- **Work has an end.** Formulas and Markdown stop after a set time and show what the file said, or plain text.
- **AI tools ask for each website,** whichever way they get there.

## Consequences

- Good: 33 ways for a website to reach a local app are tried in every run, 10 more for sending the tab there, and none gets through unasked 🟢
- Good: files built to freeze each reader are opened or refused in every run 🟢
- Bad: a sign-in page that sends its answer to your local app as a form now asks, and the form is lost.
- Bad: a sheet whose formulas take longer than a few seconds shows some saved answers instead of new ones.
- Bad: a PDF shows its first 5,000 pages only.

## What this audit does not say

The finding and the checking were done by the same kind of model, on one computer, without a container. Its optional steps were not all run, and no outside person has tested Elsecove.

## Links

[SECURITY.md](../../../SECURITY.md), [ADR-0008](0008-who-is-asking.md)
