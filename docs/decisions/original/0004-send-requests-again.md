# ADR-0004: Edit a request and send it again, inside the browser

**Date:** 2026-12-25
**Status:** Accepted
**Deciders:** Elsecove maintainers
**Technical story:** Click an API call, get it filled in with its headers, cookies and payload, change it, send it, and save the response.

Evidence marks: 🟢 tested here, 🟡 read in source code or documentation, 🔴 assumed.

## Context

Chromium's Network tab shows a request but cannot send a changed one. People copy it as cURL into a terminal or Postman. For an app on a server that fails twice: the login has to be copied out of the browser, and the terminal is on the wrong machine.

## Options

| Option | For | Against | Effort over three years |
|---|---|---|---|
| Do nothing, use "Copy as cURL" | Free | Wrong machine for `localhost`, no form, logins pasted around | None |
| Run the real `curl` on the server | Exactly curl | Needs curl there, and cookies would show in the server's list of running commands | Medium 🔴 |
| Send it from the page with `fetch` | Small | The page's own rules forbid changing Cookie, Origin and Referer | Low 🟡 |
| **Send it from the browser, over the space's own route** | Any header can change, and the server's rules still apply 🟢 | We own the editor | Medium 🔴 |

## Decision

Elsecove sends it through the same proxy as the space's pages. "Copy as cURL" gives the same request as a command.

- **Saved cookies are neither added nor changed.** What you see in the editor is what is sent 🟢. The network adds only what the connection itself needs, such as Host and the length.
- **Headers are added at the last step.** Given `Origin` or `Sec-Fetch-Mode` in the normal way, Chromium applies cross-site rules to the request, sends an OPTIONS first, or refuses it 🟢.
- **A short-lived pass gets it past the "which page is asking?" check**, because a typed `Origin` says nothing about who sent it. Every other rule still applies 🟢.
- **Redirects are not followed.** Following one could hand your cookies to another site. Using the new address drops cookies and logins if the site differs 🟢.
- **A port that is not allowed is opened for that one request**, not for your pages 🟢.
- **For the person only.** Requests carry logins, so no AI tool can list, read or send one 🟢.

## Consequences

- Good: works for `localhost` on the server with nothing to install.
- Good: long numbers are never rounded, because the form edits the text and not JavaScript values 🟢.
- Bad: request headers and payloads, with logins in them, are now held in memory: up to 400 requests and about 40 MB for each server. They are never written to disk, and **Clear** drops them.
- Bad: responses are read only while Connections is open, because reading them all the time would slow pages down 🔴. For earlier requests the Network tab still has them.
- Bad: the button inside the Network tab relies on Chromium's internal code, which can change with any Electron update. If it does, that button is missing, a test fails, and the one on the panel may need the same repair.
- Bad: files a request carried cannot be sent again.
- **To undo:** remove `app/requests.mjs` and `app/ui/curl.js`. Nothing is stored.

## Links

[Security](../../../SECURITY.md)
