# Contributing

Bug reports, ideas, documents and code are all welcome. You do not need to know the whole app: each crate can be built and tested by itself.

## Start

You need [Rust](https://rustup.rs) 1.95 or later, `ssh`, and a Mac with Apple's command line tools or Linux with GTK and WebKitGTK. The [README](README.md#build-it-yourself) has the details.

```bash
./dev run -p app
./dev test
```

`./dev` is `cargo`, with one addition: when there is a Rust toolchain in `.toolchain`, it uses that one.

## Where things are

| Crate | What it does | Knows the system |
|---|---|---|
| `base` | The interface for a machine: a server, or this computer | No |
| `link` | Logs in with the system's own `ssh`, or by itself on Windows, keeps the connection, finds names on the server | A little |
| `gate` | Decides which page may reach what, and is the proxy that pages use | No |
| `facts` | Which apps run on a machine and how busy it is | A little |
| `tools` | Phones and foldables, tools for AI programs, hiding secrets, cURL, typed addresses | No |
| `engine` | Windows, pages, menus and files. `src/mac`, `src/linux` and `src/windows` offer the same names, `src/common.rs` holds what they share. The only crate that may contain `unsafe` | Yes |
| `app` | Puts it all together: tabs, spaces, panels | A little |

What the app can do is in the [user guide](docs/guide.md). The screens in `screens/` are HTML, CSS and JavaScript. They come from the original app, and all decisions behind them are made in Rust. [What they ask for and hear back](docs/port/screens.md) is written down.

There is room for one add-on, which is a crate of its own: [how to write one](docs/add-ons.md), with a small working example in `crates/app/examples/sample.rs`.

## Good first tasks

- Use the app on a real Linux desktop, best with Wayland and a graphics card, or on a Windows computer with an Intel or AMD processor, and say what looks or feels wrong.
- Add a phone to `crates/tools`, with its size, corners and cut-outs.
- Try a site that you use every day, and report what looks different from Safari.
- Pick a box without a tick in [TODO.md](TODO.md) and ask in an issue how to begin.

A larger one that would change what this project can be: an engine made with [Servo](https://servo.org). [Decision 1](docs/decisions/0001-use-the-macs-own-webkit.md) says what it has to do.

## Try the app without a window

`./try` does a list of actions out of sight, with settings of its own, and saves pictures:

```bash
./dev build -p app
./try /tmp/first '[["go","example.com"],["wait",2000],["state"]]'
```

## The Windows version

It is built on a Mac or on Linux with Rust and [llvm-mingw](https://github.com/mstorsjo/llvm-mingw), a free compiler for Windows. You need two things:

- llvm-mingw for your system (the `ucrt` archive), unpacked as `.toolchain/windows/llvm`
- Rust's own files for Windows: `rustup target add x86_64-pc-windows-gnullvm`

```bash
./pack-windows
```

This makes `dist/elsecove-0.1.3-windows-x64.zip`. [Decision 4](docs/decisions/0004-webview2-on-windows.md) says why it uses WebView2 and does SSH by itself.

## What a change should keep

- **Nothing is installed on the server.** Everything goes over SSH, with the config and keys people already have.
- **The rules in [SECURITY.md](SECURITY.md).** If you change a rule, change its test and its line in the same pull request. Those without a test are a good place to start.
- **The same as the original.** Where a function comes from the original, `tests/golden` holds the original's answers. If yours differ on purpose, say so in the crate's README.
- **Nothing unsafe outside `engine`.** The compiler checks this.
- **Calls that Apple does not document** are looked for before they are used, and the app says what is missing.
- **Few dependencies.** Think twice before you add one, and look at its licence. After any change to `Cargo.lock`, run `node docs/licences/make.mjs`: it collects the licence texts that go into the finished apps.
- **Plain words.** Texts in the app are short and say what happens.
- **The name in one place:** `[workspace.metadata.product]` in `Cargo.toml`.
- **The icon in all its forms:** the pictures in `icon/`. After a change for the Mac, run `icon/make-mac` with Xcode.

## Before you send it

```bash
./dev fmt --all
./dev clippy --workspace --all-targets
./dev test
```

If you changed the AI connection, the add-on, the engine, the welcome or what opens over a page, run the app itself too. The six tests need a folder that does not exist yet, and none touches a real server. On a Mac you see no window. On Linux they need a screen, which can be a hidden one (`xvfb-run`):

```bash
node crates/app/tests/ai.mjs /tmp/ai-check
node crates/app/tests/extra.mjs /tmp/add-on-check
node crates/app/tests/windows.mjs /tmp/windows-check
node crates/app/tests/calls.mjs /tmp/calls-check
node crates/app/tests/front.mjs /tmp/front-check
node crates/app/tests/welcome.mjs /tmp/welcome-check
```

Add a test that fails without your change, and say what a person would notice. If you used an AI tool, that is fine. You are still the one who has read the change and answers for it.

For something large, open an issue first. [docs/decisions](docs/decisions) holds the reasons for the bigger choices.

## Making a release

1. Set the version in `Cargo.toml`, and in the file names in the [README](README.md#install). Write what is new in [CHANGELOG.md](CHANGELOG.md).
2. Do everything in [Before you send it](#before-you-send-it), on every system the release is for, and `node docs/licences/make.mjs --check`.
3. Build with `./pack` on a Mac and on Linux (`pack-linux.Dockerfile` describes a machine for that), and with `./pack-windows`. Pack the Mac app with `ditto -c -k --keepParent`, because other tools can break its signature.
4. Try each file as a new user would, then tag the commit it was built from.

## Your change and the licence

The app is under the [GNU General Public License, version 3](LICENSE). By sending a change you say three things:

- You wrote it, or you may pass it on.
- It may be published under this licence.
- The owner of Elsecove, who is named in [NOTICE](NOTICE), may also use it, change it and pass it on under other licences, including commercial ones, for example in a closed and paid product. This permission counts everywhere, lasts as long as the copyright, costs nothing, covers patents you hold on the change, cannot be taken back, and can be handed on to others.

You keep the copyright of your work. If you do not agree, please open an issue with your idea instead.

## Be kind

Talk about the work, not the person. Assume that others mean well, and say so when you were wrong. The maintainers may remove comments and block people who make this a bad place to be.

## Security problems

Please do not open a public issue. [SECURITY.md](SECURITY.md) says how to report one.
