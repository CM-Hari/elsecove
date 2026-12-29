<div align="center">

<img src="icon/icon.png" width="96" alt="">

# Elsecove

**A light browser for developers whose apps run on a remote server.**

[![Status: early version](https://img.shields.io/badge/status-early%20version-0b5fa8)](TODO.md)
[![Runs on macOS, Linux and Windows](https://img.shields.io/badge/runs%20on-macOS%20%7C%20Linux%20%7C%20Windows-0b5fa8)](#where-it-runs)
[![Rust 1.95 or later](https://img.shields.io/badge/Rust-1.95%2B-0b5fa8?logo=rust&logoColor=white)](Cargo.toml)
[![Licence: PolyForm Noncommercial 1.0.0](https://img.shields.io/badge/licence-PolyForm%20Noncommercial%201.0.0-0b5fa8)](#licence)

[User guide](docs/guide.md) | [Security](SECURITY.md) | [Contributing](CONTRIBUTING.md) | [Decisions](docs/decisions) | [What is missing](TODO.md)

</div>

![Elsecove showing localhost:3000 of a server, with the same page on a phone beside it](docs/pictures/app.png)

Pick a server, type `localhost:3000`, and you see the app running **on that server**. There are no ports to forward and nothing to install there: Elsecove uses the SSH config and keys you already have. In that server's space, public websites load through it too, so they see its address, not yours.

The app is written in Rust and ships no browser engine: pages are drawn by the engine of your system. The finished app is about 7 MB on a Mac and 10 MB on Windows.

> [!NOTE]
> This is an early version. [TODO.md](TODO.md) says what was seen working and what is missing. It began as an Electron app, which these documents call "the original". [docs/differences.md](docs/differences.md) says what has changed since.

## What you get

- A space for each server, with its own colour, tabs, logins and cookies, so two servers' `localhost:3000` never mix
- A start page that lists the apps running on the machine and how busy it is
- Developer tools, and a terminal on the server over the login you already have
- A list of the requests your pages made, and any of them again as an editable cURL request
- 35 phones and tablets beside your page, foldables included
- Comments on any part of a page, which your AI tool reads and works through

The [user guide](docs/guide.md) explains each of them, with the shortcuts.

## Point at it, and your AI tool changes the code

![A button is selected on the page, with a card beside it to try changes and write a comment](docs/pictures/select-ui.png)

Press `⌥⌘C` (`Ctrl+Alt+C` on Linux and Windows), click anything on a page and write what should change. You can try a new text, colour, size or spacing on the live page first. Then tell Claude Code, Codex, Cursor or any other tool that speaks MCP: *"do my Elsecove comments"*. It reads them, changes the code and marks each one **needs a check**. Only you can mark one done.

Elsecove has no AI of its own and stores no API keys. It asks you before it lets a tool in, before a tool opens a new port, and before it goes to a new website. [How to connect one](docs/guide.md#with-ai-tools)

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
| Mac with Apple silicon | `elsecove-0.1.0-mac-arm64.zip` |
| Ubuntu 24.04 | `elsecove_0.1.0_amd64.deb` |
| Another Linux on x86-64 | `elsecove-0.1.0-linux-x86_64.tar.gz` |
| Windows 11 | `elsecove-0.1.0-windows-x64.zip` |

> [!IMPORTANT]
> The app is not signed by a developer that Apple or Microsoft knows, so both systems warn you the first time. The release has a file `SHA256SUMS` to compare your download with.

- **On a Mac**, unpack the file and move Elsecove to your Applications folder. The first time, macOS refuses to open it. Open **System Settings**, then **Privacy & Security**, scroll down and click **Open Anyway**.
- **On Ubuntu**, install the package with `sudo apt install ./elsecove_0.1.0_amd64.deb`. Ubuntu lets only programs that it knows by name shut websites into a sandbox, and the package brings that permission. Without it the app says so and closes.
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

There is one crate for each job, and only the one that talks to the system, `engine`, may contain unsafe code. The screens are HTML, CSS and JavaScript, and every decision behind them is made in Rust. Many tests compare a function's answers with answers saved from the original app. [CONTRIBUTING.md](CONTRIBUTING.md#where-things-are) has the map.

## Safety

Browsing from inside a server's network is powerful, so Elsecove limits it:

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

The code is open to read, change and share, but **not for commercial use**. It is under the [PolyForm Noncommercial License 1.0.0](LICENSE).

- **Free:** any noncommercial use, such as hobby projects, study and research. Charities, schools, public research and government offices may use it too.
- **Not allowed without permission:** any commercial use. That includes selling the app or a changed copy, putting its code into a product or service, and using it for paid work.
- **For commercial use, ask first.** Open an issue called "Commercial licence" and say what you want to do.

This is called "source available". It is not an open-source licence, because those have to allow commercial use. This is a short version, and only the text of the licence counts. [NOTICE](NOTICE) lists the work of others in the app, which keeps its own licences. Every finished app has their texts inside.
