# facts

What a machine says about itself: a server over a connection, or this computer. Everything is read with ordinary commands. Nothing is installed or written on the machine.

| Module | What it gives | As JSON |
| --- | --- | --- |
| `apps` | `list_apps`, `parse_apps`: web apps that run there, and in which project | `here.apps` |
| `health` | `health`, `parse_health`, `own_health`: load, memory, disk, age | `here.health` |
| `pulse` | `watch`, `watch_own`, `facts`, and the parsers behind them: live numbers of processor, memory, disk and network | the values in the `pulse` event |
| `beats` | `Beats`: the last five minutes for the start page | `startPage.machine`, the `pulse` event |
| `traffic` | `Traffic`: requests of pages. `connections`: everything the machine has open. `target`, `SERVICES` | `net().list[]` (`Request::row`), `net().machine` |

Commands go through `base::machine::Machine`. Two files are private: `shared.rs` is a copy of the shell quoting, to be merged later, and `js.rs` reads and writes numbers and text the way JavaScript does.

`Request::full` holds cookies and logins. It is left out of the JSON and of debug output.

## How to test

    ./dev test -p facts

`tests/golden/*.json` holds inputs and what the original's own functions made of them. All hosts, people and folders in it are made up. To write the files again, with Node:

    node tests/golden/make.mjs <folder of the original> [apps|health|pulse|traffic|numbers|commands]

`tests/scripts.rs` compares the shell scripts with the original's source. It looks for that in `$REFERENCE` or next to this workspace, and skips the comparison when it is not there.

## Written by hand because JavaScript differs

- `Number`, `parseFloat`, `parseInt`, `Math.round`, `trim` and `split(/\s+/)`: `js.rs`. For example `Number('')` is 0, `\s` has U+FEFF and not U+0085, and lengths count UTF-16 units.
- Patterns keep the original's text. `js::pattern` turns `\s`, `\d` and `.` into what JavaScript means by them. The `regex` crate takes time in proportion to the input.

## Differences from the original

- `apps`: a line of `ss` that is cut off before the address is skipped. The original throws and loses the whole list.
- `Facts::has` is a list in JSON. The original's `Set` becomes `{}` there.
- `say` is not here, it is `Machine::run`.
- `watch` decodes one reading at a time, so a letter that arrives in two pieces stays whole. Its limit of 1 MiB counts bytes. It ends one second after the command ended, also when the connection stays open. Very many temperature lines cannot make it fail.
- `watch_own` skips a reading when its command said nothing. The original counts it as zero, and the next one shows a jump.
- `Beats` keeps at most 1000 entries.
- `own_health` on a Mac uses `sysctl`, `sw_vers` and `df`. The load has two decimals there, so the share can differ by one. When the computer cannot be read it returns an error, and the caller keeps the last values.
- Cores of a Mac come from the `psutil` crate, because no command gives them. It asks the same part of the system as Node does.
- `target` gives nothing for a name that starts with `xn--` and stands for no name, such as `xn--a`. Node accepts it.
- `Traffic::new` takes the product's name for the one sentence that has it. `Traffic::expect` replaces setting `mine`.
- Very large and very small numbers can be spelled differently in JSON (`1.15e18`). The value is the same.

## Licences to know about

`target` needs the `url` crate, which brings `idna_mapping` and `unicode-normalization`. Both are partly under Unicode-3.0, a permissive licence whose text has to go along with copies of the app. That is still a box without a tick in [TODO.md](../../TODO.md). `tools` uses the same crates.

## Not checked

- Reading this computer on Linux: only tried on Ubuntu 24.04 in a container, which shows all cores of the computer, also those it may not use.
- No real server was asked.
