# Security

Elsecove sits inside your server's network, shows websites, runs shells and lets AI tools in. This page says what it protects against, what it does not, and how each rule is checked.

## What it protects against

- **A hostile website** that tries to reach your apps, your network, the terminal or your comments.
- **A hostile server:** text meant to attack the terminal, names made to look like something else, and answers meant to freeze the app or fill its memory.
- **An AI tool that has been fooled** by text on a page.

## What it does not protect against

- **Other programs running under your own account.** They can already read your files and your SSH keys.
- **What an AI tool does with what it reads.** Elsecove labels website text as website text and hides what looks like a secret. Both lower the risk of a page misleading the AI, and neither removes it. Keep your AI tool's own approval prompts on.

## Rules with a test

`./dev test` runs the tests with a file name ending in `.rs`. The others need the app itself, see [CONTRIBUTING.md](CONTRIBUTING.md#before-you-send-it).

| Rule | Checked by |
|---|---|
| A page of a server's `localhost` comes from that server and never from this computer, over every way the web engine has. The app checks the same at every start before it opens such a page. | `./dev run -p engine --example probe`, which has to end with `GOOD` |
| Only this app can use the proxy, and every answer carries its mark. | `gate/tests/proxy.rs`: `only_connections_of_our_own_are_served`; `pages.rs`: `every_answer_has_the_mark_and_only_ours` |
| Public pages cannot reach `localhost`, private addresses or cloud credential addresses on a server, whichever way they ask: pictures, scripts, forms, frames, workers or sockets. | `gate/tests/pages.rs`: `what_the_web_profile_cannot_reach` and the tests that end in `is_refused`; `sockets.rs`: `a_strange_page_opens_no_socket` |
| On this computer, a page can call only what is as far away as itself or further. | `gate/src/home.rs`: `requests_are_judged_like_in_the_original`; `gate/tests/home.rs`: `a_site_reaches_the_internet_and_nothing_near_home` |
| A name that changes its address gains nothing. | `gate/tests/pages.rs`: `a_name_that_changes_its_address_is_refused` |
| Only ports that you opened or allowed can be reached. | `gate/tests/pages.rs`: `ports_have_to_be_allowed_and_can_be_at_any_moment` |
| Your own spaces can open websites through a server. Then their requests go there and nowhere else, and `localhost` stays yours. | `gate/tests/home.rs`: `the_way_out_changes_at_once_and_localhost_stays_here` |
| Pages that go through a server cannot connect directly, as video calls (WebRTC) and WebTransport do. That would go around the server and show a website your own address. | `calls.mjs`, and `./dev run -p engine --example probe`, which also shows that nothing leaves |
| A page that tries to send your tab closer to home than it is itself needs your OK first. A website cannot open windows without a click. | `app/src/pages.rs`: `pages_go_no_closer_to_home_than_they_are`; `gate/tests/home.rs`: `a_tab_that_is_asked_about_stays_where_it_is` |
| A server whose key has changed is refused, and a name that looks like an option of `ssh` is never passed on. | `link/tests/ssh.rs`: `a_changed_host_key_stops_the_connection`, `a_host_that_looks_like_an_option_is_refused` |
| The same holds on Windows, where the app does SSH by itself: a new server is asked about, passwords and codes are asked for, and a locked key is opened only when the server takes it. | `link/tests/direct.rs`: `a_new_server_is_asked_about_once`, `a_password_and_a_code_are_asked_for`, `a_locked_key_is_opened_only_when_the_server_takes_it` |
| What a server sends has a limit, and a server that breaks the rules of the connection is cut off. | `link/tests/mux.rs`, `gate/tests/hostile.rs`, `stays_quick_with_a_server_gone_wild` in `facts` |
| Shells start without Elsecove's own settings, such as the address of the AI connection. | `app/src/shell.rs`: `programs_do_not_see_what_is_the_apps_own` |
| AI tools get a fixed list of 18 actions. None of them opens, reads or types into a terminal, and none lists or sends your requests. | `tools/tests/tools.rs`: `tools_are_the_originals`; `ai.mjs`: `18 tools` |
| An AI tool needs your OK for each new port and each new website. | `ai.mjs`: `a port refused`, `a site refused` |
| AI tools cannot fill in password fields. | `ai.mjs`: `no passwords` |
| Your words and a website's words are always sent apart, between markers that a page cannot guess. | `app/src/ai/words.rs`: `the_page_and_the_person_never_mix` |
| Tokens, passwords and keys are hidden from page errors and comments before an AI tool sees them. This works by recognising them, so an unusual one can slip through. | `tools/tests/redact.rs`: `hides_what_the_original_hides`; `ai.mjs`: `errors` |
| A request you edited may carry any `Origin`. A pass that works for one port and one request proves that it is yours. | `gate/tests/pages.rs`: `a_pass_is_for_one_port_and_one_request` |
| A copied cURL command is quoted, so text from a page cannot run in your terminal. | `tools/tests/words.rs`: `text_stays_text_in_every_shell` |
| While you type, only what reads like a search is sent for suggestions. | `tools/tests/address.rs`: `only_what_reads_like_a_search_is_sent_while_you_type` |
| Comments and their pictures are files that only your account can read. | `app/src/notes.rs`: `keeps_them_private_and_drops_the_right_ones` |
| No website can read the pages of an add-on or ours, and an add-on's pages cannot reach the network. | `extra.mjs`: `no website can read its pages or ours`, `cannot reach the network or go elsewhere` |
| `unsafe` code is allowed only in the crate `engine`. | The compiler |

## Rules in the code, without a test yet

- Only the terminal's own page can type into a shell.
- Pasted text loses hidden characters. Several lines are confirmed first if the shell would run them at once.
- AI tools connect through a private socket (on Windows, a private pipe), never a network port, and only after you allow each connection. The socket belongs to your account, and the app also checks who is calling.
- Only you can write, finish or delete a comment. AI tools can say "working", "needs a check" or ask a question.
- An edited request never adds or changes the browser's saved cookies, and never follows a redirect by itself.
- The address of a page is shown without the characters nobody can see. A name too long to fit is cut at the front, so you see who it really belongs to.
- Pages get no camera and no microphone.
- A page gets to save one file after it was loaded, and you are asked where to put it. The next one needs your word first. On a Mac and on Windows, saved files are marked as coming from the internet.
- The web engine shuts websites into its own sandbox. On Linux the app does not start when that is not allowed.
- The actions that drive the app out of sight, for the tests, are not in a finished app.

## What is stored

Everything is in Elsecove's own data folder and in the profiles that the web engine keeps for it. There is no account, no usage tracking and no crash reporting.

One thing leaves before you press Return: **the words of a search go to your search engine for suggestions while you type.** Logins, addresses with a port, IP addresses, paths and anything that looks like a key are kept back. The beginning of a server's name can still go out before the rest is typed. To send nothing, right-click a space's name, open **Search with** and switch off **Suggest as I type**.

- **Comments** and their pictures are **not encrypted**. Finished ones are deleted after 30 days.
- **Terminal text** is kept in memory only.
- **Requests your pages made** are kept in memory only, with their headers, cookies and payloads: the last 400 for each server, and about 40 MB at most. **Clear** in Connections drops them, and so does quitting.
- **Responses you save and commands you copy** can contain logins or personal data. Where they go is up to you.
- **API keys:** Elsecove has none and asks for none.

## Known gaps

- **Early lookups of names.** The original switched them off, because they asked this computer's name server. They are off on Windows too. Nobody has checked what WebKit does.
- **On Windows, no part of the app warns about dangerous websites.** Microsoft's SmartScreen is switched off in the app's pages, because it would send the addresses you visit to Microsoft. The original has no such warnings either.
- **On Windows, SSH is done by a library** (`russh`) and not by OpenSSH, which many more people have looked at. It does not warn when others can read a key file.
- **Scripts of ours run beside websites.** They pass on errors and warnings, and what a page asks for over `https`. The original needed none in a normal tab. A page could notice them.
- **Rules of the original that nobody has checked here yet:** a website cannot freeze the app with endless messages, changing titles or huge icons; an AI tool cannot connect the server that your own spaces go through; an AI tool cannot use what it saw on one page on the next.
- **Full screen.** The original named the site and said how to leave. Here a page gets a full screen from WebKit, with whatever WebKit shows.
- **No audit.** The original had one, done by AI models. The Rust version has had none, and no person from outside has tested either.
- There is a very short gap between checking where a name leads and connecting to it.
- Going through a server hides your address and nothing else. Websites still see your system, its language and its time zone.
- One approval lets an AI tool use every feature it is offered.
- Developer tools show you everything, including secrets. Look before you share a screenshot of them.
- An add-on is code that runs with the same rights as Elsecove itself. Only build one that you trust.
- On a Mac, the app uses a few calls of WebKit that Apple does not document. It looks for each of them when it starts.
- The build is not signed by a registered developer.

## Reporting a problem

Please do not open a public issue. On this project's GitHub page, open **Security** and choose **Report a vulnerability**. Only the maintainers can read it. Say how to repeat the problem, and which version you use.
