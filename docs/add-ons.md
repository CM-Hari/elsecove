# Add-ons

Elsecove is complete by itself. There is room for **one** add-on, which can give each connected server a view of its own in front of its tabs. Nothing in the app depends on one, and without one there is no trace of it.

## How it gets in

An add-on is part of a program. That program calls `app::run` with it, so a finished app never looks for add-ons on the disk:

```rust
fn main() {
    app::run(Some(Box::new(MyAddOn::default())));
}
```

It can live in a repository of its own, with `app` as a dependency. Its `build.rs` then needs one line, or pages of a server's `localhost` do not open ([why](decisions/0002-localhost-through-the-proxy.md)):

```rust
println!("cargo:rustc-link-arg-bins=-Wl,-platform_version,macos,14.0,14.5");
```

`PROGRAM=/path/to/the/built/program ./pack` makes a finished app of it. It has the name and the settings of this app. To give it its own, put these lines in its `Cargo.toml`, and set `PRODUCT` to the full path of that file both when you build and when you pack:

```toml
[package.metadata.product]
name = "My App"
id = "my-app"
app-id = "com.example.my-app"
```

For Windows, `./pack-windows` builds it as well. Set `PACKAGE` to the name of its crate, `MANIFEST` to the full path of the `Cargo.toml` to build with, and `PRODUCT` as above. This has not been tried with an add-on yet.

An add-on runs with the same rights as the app: it can read your files and use your SSH logins. Only build one that you trust.

An add-on becomes part of the finished app, and the app is under the [GPL](../LICENSE). If you give the finished app to others, your add-on has to be under the GPL too, with its source code.

## Write one

[sample.rs](../crates/app/examples/sample.rs) is the smallest useful add-on, and the tests run against it. Try it with `./dev run -p app --example sample`.

An add-on is one type that implements [`AddOn`](../crates/app/src/addon.rs). Two parts are needed:

| Method | What it says |
|---|---|
| `about()` | How it appears: its name, its shortcut, the buttons on the start page of a server, and the host of its pages |
| `files()` | Its files. `index.html` is opened for each server as `app://<host>/index.html` |

The others can be left out:

| Method | When it is called |
|---|---|
| `frame` | Once, at the start. Another host whose pages may appear in a frame of its page. They get no `bridge`, so a document that somebody else made can be shown there. Not on Linux |
| `opened`, `closed` | The view of a server was made, or is gone because the server was disconnected or removed |
| `pressed` | A button of the start page was pressed |
| `heard` | A page asked for something, and waits for the answer |
| `came` | Something arrived from another thread, sent with `Post` |
| `shown` | The view of this server is in front now. Nothing means that none is |
| `looks` | The colour or icon of a space has changed |
| `moved` | The connection to a server was lost, or is back |
| `full` | Whether the view fills the window |
| `unsaved` | How many documents are not saved. The app asks before it closes them |
| `stop` | The app ends, and waits up to five seconds for what this returns |

The app hands over a `Browser`:

| Member | What it does |
|---|---|
| `kept(server)`, `keep(server, value)` | What the add-on remembers for a server |
| `look(server)` | The colour of a space: hue, tone and icon |
| `machine(server)` | Runs commands on the server, connects to its ports and starts its services such as `sftp`, over the connection that is already there |
| `up(server)` | Whether it is connected now |
| `shell(server, size, tell)` | Starts a terminal. `type_in`, `resize`, `seen` and `end` belong to it, and it ends when it is dropped |
| `save_as(name, done)`, `choose_folder(done)` | Asks where to, in the system's own window |
| `open(server, url)` | Opens a tab in the space of that server |
| `tell(server, what, data)` | Tells the page something |
| `after(answer, work)`, `post(server)` | For work on another thread |
| `changed()` | Call it when `full` or `unsaved` has changed |
| `toast(text)`, `toast_file(text, path)`, `leave(server)` | Shows a short message, or one with a button that shows the file, or goes back to the tabs |

## Pages

A page finds `bridge` when it starts:

- `await bridge.act('what', data)` asks the add-on, which answers in `heard`.
- `bridge.onEvent((what, data) => …)` hears what `tell` sends. What was sent before the page was loaded waits for it.

Pictures, sound and films that `files()` gives are marked so that they can never run as a page, and players can ask for a part of them.

A page cannot reach the network or go to another address, and no website can read it. The hosts `ui`, `term` and `device` belong to the app.

This is young and can change between versions. Depend on one exact version of the app.
