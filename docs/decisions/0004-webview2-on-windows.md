# 4. WebView2 and an SSH of our own on Windows

**Decided 28 December 2026.** Tested on Windows 11 for Arm in a virtual machine without a graphics card, with the same x64 program that Intel and AMD computers get.

## The choice
- The Windows version draws pages with WebView2, the engine that comes with Windows 11. It is Microsoft's and is built from Chromium. Nothing of it is shipped except a small library (160 KB) that finds it.
- `crates/engine/src/windows` offers the same names as `src/mac` and `src/linux`. Its windows, menus and drawing are made with Windows' own calls, so the app looks the same there.
- There is no WebKit for Windows that a program could rely on. Any other engine would have to be shipped with the app, which would make it large again.

This is the one place where the app stands on Chromium. The engine is a part of its own, so another one can take its place without a change to the rest.

## localhost
WebView2 sends localhost to a proxy when it is told to, so the Mac's detours from [decision 2](0002-localhost-through-the-proxy.md) are not needed. The rest of that decision holds: a proxy port for each profile, only this app may use it, and every answer carries a mark. The same check has to end with `GOOD`:

```
./dev run -p engine --example probe
```

## SSH
On a Mac and on Linux the app starts the system's `ssh` once and shares that login. The `ssh` that comes with Windows cannot share a login, so every connection of a page would have been a new one, with a new password question.

So on Windows the app makes the connection itself, with the Rust library `russh`. Windows' `ssh` still reads your config (`ssh -G`), and the app uses the same known servers, keys and agent. What this version cannot do is listed in [the crate's README](../../crates/link/README.md#on-windows).

## What had to be different
- **How pages talk to the app.** The usual way (`Runtime.addBinding`) only works in WebView2 while its debugging mode is on, and websites can notice that mode and take you for a robot. So our script keeps its messages in a queue in a world of its own, and the app keeps one question open that the next message answers.
- **Developer tools.** WebView2 opens them only in a window of their own. The app takes that window into the panel and cuts its title bar off.
- **Moving a window** has a loop of its own in Windows. It is started after the app's turn, or nothing else would get through until the mouse is let go.

## What it costs
- Three engines have to be changed whenever the interface between engine and app changes.
- Two ways to do SSH. The tests in `crates/link/tests/direct.rs` run the second one on a Mac and on Linux too.
- About 120 more crates, nearly all of them for SSH's ciphers.
- WebView2 updates itself, as Edge does. A new version can change something without a new version of the app.

## What was not chosen
- **Servo:** it is written in Rust and would fit best, but it would have to be shipped, and it cannot show every website yet.
- **PuTTY's tools or an `ssh` of our own beside the app:** one more program to ship and to keep safe.
- **Windows' `ssh` with a new login for each connection:** slow, and it would ask for a password again and again.
