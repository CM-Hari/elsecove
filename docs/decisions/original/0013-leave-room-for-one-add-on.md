# ADR-0013: Leave room for one add-on

**Date:** 2026-12-27
**Status:** Accepted
**Deciders:** Elsecove maintainers
**Technical story:** Some people want more than a browser for a server, such as a view of its files or its services. Building all of it in would make the app heavy for everybody else, and larger to keep safe.

Evidence marks: 🟢 tested here, 🔴 assumed.

## Options

| Option | For | Against |
|---|---|---|
| Build everything in | One thing to install | Heavier, and more to look after and to attack |
| A full system for extensions, with a list and permissions | Many people can add things | A lot of work before anybody has asked for it 🔴 |
| **Room for one add-on, in a folder beside the app** | Small, and the app does not change without it | One at a time, and it has all the rights of the app |

## Decision

- **The app looks once, when it starts,** for `extra/index.mjs`. A finished app looks only inside itself.
- **Without an add-on there is no trace of one:** no button, no menu item and no empty space 🟢.
- **An add-on gets one view for each connected server,** in front of its tabs. It cannot serve a page under the name of one of ours, and no website can read its pages 🟢.
- **An add-on that fails to load is left out,** with a line in the log, and the app starts without it.

## Consequences

- Good: the app stays small, and what an add-on does is its own business.
- Bad: there is no wall between an add-on and the app. Whoever installs one has to trust it.
- Bad: the connection between them can change between versions.
- **To undo:** remove `app/extra.mjs`, `serve` and `answer` in `app/pages.mjs`, and the lines that mention `extra` in `app/main.mjs` and `app/ui/`.

## Links

[How to write one](../../add-ons.md), [Security](../../../SECURITY.md)
