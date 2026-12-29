# ADR-0010: Show servers, apps and requests as rows, not cards

**Date:** 2026-12-26
**Status:** Accepted. The start page's running apps and recent pages changed in [ADR-0011](0011-the-start-page-shows-the-machine.md).
**Deciders:** Elsecove maintainers
**Technical story:** The interface worked, but many parts looked like a template: tinted cards with pictures, pills, meters, a banner, rows that flew in one after another. A server's card showed its address only in a tooltip, so two servers with similar names looked the same.

Evidence marks: 🟢 tested here, 🟡 read in documentation or seen in another product, 🔴 assumed.

## What people need to see

Elsecove is for developers whose apps run on another machine. They compare things: which server, which port, which request failed. Comparing needs the same fact in the same place on every line. Logchef, Tessera, LabTether and Rootprint show servers and requests as tables for this reason, and so does Firefox's own request list 🟡.

## Options

| Option | For | Against |
|---|---|---|
| Keep the cards, remove the decoration | Smallest change | The same fact is in a different place on every card |
| **Rows with named columns, one height everywhere** | Easy to compare, room for the address, works with the keyboard | Less to look at when there is only one server |
| Let each person choose between cards and rows | Suits everybody | Two of everything to build and test |

## Decision

- **Servers, running apps, recent pages, requests and connected tools are rows** with a hairline between them. The first column starts on the same line as the title above it.
- **A server's dot says whether you are connected:** filled when you are, hollow when you are not, turning while it connects. Words say it too, in the row and for screen readers.
- **What a click does appears where the status was,** when you point at the row or reach it with the keyboard.
- **Comments are grouped by what happens next,** with the ones that wait for you first.
- **The AI tools window shows the command** you are about to copy.
- **The start page keeps no pictures of your apps.** They were small, often out of date, and the app had to photograph pages in the background to have them.

The colours, the icons, the type and one colour for each space stay as they were ([ADR-0007](0007-one-colour-for-a-space-everywhere.md)).

## Consequences

- Good: text is at least 4.5 to 1 against what is behind it on every screen measured, light and dark, hints in fields included 🟢
- Good: no pictures of your apps are stored, and older ones go at the next save.
- Learned: photographing a page also kept it drawn while other windows covered Elsecove. Without that, an AI tool's click said it had worked and never arrived, because macOS does not draw a covered window. `Tab.drawn()` now makes sure of it before each click and key 🟢.
- Good: the first start asks for a server in the table itself, so there is one screen to learn.
- Bad: a start page with one server looks bare.
- Bad: at small sizes the address and the folder are left out of the rows. They are still in the Servers window and in the tooltip.
- **To undo:** the change is in `app/ui/`, `app/history.mjs`, `Tab.drawn()` in `app/tab.mjs` and `app/agent.mjs`, and the start page's part of `app/main.mjs`.

## Links

[ADR-0007](0007-one-colour-for-a-space-everywhere.md)
