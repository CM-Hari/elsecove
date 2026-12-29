# tools

What the browser knows and decides without a window or a connection. Each module is one file of the original.

| Module | What it does |
|---|---|
| `devices` | Phones, tablets and foldables: the list, where the page and the bars sit (`arrange`), what each browser says about itself (`agent`) |
| `tools` | The tools an AI may use, and what is wrong with a call (`wrong`) |
| `mcp` | The protocol those tools are offered in, and the reader that cuts its input into lines |
| `redact` | Takes secrets out of text and addresses |
| `address` | What a typed address means, and whether it may be sent for suggestions (`may_suggest`) |
| `search` | The search engines and how their suggestions are read. The caller does the asking |
| `curl`, `quote`, `tell`, `sourcemap` | Requests as cURL, text for a shell, addresses in words, places in source maps |

`js` holds what JavaScript does differently with text and numbers.

## Add a device

Copy the row of a similar one in `src/devices/list.rs`, change it, and note the source in `src/devices/sources.md`. The test `every_row_makes_sense` checks it. Until the screens ask this crate, add it to `screens/shared/devices.mjs` too.

## Add a tool

Add it to `make` in `src/tools.rs`, and to `READS` or `ACTS` if it belongs there. `wrong` checks only `type`, `enum` and `required`. A new tool, or a changed text, makes `tools_are_the_originals` fail: that test has to change with it.

## Test

`./dev test -p tools` takes about 20 seconds. The answers to compare with are in `tests/golden`; `node crates/tools/tests/golden/make.mjs <folder of the original>` writes them again. The keys in there are made up.

## Written by hand

Rust's `regex` has no look-around and is slow with large counts, so web tokens, `like_a_key` and "at least four UTF-16 units" are spelled out. `\s`, `\w`, `\b` and ignoring case follow JavaScript. `regex` knows Unicode 16 and the original 17, so `js` lists what is new.

## Differences from the original

- One tool says that the engine is always WebKit, where the original says Chromium.
- An address that cannot be read, such as `localhost:99999`, gives nothing. The original stops with an error there.
- A name that starts with `xn--` but cannot be decoded is no address, as in the web standard. Typed alone it is a search. Node lets it through.
- Broken bytes in suggestions sent as Shift_JIS, EUC-KR or Big5 follow the web standard, so they can look different from Node's.
- MCP: large ids come back exactly, where JavaScript rounds them. JSON nested deeper than 128, with half a character or with a number too large is refused.
- A line may have 512 MB, the longest text the original could hold; it crashed there, this gives an error. `at_most` sets less.
- A cURL header that is no pair gets words of our own instead of a TypeError.
- Source maps: where the original throws, nothing is found. An offset written as text in hex (`"0x10"`) is not read.
