# Pier

Pier is a desktop cockpit for the [Pi](https://www.npmjs.com/package/@earendil-works/pi-coding-agent) coding agent:
several Pi sessions in tabs, each driven live (stream, steer, Stop), and **supervised by default**: every tool that
writes or runs waits for your approval.

Written in Rust with egui, Pier stays light: about 100 MB of RAM at idle with its default renderer, wgpu on DirectX 12
(measured with `tools/measure-ram.ps1`). Each conversation in use adds its Pi, about 100 MB; one left for 10 minutes gives that back.

Renderers: wgpu on DirectX 12 first. If it cannot start, on old graphics, Pier falls back to
egui's own OpenGL renderer (OpenGL 2.0 and up). Choose OpenGL under Settings > System >
Advanced (or set `PIER_RENDERER=glow`) to always use it. It is not the default because it froze a whole PC on window resize with an Intel Arc GPU.

**[Read the documentation](docs/README.md)**: every screen, setting and key, and what to do when something fails.

## What Pier does

- **Tabs**: one `pi --mode rpc` process per tab. Background tabs keep running.
- **Write while a run is going**: Enter gives Pi the message at its next step, **Queue** (Alt+Enter) when it is done. The
  waiting ones show above the box; their pencil takes them back from Pi to change, reorder or drop them, then sends them
  back (text only: images in a waiting message are lost).
- **Project folder**: Pier starts without a folder; you open one, or a recent one. In a git repository a new conversation
  can start in a **new worktree**: a copy of a branch's last commit in `%LOCALAPPDATA%\pier\worktrees`, on a branch
  `pier/…` of its own. The Git view merges it back, or discards it: it says what is lost and asks first.
- **Approvals**: every tool call that is not read-only shows the whole command and a warning when it reaches outside the
  project. It waits for your answer (a time limit can be set in Settings). The card stays
  above the message box however the conversation is scrolled; Alt+Y allows, Alt+A always allows, Alt+N denies.
- **Keys**: Ctrl+T new conversation, Ctrl+Shift+T the last one closed again, Ctrl+W close the open file, the
  Changes page or the tab (only when idle), Ctrl+Tab / Ctrl+Shift+Tab next / previous tab, Ctrl+1…8 a tab and Ctrl+9 the
  last, Ctrl+, settings, / search in the settings, Ctrl+K search, Ctrl+F find in the conversation or the open file,
  Ctrl+S save the open file, Ctrl+O choose the folder of a new conversation, Ctrl+L the browser's address, Page up / Page
  down move the conversation, Alt+Up / Alt+Down go to your previous / next message, Escape stops the run. With the mouse,
  the dashes beside the scroll bar open the list of your messages.
- **Permission modes** per tab, from the menu under the message box: **Supervised** (default), **Accept edits** (`write`
  and `edit` inside the folder pass without asking; outside it and commands still ask), **Plan** (read-only: anything
  that writes or runs is refused without asking). Each automatic decision shows in the transcript and the journal.
  A fork starts in Supervised; so does a new conversation, unless you choose another mode on its page.
- **Allowed commands** run without asking, except in Plan. **Risky** ones (recursive delete, downloaded code, git history
  rewrite, elevation…) get a red badge and always ask.
- **Packages**: before Pi installs one from npm, PyPI or crates.io, the request says whether it exists, since when, and how
  many people use it. One that looks wrong always asks.
- **Hidden keys and passwords**: in what Pi reads or runs, their values are blanked before the model gets them. It catches
  the usual forms, not every secret.
- **Diff**: a `write` or `edit` shows a colored preview of the added and removed lines before you approve it; the
  change stays available in the transcript (a very long written file excepted). Files changed by `bash` get no diff.
- **Restore points**: before each message, the folder's files are saved (git must be installed). "Undo from here" under
  a run ("Undo" under the last), "Restore files…" beside a message and the Restore tab on the right put them back as
  they were, and that can be undone too. Pi's conversation is not rewound.
- **Fork** from a message: a new conversation goes on from just before it, in the same tab, with the message back in the
  box; the files can go back too. The first conversation stays in the list.
- **Saved conversations** are in the left column, under their project, and in Ctrl+K, which searches their titles and
  messages. Rename one, **archive** it to hide it (Pi's file is not touched), or delete it (to the Recycle Bin).
- **Panes**: up to four conversations side by side; drag a tab to an edge.
- **Browser** pane: a private browser beside the conversation, which Pi can use too.
- **Files** tab: open, edit and save the project's files.
- **Word, Excel, PowerPoint and PDF** files show in Pier, without Office. Change Word, Excel and
  PowerPoint files in place. Pi reads their text, and makes them from
  Markdown: about three times less to write than a script that makes the same file.
- **Git** tab: branches, history, commit, pull and push.
- **Changes** page: every diff of a conversation; click a line to write Pi a note about it.
- **Agents**: Pi can hand work to a scout, a planner, a worker or a reviewer; what they write or run asks too.
- **Roles**: a model for each agent, and backup models for when one runs out.
- **Add-ons**: find, install and turn off skills, MCP servers and packages.
- **Themes**: light and dark, colours, fonts and background.
- **Updates**: Pier says when Pier, Pi or a package has a newer version; you start each one.
- **Presets**: model, thinking level, tools, folder and instructions under one name, picked over the models on the New
  conversation page.
- **Model and thinking level** switchable inside a tab, **context gauge** and the cost of the conversation, with a limit at which Pi asks before it goes on.
- **Do it later**: a request starts by itself at the hour you choose, once, every day or every week, while Pier is open.
- **Review before a commit**: a model reads what changed and says what looks wrong, line by line; Pi fixes it if you ask.
- **Compare two models** on the same request, side by side, each in its own copy of the project, with cost and time: keep one.
- **Spending**: what Pi cost by day, project, model and conversation, counted from the conversations on your computer.
- **`/` palette** of Pi's commands, prompt templates and skills.
- **`@` mentions** of the project's files (ignored files left out): as in Pi, only the path goes into the message.
- **Files and images**: paste a screenshot (Ctrl+V), drop files on the window, or pick them with + under the message box.
  Images (PNG, JPEG, GIF, WebP) are sent, 10 MB at most, and only to a model that reads them; of another file or a
  folder, only the path goes into the message.
- **Find what broke it** (in the Restore tab): give a command that fails, or one that opens the project and say yourself
  whether it works. Pier tries a copy of the project as it was before some of your messages, and names the one after
  which it no longer works. Your files are not touched and no model is asked. What the command reaches outside the
  project, a database for instance, is the real one.
- **Check after changes** (in the project's settings): give a project its test command. Pier runs it when Pi has changed
  files and is done; if it fails, Pi gets what it printed and fixes it, twice at most. Off until you write a command.
- **Film a window** (in +): for a problem a still picture cannot show. Pick a window, show the problem there and come
  back: Pi gets up to six pictures of the last five seconds, where something changed, with their times.
- **Dictation** (the microphone in the message box): click and speak. Two seconds after your last word it
  stops, and the words are written where the cursor is, in 25 languages. It runs on the PC with Parakeet v3, downloaded once when you agree (492 MB): your voice is not sent anywhere.
- **Journal**: one JSONL file per tab: tab opened, runs, every approval requested and decided.
- The taskbar flashes when Pi waits for an answer or has finished and you are not looking, with a Windows notification
  when Pier is not in front. Windows does not sleep while Pi works; it may while Pi only
  waits for you.

## Requirements

- Windows 10 or 11 (Pier uses Windows Job Objects and the power API).
- Pi installed with its managed installer: `%USERPROFILE%\.pi\agent\bin\pi-launcher.js` and, if present,
  `%LOCALAPPDATA%\pi-node\current\node.exe` (otherwise `node` from the PATH). The extension self-check
  passes with Pi 1.11.0.
- git, for restore points, worktrees and the Git view.
- WebView2 (part of Windows 11), for the browser pane.
- A recent stable Rust (edition 2024), only to build Pier yourself.

## Install

Download [pier-setup.exe](https://github.com/superbagel9079/pier/releases/latest/download/pier-setup.exe) and open it. It installs Pier for your account, without an
administrator. Windows may say it does not know the publisher, because the file is not signed: **More info**, then
**Run anyway**. Install Pi first: see [Getting started](docs/getting-started.md#install-pier).

## Run from the source

```powershell
cargo run --release
```

Arguments after `--` go to every Pi, for example a model:

```powershell
cargo run --release -- --model openrouter/deepseek/deepseek-v4.1-flash
```

## Pier's files

In `%APPDATA%\pier\`:

| File | Purpose |
|---|---|
| `settings.json` | The settings. |
| `projects.json` | The projects of the left column: order, names, icons and colours. |
| `roles.json` | The models of each role, and the names of your accounts. The keys stay in Pi's own files. |
| `updates.json` | The newer versions found at the last check. |
| `presets.json` | Presets (created with an example by Presets › Write one…, in the New conversation page's model menu). An unknown key, an invalid thinking level or a missing folder is reported in the menu. |
| `recent.json` | Recent project folders (10 at most). |
| `allowlist.json` | Commands that run without asking (`{"commands": [...]}`), read by the extension at each call. Until it exists, a read-only default list applies (`ls`, `pwd`, `git status`, `git diff`, `git log`…). A broken file allows nothing. |
| `archived.json` | Conversations hidden from the left column. Deleting it brings them all back. |
| `left.json` | Messages written and not sent, put back when Pier or their conversation opens again (one sent or erased is taken out), and the conversations that were open. |
| `journal\*.jsonl` | One journal per tab. Launch arguments are never written there. |
| `checkpoints\<fingerprint>.git` | One shadow git repository per project folder, holding its restore points. The project's own git is never touched; its `.gitignore` files and its `.git/info/exclude` are honored. A repository unused for the days set in Settings is deleted at start; in one still in use, the older restore points go too, up to four weeks later. |
| `pier-approvals-<fingerprint>.ts`, `pier-agents-…`, `pier-models-…` | Pier's three Pi extensions, embedded in the executable; the name follows the content, so two Pier versions never share one. |

The logs are in `%LOCALAPPDATA%\Pier\logs`. Conversations stay Pi's own, in Pi's session folders.

## Safety

- An allowed command is a single simple one (no `;`, `&`, `|`, redirection, `$`, backtick, parentheses or newline) that
  starts with an entry of the list word by word, with no path outside the project and no argument pointing into `.git`,
  `.pi` or the like. "Always allow" adds the command's program and subcommand, only for known pairs (`git status`,
  `cargo test`, `npm test`…) or a lister alone (`ls`): never an operand (`cp src`) nor a door to anything (`git config`,
  `npm run`); add those by hand if you want them. Several joined by `&&` pass when each one is allowed by itself, unless
  one can change what the next does (`cd`, `export`, `printf`, `mv`…).
- Pi always loads Pier's approval extension (`-e`), even with `--no-extensions`. Until it reports in, Pier sends nothing
  ("Starting Pi…" under the message box).
- The mode is switched by Pier with `/pier-mode`, an extension command that runs on a prompt only: the model cannot
  change it. Pier shows the mode the extension reports, not the one it asked for.
- The extension fails closed: an error, a timeout or a closed window means denied. After your approval the tool input
  is frozen, so no other extension can change it.
- `read`, `grep`, `find` and `ls` skip approval only when they are Pi's own built-in tools, and never for a network
  path (`\\host\x`, `//host/x`, `/\host\x`…): touching one can send the user's credentials to that host.
- Every git that Pi starts ignores a bare repository found in the folder and runs no fsmonitor hook
  (`safe.bareRepository=explicit`, `core.fsmonitor=false`, set through `GIT_CONFIG_*`); in Accept edits, writing
  `HEAD`, `config`, `packed-refs` at the folder's top asks.
- The "outside the project" warning is reliable for `write` and `edit`, and **a hint only** for `bash` and
  `powershell` (read from the command text). It is not a sandbox.
- A project's own agents (`.pi/agents`) ask before they run, unless you trusted the project or set Pi to trust every
  project.
- Closing a tab or quitting Pier stops the tab's whole process tree (Windows Job Object).

## Tests

```powershell
cargo test                                            # unit tests, no network
node --experimental-strip-types extension/check.mjs   # extension self-check (Node 22+, uses the installed Pi)
```

Live tests talk to the real Pi and a real model (each test costs a little):

```powershell
$env:PIER_TEST_MODEL = 'openrouter/deepseek/deepseek-v4.1-flash'
cargo test --test live -- --ignored --test-threads=1
```

Before each commit: `cargo fmt`, `cargo clippy --all-targets`, `cargo test`, then the live tests. GitHub Actions runs
everything but the live tests on each push (`.github/workflows/ci.yml`).

## Code layout

```
src/
  lib.rs              the core, no egui
  pi/                 talking to Pi: process (Job Object, threads), protocol (serde types), sessions (on disk), config
                      and models (Pi's own files)
  session/            the model: transcript (stream, history, approvals), agents, state, journal, diff
  workspace/          the open tabs: tab/ (one Pi session, its restore points), browser.rs (saved conversations), mod.rs
  checkpoint.rs       restore points: saving and restoring the folder's files (shadow git repository), file list for @
  complete.rs         / and @ completion in the editor
  attach.rs           files and images added to a message
  archive.rs          conversations hidden from the left column
  left.rs             messages not sent and open conversations, kept over a restart
  allowlist.rs        the allowlist file (the extension decides)
  settings.rs, projects.rs, roles.rs, presets.rs, recent.rs   what the user chose, each in its file
  addons.rs           skills, MCP servers and packages: installed, and to find
  git.rs, forge.rs    the project's repository; the accounts on GitHub, GitLab and Forgejo
  updates.rs          newer versions of Pier, Pi and the packages
  diag.rs             the logs
  files.rs, command.rs, awake.rs, text.rs
  main.rs, app/       the egui interface: it draws and asks, with no session logic
extension/            Pier's three Pi extensions (approvals, agents, models) and their self-check
tests/live.rs         tests against the real Pi
tools/                RAM measurement
```

Rule: all logic goes into the core, with a test; `app/` only draws.

## Known limits

- Extensions that draw a terminal screen of their own cannot ask their questions; lists and text fields work, except
  inside an agent.
- Pier only lists conversations in Pi's default session folder.
- Restore points cover the project folder only, not ignored files nor nested git repositories, and only messages sent
  from Pier. One over 20,000 files or 500 MB of new content is refused.

## License

MIT, see `LICENSE`.

Dictation downloads two things Pier does not include: the engine [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (Apache 2.0) and
NVIDIA's model [Parakeet TDT 0.6B v3](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3) (CC BY 4.0).
