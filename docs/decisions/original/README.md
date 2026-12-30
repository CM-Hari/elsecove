# Decisions from the original app

The Electron version, which came first, wrote down 13 decisions. They are kept here word for word, because most of them still explain why things look and work as they do. Only the links were changed, and one word about the licence, which is a different one now. File names in them, such as `app/main.mjs`, and what they call "tested here" belong to that version.

| Decision | In the Rust version |
|---|---|
| [1. Dock Chromium's developer tools](0001-dock-chromium-devtools.md) | **Replaced.** WebKit's Web Inspector sits in the same place: [decision 1](../0001-use-the-macs-own-webkit.md). Connections stays as it was |
| [2. A terminal that only the keyboard can reach](0002-terminal-in-its-own-view.md) | Holds. The shells are opened by the `portable-pty` crate instead of `node-pty` |
| [3. Comments for any AI tool, no AI of our own](0003-comments-over-mcp-no-built-in-ai.md) | Holds. A clear pane over the page does the pointing, because Chromium's picker is not there. The page still gets no click |
| [4. Edit a request and send it again](0004-send-requests-again.md) | Holds, without the button in the developer tools' Network tab |
| [5. Draw the phone around the live page](0005-draw-the-device-around-the-page.md) | The drawing holds. The page is a view of its own on top of it, not a `<webview>`, and WebKit draws it |
| [6. Give the phone its own window](0006-give-the-phone-its-own-window.md) | Holds. On Linux the phone cannot stay above other windows by itself: [differences](../../differences.md#on-linux) |
| [7. One colour for a space, everywhere](0007-one-colour-for-a-space-everywhere.md) | Holds |
| [8. Judge a request by who is asking](0008-who-is-asking.md) | Holds. The rules are compared with answers saved from the original |
| [9. Everything that arrives was made by somebody](0009-everything-that-arrives-was-made-by-somebody.md) | Holds for names, addresses and sizes. The parts about sheets, PDFs and archives are not in this app |
| [10. Rows instead of cards](0010-rows-instead-of-cards.md) | Holds |
| [11. The start page shows the machine](0011-the-start-page-shows-the-machine.md) | Holds |
| [12. Say where websites open from](0012-say-where-websites-open-from.md) | Holds. Video calls are off for pages that go through a server, where the original let some through. Nobody has checked early name lookups: [known gaps](../../../SECURITY.md#known-gaps) |
| [13. Leave room for one add-on](0013-leave-room-for-one-add-on.md) | Changed. An add-on is built into the app and not loaded from a folder: [add-ons](../../add-ons.md) |

The decisions made for the Rust version are [one folder up](..).
