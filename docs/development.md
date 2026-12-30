# Development

This page is for people who want to build, test or change Pier.

- [What you need](#what-you-need)
- [Build and run](#build-and-run)
- [Tests](#tests)
- [Look at the interface without opening it](#look-at-the-interface-without-opening-it)
- [Measure](#measure)
- [How the code is laid out](#how-the-code-is-laid-out)
- [How Pier starts Pi](#how-pier-starts-pi)
- [The protocol with Pi](#the-protocol-with-pi)
- [The three extensions](#the-three-extensions)
- [Add a setting](#add-a-setting)
- [Add a settings page](#add-a-settings-page)
- [Dependencies](#dependencies)
- [Vendored code](#vendored-code)
- [Environment variables for development](#environment-variables-for-development)
- [Continuous integration](#continuous-integration)
- [Releases and updates](#releases-and-updates)

## What you need

| Tool | Why |
|---|---|
| Windows 10 or 11 | Pier uses Job Objects, DirectWrite, Graphics Capture and WebView2 |
| Rust, stable, 1.95 or later | The code uses edition 2024; the vendored crates ask for 1.95 |
| git | To build with a commit number, and for Pier's restore points and **Git** tab |
| Pi, from its own installer | To use Pier. Building and `cargo test` do not need it. |
| Node 22 or later | Only for the self-check of the extensions |

## Build and run

```powershell
cargo run --release
```

What comes after `--` is passed to every Pi that Pier starts:

```powershell
cargo run --release -- --model openrouter/deepseek/deepseek-v4.1-flash
```

To build only:

```powershell
cargo build --release
```

The program is `target\release\pier.exe`. The release profile uses thin link-time optimization and one codegen unit, so the build takes a few minutes. A build without `--release` opens a console window beside Pier.

Keep the source folder where it is: Pier [updates itself](#releases-and-updates) from it.

A Pier you build uses the same data folders as the one you work with: `%APPDATA%\pier` and Pi's own. To keep them apart, set `APPDATA`, `LOCALAPPDATA` and `PI_CODING_AGENT_DIR` to other folders before you start it. Pi's program itself is always looked for in `%USERPROFILE%\.pi\agent\bin`.

## Tests

Before a commit, run:

```powershell
cargo fmt
cargo clippy --all-targets
cargo test
node --experimental-strip-types extension/check.mjs
```

| Command | What it checks | Needs |
|---|---|---|
| `cargo test` | The core, and the whole window drawn off screen with keys and clicks | Nothing on the network, no paid model |
| `cargo clippy --all-targets -- -D warnings` | Lints, as strictly as the automatic check | |
| `node --experimental-strip-types extension/check.mjs` | The three extensions, driven by a made-up Pi | Node 22, and Pi installed or named by `PIER_PI_PACKAGE`. The automatic check uses Pi 1.11.0. |

The tests below are ignored by default. Run them by name:

| Command | What it does |
|---|---|
| `$env:PIER_TEST_MODEL = 'provider/model'; cargo test --test live -- --ignored --test-threads=1` | Drives the real Pi with a real model. **Each test costs a little money.** One at a time. |
| `cargo test --lib live_catalogs -- --ignored --nocapture` | Asks the catalogs of add-ons on the network |
| `cargo test --lib live_browser_server -- --ignored` | Starts the real browser server |
| `cargo test --lib live_sign_in -- --ignored` | Connects to an MCP server at an address through Pi, and stops while another does not answer |
| `cargo test --bin pier preview_discover -- --ignored` | Draws the servers shown in **Discover**, as the registry gives them now |
| `npx -y -p @playwright/mcp@0.0.86 node extension/check-browser.mjs <test program>` | Drives a page nobody sees through `pier-browser.cjs`: the pointer, several steps in one call, pointing at an element. The test program is the one `cargo test --bin pier --no-run` names. |

The live tests cover: a prompt, a steer and Stop; an approval allowed and refused; two conversations at once; opening a conversation again; presets; the warning for a path outside the folder; the model and thinking; closing with no process left; names; the context gauge; the list of commands; the preview of a change; restore points; a fork with its files; an image; the queue; the modes; the allowed commands.

In the tests of the library, Pier's data folder is `%TEMP%\pier-tests`, never yours. The tests of the window, the previews and the live tests do not have this protection by themselves: they give their own paths where they write. Write new ones the same way.

The style of the code is in `rustfmt.toml`: lines of 140 characters.

## Look at the interface without opening it

```powershell
cargo test --bin pier preview -- --ignored
```

This draws Pier's screens into `target\ui-preview\*.png`: conversations, cards, settings, themes, sizes. No window opens. Look at them after a change in `src/app`. The word `preview` chooses every ignored test of `src/app/preview.rs`, so this also draws your own wallpaper and measures frames. For one set only, give its name: `preview_settings`, `preview_roles`, `preview_error_card` and so on.

| Command | Result |
|---|---|
| `cargo test --bin pier moving_frames -- --ignored` | A few frames of what moves, in `target\ui-motion` |
| `cargo test --bin pier as_on_screen -- --ignored --nocapture` | Pier's letters beside those of DirectWrite and GDI, in `target\ui-preview\screen-*.png`. Run it alone. |
| `cargo test --bin pier fonts_side_by_side -- --ignored --nocapture` | The same words in other fonts |
| `cargo test --bin pier icons_are_level -- --ignored --nocapture` | Icons beside their text, at each size |
| `cargo test --bin pier letters_are_centred -- --ignored --nocapture` | The letters of the project marks |
| `cargo test --bin pier own_wallpaper -- --ignored` | Only the two pictures with your own wallpaper |

The conversations in the previews are made up. `own-wallpaper.png` and `own-wallpaper-flexoki.png` show your wallpaper: do not publish them by mistake.

## Measure

- **Time to draw**: `cargo test --release --bin pier frame_cost -- --ignored --nocapture`.
- **Frames in use**: turn on **Frame meter** in Diagnostics, or start with `PIER_FRAMES` set to write each frame in `%LOCALAPPDATA%\pier\frames.csv`. The file has no header. Its columns: the time in seconds, the time to draw in ms, the time since the last frame in ms, what the wheel gave, what was scrolled, and what Windows sent, in lines. It is written 120 frames at a time, so the last ones are lost when Pier closes.
- **Memory**: the script starts the program, waits, then adds up its processes, without Pi's:

  ```powershell
  .\tools\measure-ram.ps1 -Exe target\release\pier.exe -AppArgs --model,provider/model -WorkDir C:\work\blog -SettleSec 10
  ```

  It opens a real window, then closes it. It gives the time until the window shows, the number of processes of Pier and of Pi, and Pier's working and private memory in MB.

## How the code is laid out

One rule: **all logic goes into the core, with a test; `src/app` only draws and asks.** The core (`src/lib.rs`) never imports egui.

| Place | What it holds |
|---|---|
| `src/pi/` | Talking to Pi. `process.rs`: starting it, its threads, its end. `protocol.rs`: the messages. `sessions.rs`: conversations on disk. `config.rs`, `models.rs`: Pi's own files. |
| `src/session/` | The model of a conversation. `transcript/`: what Pi says, and `approvals.rs`, the queue of requests. `state.rs`, `agents.rs`, `journal.rs`, `diff.rs`. |
| `src/workspace/` | The open conversations. `tab/`: one Pi, its restore points and the project's check (`check.rs`). `browser.rs`: the list of saved conversations and their search (not the web browser). |
| `src/checkpoint.rs`, `src/find.rs`, `src/review.rs` | Restore points; the search for the message that broke the project; the review before a commit |
| `src/git.rs`, `src/forge.rs` | The project's repository and copies; the accounts on forges |
| `src/addons.rs`, `src/roles.rs`, `src/presets.rs`, `src/allowlist.rs`, `src/schedule.rs` | Skills, servers and packages; roles; presets; allowed commands; requests to start later |
| `src/settings.rs`, `src/projects.rs`, `src/recent.rs`, `src/archive.rs`, `src/left.rs` | What the user chose or left, each in its file |
| `src/attach.rs`, `src/film.rs`, `src/film/`, `src/voice.rs`, `src/complete.rs` | Pictures and files, films, dictation, completion after `/` and `@` |
| `src/spending.rs` | What the conversations cost, read from Pi's files |
| `src/updates.rs`, `src/diag.rs`, `src/awake.rs` | Updates, logs, keeping the PC awake |
| `src/document/` | Word, Excel, PowerPoint and PDF files, read as text and made from Markdown (`source.rs`): `word.rs`, `sheet.rs`, `slides.rs`, `pdf.rs`. The approvals extension uses it through `pier document`. `src/app/document_view.rs` shows these files in the window: Excel and PowerPoint are drawn by egui (`sheet_view.rs`, `slides_view.rs`), a PDF by Edge's reader and Word by WebView2 (`paper.rs`). For Word, `page.rs` turns the file into a web page, `page.js` lays it out in pages and takes the typing, and `page.rs` writes what changed back into the file. |
| `src/files.rs`, `src/command.rs`, `src/text.rs` | Safe file writing, starting hidden programs, words |
| `src/main.rs` | Chooses the renderer and opens the window |
| `src/app/` | The interface, one file per view. `mod.rs` holds the window, `style.rs` and `style/` the look, `motion.rs` the animations, `behaviour.rs` and `preview.rs` tests. |
| `extension/` | The three extensions Pi loads, and `check.mjs` |
| `tests/document.rs` | `pier document`, run as the extension runs it |
| `tests/live.rs` | The tests with the real Pi |
| `tools/` | The memory script |
| `vendor/` | [Two crates of egui with changes](#vendored-code) |
| `assets/fonts/` | JetBrains Mono (SIL Open Font License) |

Habits to keep:

- Write a file of Pier's with `files::write_atomic`: a reader never sees half of it. Read it with `files::read_json`: a broken file is copied aside and reported, never lost silently.
- Never write over a file that could not be read because another program holds it.
- Slow work (git, the disk, the network) runs on a thread, then asks for a repaint. The interface never waits for it.
- Start programs through `command::quiet_command`, and by their whole path when a project's folder could hold one of the same name.
- A known limit is marked in the code with `// shortcut:` and what to do when it matters.
- Icons are Lucide's (ISC license), as SVG text in `src/app/icons.rs`.

## How Pier starts Pi

Each conversation has its own Pi process:

```text
node %USERPROFILE%\.pi\agent\bin\pi-launcher.js --mode rpc
     -e pier-approvals-….ts -e pier-agents-….ts -e pier-models-….ts
     <arguments given to Pier> <arguments of this conversation>
```

1. Pier refuses a folder that holds, at its top, a program with the name of one Pi uses (`npx.cmd`, `git.exe` and so on). Windows would run it first.
2. Pier uses the Node of Pi's installer, `%LOCALAPPDATA%\pi-node\current\node.exe`. If it is missing, `node` from the PATH.
3. The extensions are inside `pier.exe`. Pier writes them in `%APPDATA%\pier`, with a fingerprint of their content in the name, so two versions of Pier do not disturb each other.
4. The arguments of the conversation come last, so they win: `--model`, `--thinking`, `--session` (open again), `--fork`, or those of a preset.
5. Pier sets the [variables](data-and-privacy.md#environment-variables) the extensions read.
6. The process goes into a Windows Job Object. When it closes, Windows ends everything Pi started.

The extension reads and makes documents by running Pier itself: `pier.exe document read <file>` prints the text, `pier.exe document make <from> <to>` makes the file. Neither opens a window. The exit code is 1 on failure, with the reason in the error output.

Three threads serve each Pi: one reads its output, one its errors, one writes to it.

To stop a Pi, Pier closes its input and waits up to 3 seconds. After that, it ends the process and everything it started.

Pier sends no message until the approval extension reports that it is active. This is the status `pier-supervision`. Without it, the message box shows **Starting Pi…**.

## The protocol with Pi

Pier and Pi exchange JSON, one object a line, in UTF-8. Lines end with a line feed only: Pier never splits on another separator. The types are in `src/pi/protocol.rs`.

Each command has an `id`, `pier-1`, `pier-2` and so on. The answer of Pi (`response`) repeats it, because two answers can come out of order.

**Commands Pier sends:**

| Command | Purpose |
|---|---|
| `prompt` | A message, with `images`. During a run, `streamingBehavior` is `steer` (read at the next step) or `followUp` (read at the end). |
| `abort`, `clear_queue` | Stop; take back the messages not read |
| `compact` | Make a summary, with `customInstructions` |
| `get_state`, `get_session_stats` | The conversation's file, model and name; the cost and the context |
| `get_entries` | The history of a conversation opened again |
| `get_available_models`, `set_model` | Models |
| `get_available_thinking_levels`, `set_thinking_level` | Thinking |
| `get_commands` | What `/` lists |
| `set_session_name` | Rename |
| `get_fork_messages`, `fork` | Fork |
| `extension_ui_response` | The answer to a question of an extension, with the `id` of the question |

**Events Pier reads:** `agent_start`, `agent_settled`, `message_start`, `message_update`, `message_end`, `tool_execution_update`, `tool_execution_end`, `queue_update`, `auto_retry_start`, `extension_error`, `compaction_start`, `compaction_end`, `thinking_level_changed`, `session_info_changed`, `response`, `extension_ui_request`.

Any other event is ignored, so a newer Pi with more events still works. An event Pier knows but cannot read is logged as an error, "unreadable event (…)", and the rest goes on.

`extension_ui_request` has these methods: `confirm`, `select`, `input`, `editor` (Pi waits for the answer), `setStatus` and `notify`. The others (`setWidget`, `setTitle`, `set_editor_text`) are not shown.

An approval is a `confirm` whose message is JSON with `"pier": 1`: the tool, the command or the path, the paths outside the project, the preview, the risks, and what "always allow" would add. Each has its own field, so that a text in a command cannot pass for a warning or a button. If you change this format, change `ENVELOPE_VERSION` on both sides.

## The three extensions

They are TypeScript files that Pi loads as they are: there is no build step. After a change, run `check.mjs`, then build Pier again, since they are inside the program.

| File | What it does |
|---|---|
| `extension/pier-approvals.ts` | Decides what asks, what passes and what is refused; makes the preview; keeps the mode; gives Pi the `pier_connect` tool, which asks you to sign in to a forge, and the `make_document` tool; gives the text of a document in place of its bytes when Pi reads one; asks at the spending limits, before a request to the model. If anything in the approval of a call fails, the call is refused. |
| `extension/pier-browser.cjs` | Not an extension: stands before Playwright's MCP server. Draws Pi's pointer in the page and adds `browser_steps`, several gestures in one call |
| `extension/pier-agents.ts` | Gives Pi the `subagent` tool: scout, planner, worker, reviewer and your own agents. Each is a Pi in RPC mode with the approval extension. 8 tasks at most in one parallel call, 4 at once; the answer given back to the model is cut at 50 KB. In a parallel call, an agent that can write gets a git worktree of its own. It follows the conversation's mode, even when that changes. Without the approval extension, no agent starts. |
| `extension/pier-models.ts` | Adds your extra accounts (`anthropic~work`) and the models `pier/auto` and `pier/<role>`, which choose the model of each request and pass to the next when one runs out. The one left aside comes back after 30 minutes (`RESTING_MS`). |

The mode changes through the command `/pier-mode`, with `supervised`, `accept-edits` or `plan`. Only a prompt can run it, so the model cannot change its own mode. Every new session starts in `supervised`.

What each one reads:

| Variable or file | Approvals | Agents | Models |
|---|---|---|---|
| `PIER_APPROVAL_TIMEOUT_MS` | Yes | | |
| `PIER_ALLOWLIST`, else `%APPDATA%\pier\allowlist.json`, at each call | Yes | | |
| `PIER_ROLES`, else `%APPDATA%\pier\roles.json` | | Yes | Yes |
| `PIER_APPROVALS_EXTENSION`, `PIER_MODELS_EXTENSION` | | Yes | |
| `PIER_EXE` | Yes | | |
| `PIER_SETTINGS` (Pier's `settings.json`: the spending limits, at each request; `spent\` is beside it) | Yes | | |
| `PIER_AGENT`, set by the agents extension: this Pi is an agent, its conversation counts for it | Yes | | |

Some lists exist twice, in the extension and in Rust. Change both:

- the default allowed commands: `DEFAULT_ALLOWED` and `allowlist::DEFAULTS`;
- the programs a project may not hold: `PLANTED` in `pier-approvals.ts` and `src/pi/process.rs`, `plantedProgram` in `pier-agents.ts` (`pier-approvals.ts` adds `python`, `python3` and `py`; the test `planted_names_match_the_extensions` compares them);
- the margin before a request expires: `EXPIRY_MARGIN_MS` and `EXPIRY_MARGIN`;
- the thinking levels: `LEVELS` in `pier-models.ts` and `config::THINKING`;
- how the answers to a refused call start: `NO_ANSWER` and the `reason` texts, and `REFUSALS` in `src/session/transcript/mod.rs`.

## Add a setting

1. In `src/settings.rs`, add a field to `Settings` with a comment that says what it does. Its key in the file is the same name in camelCase.
2. Give its default in `impl Default for Settings`. Files already saved do not have the key: they take this default.
3. If the core reads it, pass it on in `publish()`.
4. In `src/app/settings_page.rs`, add a line in the `…_rows()` function of its page: `switch_row` for on or off, `row` with `style::segmented`, `dropdown_of` or `style::slider` for the rest. The title and the help are all the search needs.
5. Use it, with a test in the core if it changes a decision.
6. Add it to [Settings](settings.md).

To rename a key without losing what people chose, keep the old name with `#[serde(alias = "…")]`. To drop what they chose, use a new key: `denyAfterSecs` did so in place of `autoDenySecs`.

## Add a settings page

1. In `src/app/settings_page.rs`, add it to `PAGES` (its key, title, icon, one line of help) and raise the array's length.
2. Add its key to an entry of `NAV`, the menu. The entries in `TABBED` show their pages as tabs.
3. For a page of plain rows, add its key in `rows()`. For another kind, draw it where the other pages are drawn.
4. Run `cargo test`: `every_page_is_reached_from_the_menu` fails if you forgot the menu.

## Dependencies

The reason for each is written beside it in `Cargo.toml`. A new one needs a reason too.

| Crate | Use |
|---|---|
| `eframe`, `egui_extras` | The window and the interface (egui 0.37) |
| `memmap2` | Windows' fonts, read where Windows has them instead of copied (15 MB). |
| `wgpu` | Drawing with DirectX 12 only: each other backend would load its driver at start. OpenGL comes from eframe's `glow`. |
| `resvg`, `image`, `png` | Icons, the backdrop picture, pictures pasted |
| `pulldown-cmark` | Reads the Markdown of Pi's answers. Pier draws them itself. |
| `wry` | WebView2: the browser pane, Word files and PDFs |
| `rfd` | Windows' file dialogs |
| `serde`, `serde_json` | JSON |
| `flate2`, `roxmltree` | Office files, which are XML in a zip (`src/document`) |
| `webview2-com`, `windows-core` | Prints a page to PDF (`src/document/pdf.rs`), searches a Word file or a PDF (`src/app/paper.rs`) |
| `windows`, `windows-sys` | DirectWrite, Graphics Capture, Job Objects, notifications, the lock against sleep |
| `raw-window-handle` | The window's handle |
| `egui_kittest` (tests only) | Draws and drives the window off screen |

There is no HTTP crate: Pier runs Windows' own `curl`. There is no git crate: it runs `git`.

## Vendored code

`vendor/epaint` and `vendor/egui-wgpu` are the code of egui 0.37 with a few changes, used through `[patch.crates-io]`. Each change has a comment that starts with `Pier:`.

| Change | Why |
|---|---|
| Letters drawn by sub-pixel, by Windows' DirectWrite | Text as sharp as in Windows' own programs |
| Each colour blended apart (dual-source blending) | Needed by those letters |
| Letters placed on whole pixels, with Windows' own widths | The same |
| Pictures and icons on whole pixels | Icons stay sharp |

To list the changes, search for `Pier:` in `vendor`. To move to a newer egui, take the new code of both crates, put these changes back, then compare the letters with the `as_on_screen` test.

## Environment variables for development

| Variable | Use |
|---|---|
| `PIER_TEST_MODEL` | The model of the live tests, as `provider/model` |
| `PIER_PI_PACKAGE` | The `dist/index.js` of the Pi that `check.mjs` uses, when Pi is not installed |
| `PIER_ALLOWLIST`, `PIER_ROLES` | Other files in place of yours |
| `PIER_PDF` | PDF files, separated by `;`, that the ignored test `real_pdf` reads |
| `PIER_COMMIT` | Written into the program by `build.rs`: the commit it is built from |
| `PIER_RELEASED` | Set when the installer's Pier is built: its updates come from the releases |

Those that matter when Pier runs are in [Data and privacy](data-and-privacy.md#environment-variables).

## Continuous integration

`.github/workflows/ci.yml` runs on each push and each pull request, on Windows:

1. `cargo fmt --check`
2. `cargo clippy --all-targets -- -D warnings`
3. `cargo test`
4. `extension/check.mjs`, with Node 22 and Pi 1.11.0 from npm

The live tests cost money and are never run there. Run them by hand before an important change to `src/pi`, `src/session` or the extensions.

## Releases and updates

### The installer

`.github/workflows/release.yml` makes `pier-setup.exe` on GitHub's machine, with [Inno Setup](https://jrsoftware.org/isinfo.php) and `installer/pier.iss`. It then installs it, updates it, runs it and removes it there (`installer/try.ps1`).

- **To try it**: on GitHub, **Actions** > **Release** > **Run workflow**. The file is kept with the run. Nothing is published.
- **To publish a version**: change `version` in `Cargo.toml`, commit, and wait until CI passes. Then push a tag of the same version, such as `v0.2.0`. The release is public at once.

This build differs from `cargo build --release` in two ways. The C runtime is inside `pier.exe`, because a new PC does not have `vcruntime140.dll`. And `PIER_RELEASED` is set, so that Pier looks for its updates in the releases.

Do not give others a `pier.exe` built on your PC: it holds the paths of your folders, with your Windows user name.

### Pier's icon

The drawing is `assets/pier.svg`. `assets/pier.ico` is made from it, each size drawn apart, and `build.rs` puts it in `pier.exe`. After a change of the drawing, make the file again:

```powershell
$env:PIER_ICON = 1; cargo test --bin pier the_icon_file; Remove-Item env:PIER_ICON
```

### A Pier built from its source

**The version stays the one in `Cargo.toml`; what tells two builds apart is the commit**, shown in **Settings** > **System** > **Updates**.

When you click **Update** beside **Pier**:

1. Pier runs `git pull --ff-only origin main` in the folder it was built from. If that folder has commits of its own, the update stops there.
2. It builds with `cargo build --release` into `target\update`, so the program in use is not touched. This folder is kept, so the next build is faster.
3. **Relaunch Pier** shows. Until you click it, nothing changes.
4. When Pier has closed, a hidden PowerShell renames the old program to `pier.exe.old`, copies the new one in its place, deletes the old one and starts Pier. If the copy fails, the old program is put back.

So the update always follows the `main` branch. If you work on Pier in that folder, use another copy of the repository for your changes.

Pier is under the MIT license: see [LICENSE](../LICENSE).
