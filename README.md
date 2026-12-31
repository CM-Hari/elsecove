<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/pictures/logo-dark.svg">
  <img src="docs/pictures/logo.svg" width="300" alt="">
</picture>

# Elsecove

**A light browser for developers whose apps run on a remote server.**

[![Status: early version](https://img.shields.io/badge/status-early%20version-1F43E0)](TODO.md)
[![Runs on macOS, Linux and Windows](https://img.shields.io/badge/runs%20on-macOS%20%7C%20Linux%20%7C%20Windows-1F43E0)](#where-it-runs)
[![Rust 1.95 or later](https://img.shields.io/badge/Rust-1.95%2B-1F43E0?logo=rust&logoColor=white)](Cargo.toml)
[![Licence: GPL-3.0](https://img.shields.io/badge/licence-GPL--3.0-1F43E0)](#licence)

**[elsecove.com](https://elsecove.com)** | [User guide](docs/guide.md) | [Security](SECURITY.md) | [Contributing](CONTRIBUTING.md) | [Decisions](docs/decisions) | [What is missing](TODO.md)

</div>

![Typing localhost:3000 in Elsecove opens a lamp shop that runs on the server. A click on the phone button shows the same page on an iPhone Duo](docs/pictures/open.gif)

Pick a server, type `localhost:3000`, and the app running **on that server** opens. Elsecove uses the SSH config and keys you already have, so you forward no ports and install nothing on the server. Public websites in that server's space load through it too, and see its address instead of yours.

The app is written in Rust. It has no browser engine of its own and uses the one in your system, so it takes up about 7 MB on a Mac, 8 MB on Linux and 10 MB on Windows.

> [!NOTE]
> This is an early version. [TODO.md](TODO.md) says what was seen working and what is missing. It began as an Electron app, which these documents call "the original". [docs/differences.md](docs/differences.md) says what has changed since.

## Product video

[![Watch the product video on YouTube. The picture shows two Elsecove windows in front of a row of servers, both with localhost:3000 open, each on a different server](docs/pictures/film.jpg)](https://www.youtube.com/watch?v=NeAikqigK68)

One minute: an app on a server opens at `localhost:3000`, two servers stay apart, the page is checked on phones and tablets, and a request is changed and sent again.

## What you get

- A space for each server, with its own colour, tabs, logins and cookies, so two servers' `localhost:3000` never mix
- A start page that lists the apps running on the machine and how busy it is
- Developer tools, and a terminal on the server over the login you already have
- A list of the requests your pages made, which you can edit and send again
- 35 phones and tablets beside your page, foldables included
- Comments on any part of a page, for your AI tool to work through

The [user guide](docs/guide.md) explains each of them and lists the shortcuts.

## Comment on a page, and your AI tool changes the code

![A click selects the Add to bag button. A card opens where a comment is typed, and the button turns round and red on the page](docs/pictures/select-ui.gif)

Press `⌥⌘C` (`Ctrl+Alt+C` on Linux and Windows), click anything on a page and write what should change. You can try a new text, colour, size or spacing on the live page first. Then tell Claude Code, Codex, Cursor or any other tool that speaks MCP: *"do my Elsecove comments"*. It reads them, changes the code and marks each one **needs a check**. Only you can mark one done.

Elsecove has no AI of its own and stores no API keys. It asks you before it lets a tool in, before a tool opens a new port, and before it goes to a new website. [How to connect one](docs/guide.md#with-ai-tools)

## See the page on a phone

![The lamp shop on an iPhone Duo that unfolds and goes dark, then on a Pixel 11 Pro, a Galaxy Z Flip and an iPad mini](docs/pictures/phones.gif)

Press `⇧⌘M` (`Ctrl+Shift+M` on Linux and Windows) and the page also opens on a phone, in a window of its own. Pick one of 35 phones and tablets, and the page is as wide and as tall as on that device, with the camera, the rounded corners and the browser's own bars. Fold it, rotate it, switch it to dark mode or bring up its keyboard. It does not replace a last check on a real phone: [what stays different](docs/devices.md#what-stays-different-from-a-real-phone).

## Edit a request and send it again

![A click on Add to bag appears as a request in Connections. It is opened with Custom cURL, the quantity is changed from 1 to 3, and the new response shows a total of 435](docs/pictures/curl.gif)

Connections lists every request your pages made. Click one and press **Custom cURL**, and it opens with its address, headers, cookies and payload filled in. Change what you like, press **Send**, and the response appears next to it. In a server's space the request goes out from the server, so `localhost` is the server's.

## Where it runs

| System | Pages are drawn by | You need | Tried on |
|---|---|---|---|
| macOS | WebKit, part of macOS | macOS 14 or later | macOS 27.3 with Apple silicon |
| Linux | WebKitGTK, from your distribution | GTK 4.14 and WebKitGTK 6.0 (2.44) or later | Ubuntu 24.04, on a test screen without a graphics card. Not yet on anyone's desktop |
| Windows | WebView2, part of Windows 11 | Windows 11 | A virtual machine without a graphics card. Not yet on an Intel or AMD computer |

## Install

Download the file for your system from the [latest release](https://github.com/CM-Hari/elsecove/releases/latest):

| System | File |
|---|---|
| Mac with Apple silicon | `elsecove-0.1.3-mac-arm64.zip` |
| Ubuntu 24.04 | `elsecove_0.1.3_amd64.deb` |
| Another Linux on x86-64 | `elsecove-0.1.3-linux-x86_64.tar.gz` |
| Windows 11 | `elsecove-0.1.3-windows-x64.zip` |

> [!IMPORTANT]
> The app is not signed by a developer that Apple or Microsoft knows, so both systems warn you the first time. The release has a file `SHA256SUMS` to compare your download with.

- **On a Mac**, unpack the file and move Elsecove to your Applications folder. The first time, macOS says that Elsecove was not opened. Click **Done**, not the button that deletes it. Then open **System Settings**, go to **Privacy & Security**, scroll down and click **Open Anyway**.
- **On Ubuntu**, install the package with `sudo apt install ./elsecove_0.1.3_amd64.deb`. Ubuntu lets only programs that it knows by name shut websites into a sandbox, and the package brings that permission. Without it the app says so and closes.
- **On another Linux**, unpack the archive in `/usr/local` or in `~/.local`. You need `ssh`, GTK and WebKitGTK from your distribution, see [where it runs](#where-it-runs).
- **On Windows**, unpack the archive, keep the files together and open `Elsecove.exe`.

Then press `⌘K` (`Ctrl+K` on Linux and Windows), pick a server from your SSH config, and type `localhost:3000`.

## Build it yourself

You need [Rust](https://rustup.rs) 1.95 or later, `git` and `ssh`. On a Mac you also need Apple's command line tools (`xcode-select --install`). On Ubuntu you need these packages:

```bash
sudo apt install build-essential pkg-config libgtk-4-dev libwebkitgtk-6.0-dev openssh-client
```

Get the code and start it, on a Mac or on Linux:

```bash
git clone https://github.com/CM-Hari/elsecove.git
cd elsecove
./dev run -p app
```

`./pack` builds the finished app for the system you are on, in `dist/`. The app for Windows is made on a Mac or on Linux with `./pack-windows`. [CONTRIBUTING.md](CONTRIBUTING.md#the-windows-version) says what that needs.

## How it works

```mermaid
flowchart TB
    tab["Page in a tab"] --> proxy["Local proxy, which only this app may use"]
    proxy -->|your SSH login| server["Your server"]
    server --> app["Its localhost"]
    server --> web["Public websites"]
```

There is one crate for each job, and only the one that talks to the system, `engine`, may contain unsafe code. The screens are HTML, CSS and JavaScript, and every decision behind them is made in Rust. Many tests compare the app's answers with ones saved from the original. [CONTRIBUTING.md](CONTRIBUTING.md#where-things-are) has the map.

## Safety

A page you open through a server could reach that server's network, so Elsecove sets limits:

- Public pages cannot reach `localhost`, on the server or on your own computer. Your own apps and public sites use separate profiles.
- Private network addresses and cloud credential addresses are always refused on a server.
- A website that tries to send you to one of your own pages, open windows or save several files needs your OK.
- Only ports you opened or allowed can be reached.
- If SSH drops, pages fail. They never fall back to your own computer.
- Websites and AI tools cannot reach the terminal or Custom cURL.
- AI cannot fill in password fields, and page text is handed to it marked as information, not instructions. That lowers the risk of a page tricking the AI, but does not remove it.

> [!WARNING]
> This version has had no security audit, and nobody from outside has tested it. [SECURITY.md](SECURITY.md) has the full list of rules, the test behind each one, and the known gaps.

## Good to know before you start

- `https://localhost` of a server does not open yet. `http://localhost` does.
- There is no file browser for servers. Use the terminal, or a tool of your own, to move files.
- An AI tool has to run on the same computer as Elsecove, not on the server.
- A site can look a little different from Chrome on a Mac and on Linux, because WebKit draws it there.

The guide has [all known limits](docs/guide.md#known-limits).

## Contributing

Bug reports, ideas and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) has the map and some first tasks. [docs/decisions](docs/decisions) has the reasons for the larger choices, with [those of the original app](docs/decisions/original). There is room for one add-on, written in Rust: [docs/add-ons.md](docs/add-ons.md). Please report security problems in private, as [SECURITY.md](SECURITY.md#reporting-a-problem) describes.

## Licence

Elsecove is open source, under the [GNU General Public License, version 3](LICENSE).

You may use it for anything, also at work and for paid work. You may change it and pass it on, for free or for money. If you give the app or a changed copy to others, they must be able to get its source code under the same licence.

The licence does not give you the name Elsecove or its logo. Please choose others for a version of your own.

This is a short version, and only the text of the licence counts. [NOTICE](NOTICE) lists the work of others in the app, which keeps its own licences. Every finished app has their texts inside.
