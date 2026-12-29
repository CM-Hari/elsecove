# 3. On Linux, pages are drawn by WebKitGTK

**Decided 28 December 2026.** Tested on Ubuntu 24.04 with WebKitGTK 2.52.6, on a test screen without a graphics card.

## The choice
- The Linux version uses WebKitGTK 6.0 and GTK 4 from the distribution, called through their usual Rust crates. Nothing is shipped with the app.
- It is the same family of engine as on the Mac, so the screens, the phones and the scripts work without a second version.
- `crates/engine/src/linux` offers the same names as `src/mac`. What does not depend on the system is in `src/common.rs` and `src/rules.rs`. Everything above the engine is shared.

## localhost
WebKitGTK sends localhost to a proxy when it is told to, so none of the Mac's detours from [decision 2](0002-localhost-through-the-proxy.md) are needed. The rest of that decision holds here too: a proxy port for each profile, only this app may use it, and every answer carries a mark. The check is the same and has to end with `GOOD`:

```
./dev run -p engine --example probe
```

## What had to be different
- **No program can make up a mouse or a keyboard**, so clicks and keys of an AI tool are made by scripts in the page. A page can tell.
- **The sandbox.** WebKit shuts websites into one. Ubuntu lets only programs named in an AppArmor file build it, so the package brings such a file, as the packages of other browsers do. Where it is not allowed, the app says so and closes, instead of crashing. We never switch the sandbox off.
- **No graphics card.** WebKit's usual way to hand over a picture then took more than a second for each picture of a phone. When there is no card, the app chooses the older way (`suit_the_screen`), which gave 57 pictures a second on the same computer.
- **Direct connections.** Pages that go through a server get neither calls (WebRTC) nor WebTransport, as on the Mac. Ubuntu 24.04 and Fedora 45 build WebKit without calls, and WebTransport is off unless somebody switches it on. So on those two there was nothing to leak, also before this was added. No test has seen a WebKit for Linux that has calls.
- **Swiping back.** WebKit then keeps a picture of the page that is left, and WebKitGTK 2.52.6 crashes if that page is in no window. So the gesture is only on while a page is on the screen.
- **The end.** The app leaves without taking windows and pages apart, because WebKitGTK does not survive that in every order. Settings are saved before.

## What it costs
- GTK 4.14 and WebKitGTK 2.44 are needed. Older distributions such as Ubuntu 22.04 and Debian 12 are left out.
- Two engines have to be changed whenever the interface between engine and app changes.

## What was not chosen
- **Chromium or Electron on Linux only:** the screens would then have to work in two engines, and the app would be large again.
- **Flatpak as the only package:** the app starts the `ssh` and the shell of your computer, which a Flatpak is kept away from. It may still come later.
