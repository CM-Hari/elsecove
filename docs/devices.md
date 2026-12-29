# Phones and tablets

The phone window draws 35 phones and tablets. Four of them fold, and each of those has a row for open and one for closed. Which numbers were measured and which are estimates is written beside the code: [where the device numbers come from](../crates/tools/src/devices/sources.md).

## Buttons

| Button | What it does here |
|---|---|
| Side or power button | A press locks and wakes the phone, and the page is told that it is hidden. Holding it only shows the assistant's glow |
| Volume | 16 steps, applied to the page's audio and video |
| Action button, or the silent switch | Silent mode, dark mode, a picture, rotate or reload. A press explains it, holding it does it |
| Camera button | A drawn viewfinder. It never uses this computer's camera |
| Home button, or the line at the bottom | The home screen. Only the browser's icon opens something |

## What stays different from a real phone

- **The engine is always WebKit.** That is Safari's engine, and Chrome and Brave on an iPhone use it too. For Chrome and Brave on Android it is the wrong engine, and only the bars, the page size and what the browser calls itself are theirs. Test on a real phone before you ship.
- **`100vh` is too small while the bars are open.** Real Safari says 754 on an iPhone 17, this app says 714. `svh` and `dvh` are right, and after scrolling all of them are.
- **The keyboard is a drawing** over the page. The app scrolls the field into sight, but the page is not told that less of it is visible.
- **Fonts, form controls, date pickers and speed** are this computer's.
- **Full screen is refused on every device.** Real iPads and Android phones allow it.
- **The lock screen, home screen and camera are drawings.** Their only purpose is to show what your page does when someone leaves it and comes back.
- **The iPhone Duo reports the size of the screen in use.** One source says that Safari on the open phone still reports the outer screen as `screen`.
- **One finger only**, moved with the mouse. A page can tell that the touch comes from a script. A trackpad scrolls the page like a wheel.

More on touch, `viewport` and safe areas is in [the list of differences](differences.md#because-pages-are-drawn-by-webkit).

## Add a phone

Add a row in `crates/tools/src/devices/list.rs`, and its colours in `METALS` if they are new. The body, the camera, the bars and the chooser are drawn from that row. Say in [the sources](../crates/tools/src/devices/sources.md) where the numbers come from.
