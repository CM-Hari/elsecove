# link

The connection to a machine. `SshLink` is a server, reached with the computer's own `ssh`, or on Windows with a connection made in here. `ThisComputer` is the computer itself. Both are a `base::machine::Machine`: open a port, run a command, start one that goes on. A server is used like this: `SshLink::new(host, Options { .. })?`, then `connect().await?`.

## How it works

`SshLink` starts one `ssh` per server as a background master (`login.rs`, `ssh.rs`). All login handling stays with OpenSSH: keys, config, jump hosts, host keys, questions. Everything else travels over that one login, through its control socket in "proxy mode" (`mux.rs`, `channel.rs`, `packet.rs`). No program is started per connection or per command.

- **It comes back by itself.** When the login is gone, everything on it fails with `Kind::Down`, and a new login is tried after 0.25 s, then after twice as long each time, up to 5 s. `news()` is a tokio channel that says `Up`, `Down` and `Retry(reason)`.
- **A bad connection is replaced.** A new login has to deliver 32 KB. If that takes more than 2.5 s, up to two spare logins race it. A spare one never asks for a password.
- **A slow reader holds up nobody.** A server may send 2 MB per channel, and gets more room only when that has been read. One that sends more is cut off. A writer waits while the server has no room or the socket is behind. A malformed packet ends the link, not the app.
- **After sleep**, call `check()`: it asks for a sign of life and ends a dead login after 4 s.
- `Resolver` looks names up on the server, `own_addresses` reads the server's own addresses, and `hosts` reads the person's list of servers.

## Safety

| Option | Why |
|---|---|
| `-T`, `RemoteCommand=none` | A terminal or a start-up command from the person's config would corrupt commands |
| `ForwardAgent=no`, `ForwardX11=no`, `ClearAllForwardings=yes` | The server gets no access to keys, screen or ports |
| `PermitLocalCommand=no` | The config starts nothing on this computer |
| `ControlPersist=no` | ssh does not go on in the background without the app |
| `ServerAliveInterval=5`, `CountMax=3`, `ConnectTimeout=10` | A dead connection is noticed |
| `BatchMode=yes` for spare logins | They never ask anything |
| `ControlMaster=no`, `ProxyCommand=false` and more in `shell_args()` | A terminal whose login has gone fails, and never makes a new one |

The control socket gives full access to the server, so its folder is 0700 and is removed at the end. Its path is kept short enough for a Unix socket.

**When the app ends.** Dropping or stopping a link ends its `ssh`: asked first, killed after 2 s. A panic that unwinds does the same. `std::process::exit` drops nothing, so call `link::end_all()` right before it, and when a signal ends the app. **If the app is killed by force, nothing can act:** `ssh` stays logged in until the connection drops or somebody ends it, and its folder stays. The original has the same limit and says so in its README; it kills `ssh` only when its process can still run its exit handler. `ssh -O exit -S <folder>/c<number> x` ends such a login.

## On Windows

Windows' `ssh` cannot share a login, so `src/direct` makes the connection itself with the library `russh`. It is used exactly like the other way. `ssh -G` still reads the person's config, and known servers, keys and agents are the same.

It can do less than `ssh`:

- From the config it follows only what `settings.rs` lists. Other settings are ignored.
- `ProxyJump` works. In a `ProxyCommand`, only `%h %p %r %n %%` are filled in.
- Known servers signed with `@cert-authority` are not recognised, and a server's address is not checked beside its name (`CheckHostIP`).
- It does not complain when others can read a key file.
- Nothing is sent from your environment (`SendEnv`).

A name or a key that has changed stops the connection, as with `ssh`.

## Tests

`./dev test -p link` takes about 10 seconds and needs `/usr/sbin/sshd`, `ssh-keygen` and `pgrep`.

- `tests/mux.rs` plays ssh's side of the socket: split, cut and lying packets, late answers, refusals, too much data.
- `tests/ssh.rs` starts a private sshd on 127.0.0.1 with one-off keys and its own config. It never touches `~/.ssh` or the Mac's own SSH server.
- `tests/direct.rs` tries the connection for Windows on any system: `./dev test -p link --features direct --test direct`.
- `src/golden.rs` compares with the original's answers. `node tests/golden/make.mjs <folder of the original>` writes them again.
- Longer ones: `./dev test -p link --release --test ssh -- --ignored speed --nocapture`, and `--ignored a_frozen`.

## Differences from the original

- The 32 KB test and the resolver use the control socket. The original starts an `ssh` program for each. There is no `exec` that starts one.
- `run` follows the shared interface: it stops at `most` bytes and then has no code (the original went on to twice that), and a lost link is an error instead of code 255.
- What a command prints as errors no longer gives the server room for normal output that nobody has read. In the original that could fill memory.
- Data whose length does not match its packet ends the link, and so does a server that asks for answers without end and takes none.
- A channel that the server closes before it answered fails at once, not after 15 s. A command that nobody waits for any more is told to stop, not only closed.
- Idle timers on a connection (`setTimeout`) are left to whoever uses it.
- In an ssh config, `Host = x` with spaces works, and a keyword without a value is skipped. The original lists a server named `=` for the first, and fails on the second when two or more spaces follow the keyword.
- If the usual temporary folder has too long a path, or a `%` or `$` in it, the socket's folder is in `/tmp`.
- On this computer, a command gets its real exit code (the original only knows 0 and 1), and it ends together with what it started. `open` connects to any host: the access rules decide, not this crate.
- A spare login that is no longer needed ends at once. The original lets it finish and then closes it. An `ssh` that does not end when asked is killed after 2 s.
- Names that wait in line fail when the resolver is dropped. In the original they never get an answer.
- When there is no `ssh` program, the error says so in words.
