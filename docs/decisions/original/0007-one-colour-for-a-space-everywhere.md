# ADR-0007: One colour for a space, everywhere

**Date:** 2026-12-25
**Status:** Accepted. The start page no longer uses the glass, see [ADR-0010](0010-rows-instead-of-cards.md).
**Deciders:** Elsecove maintainers
**Technical story:** The browser tinted all its greys and faded from one hue to another, while other parts were plain grey. Next to each other they looked like two products, and the fades looked generated.

Evidence marks: 🟢 tested here, 🟡 read in documentation, 🔴 assumed.

## Options

| Option | For | Against |
|---|---|---|
| Keep two settings and copy one into the other | Little work | Two controls for one thing |
| Draw the glass pictures again for each colour | Exact | Many megabytes, and only the colours we chose |
| **One formula for the accent, and pictures that take on any colour while they are shown** | Any colour, live, nothing to ship | Uses an SVG filter on the wallpaper |

## Decision

- **A space's colour is set in one place,** by clicking its name in the sidebar. The interface, the terminal and the phone window all follow at once.
- **Greys are plain, and there is one accent.** `app/look.css` holds the colours of the interface, the terminal and the phone window.
- **The glass was drawn in sea green, and `app/dye.js` turns it.** It works out a matrix that keeps greys, light and shade, and turns only the colour. One picture serves every phone.
- **No fades between hues.** The window is one flat tint. The rainbow under the Colour slider stays, because it shows what the slider does.
- **This computer is nearly grey, servers have colours.** So colour means that you are somewhere else.
- **Icons are lines from one set.** Spaces had emoji before.

## Consequences

- Good: all text keeps a contrast of at least 4.5 to 1 for every colour and strength, by day and by night 🟢
- Good: a new window only has to load `look.css` to fit in.
- Bad: pictures with colours of their own, such as an app's icon, do not follow the space. That is on purpose, so apps stay easy to tell apart.
