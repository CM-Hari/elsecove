# Changes

## 0.1.3 (31 December 2026)

A new install now starts with a welcome: a short film, which on the Mac plays over your whole screen, and four steps that connect to your server, find the app that runs there, show three keys, and set up your AI tool. It can be skipped at any time, and **Welcome to Elsecove** in the menu shows it again. It does not appear after an update.

## 0.1.2 (30 December 2026)

Elsecove is now open source, under the [GNU General Public License, version 3](https://github.com/CM-Hari/elsecove/blob/main/LICENSE). You may use it for anything, also at work. You may change it and pass it on, as long as the people who get it can also get its source code under the same licence.

Until 0.1.1 it was under the PolyForm Noncommercial License, which did not allow commercial use.

Nothing else in the app has changed since 0.1.1.

## 0.1.1 (30 December 2026)

Elsecove has a new logo and a new app icon: a hand-cut "e:" with a red and a blue dot. The blue icon with the address bar is gone, on the Mac, on Linux and on Windows. A Mac that shows dark or tinted icons gets a version of its own.

Nothing else in the app has changed since 0.1.0.

## 0.1.0 (29 December 2026)

The first release: a light browser for developers whose apps run on a remote server. Pick a server from your SSH config, type `localhost:3000`, and you see the app running on that server.

**What is in it**

- A space for each server, with its own tabs, logins and cookies
- A start page that lists the apps running on the machine and how busy it is
- Developer tools, and a terminal on the server
- Connections: the requests your pages made, and any of them again as an editable cURL request
- 35 phones and tablets beside your page, foldables included
- Select UI: click any part of a page, try a change and leave a comment
- A connection for AI tools that speak MCP, which read your comments and work through them

**Good to know**

- The app is not signed by a developer that Apple or Microsoft knows, so both systems warn you the first time. The [README](https://github.com/CM-Hari/elsecove#install) says how to open it.
- It has had no security audit.
- **Mac:** made for Apple silicon and macOS 14 or later, tried on macOS 27.3.
- **Linux:** tried on Ubuntu 24.04 on a test screen without a graphics card, not yet on a real desktop.
- **Windows:** tried on Windows 11 in a virtual machine, not yet on a computer with an Intel or AMD processor.
- `https://localhost` of a server does not open yet. `http://localhost` does.
- [All known limits](https://github.com/CM-Hari/elsecove/blob/main/docs/guide.md#known-limits)

This version was under the PolyForm Noncommercial License 1.0.0.
