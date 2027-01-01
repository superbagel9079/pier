# Data and privacy

This page says what Pier writes on your computer, what goes over the network, what the model receives, and how to back up or remove everything.

- [In short](#in-short)
- [What the model receives](#what-the-model-receives)
- [Network requests](#network-requests)
- [Keys and accounts](#keys-and-accounts)
- [Files Pier writes](#files-pier-writes)
- [Pi's files that Pier changes](#pis-files-that-pier-changes)
- [Journal](#journal)
- [Logs](#logs)
- [Environment variables](#environment-variables)
- [Back up](#back-up)
- [Reset](#reset)
- [Remove everything](#remove-everything)

## In short

- Pier has no account and no server of its own. Its code sends no usage statistics.
- The requests to the models are made by Pi, with your own keys and sign-ins, to the providers you chose.
- Pier itself uses the network for updates, the catalogs of add-ons, git, and the browser. Every case is [listed below](#network-requests).
- Conversations are files on your computer. Pi writes them and Pier reads them.
- Pi can read the files of your computer without asking. See [the limit to know](#the-limit-to-know).

## What the model receives

Pi sends each request to the provider of the model in use. A request holds the conversation so far, so what was sent once is sent again with the next message, until Pi makes a summary.

| Goes to the model | When |
|---|---|
| Your messages | When you send them. What you write and do not send stays on your computer. |
| Pictures you attach, up to 10 MB each | With the message |
| A film: up to 6 pictures of the window, with its title and the second of each picture | With the message. The window you chose is filmed, and nothing else. |
| The paths of the files and folders you add | With the message. Pi then reads the files itself if it needs them. |
| What Pi reads: files, search results, lists of files | During a run |
| The text of the Word, Excel, PowerPoint and PDF files Pi reads. Pier takes it out of them on your computer. | During a run |
| The commands Pi runs and what they print | During a run |
| Pages and screenshots of Pier's browser | When Pi looks at them |
| Your instructions files, the skills' names and descriptions, the tools' descriptions | With each request |
| Which of the usual programs are on your PC (Python, Node, Git, Docker…), by name only, so that Pi does not try one that is missing | With each request |
| The answers to approvals | That it was refused, that you did not answer in time, or that **Plan** only allows reading |
| What an agent answers, 50 KB at most | When the agent ends, to the model that called it |
| The name of the model and of the account it is reached through | Only with **Auto** or a role's model: the model is told which one it is |
| What is not committed, without the files whose name says they hold passwords or keys, and your last message in the conversation | When you click **Find mistakes** in the **Git** tab |

Each agent Pi calls is a Pi of its own and sends its own requests, to the model of its role. See [Models and agents](models-and-agents.md).

Pier does not put these in a request: your settings, the journal, the logs, the restore points, the list of your projects, your other conversations, your keys. A key goes only to its own provider, to identify you there.

If the model runs on your PC (Ollama, LM Studio, llama.cpp, vLLM), the requests stay on your PC.

### The limit to know

Pi's own tools that only read (`read`, `grep`, `find`, `ls`) run without asking, in every mode, **also outside the project's folder**. The only exception is a path on the network (`\\server\share`), which always asks. So Pi can open a file that holds secrets, such as `.env`. Pier does not stop it, but it hides the values it recognises: see below.

Pi and what it runs are not in a sandbox. They have the same rights as you. What protects you is that a command or a change waits for your approval. See [Approvals](approvals.md).

### Hidden keys and passwords

When a tool gives something back to Pi (a file, the output of a command, a search, a page of the browser, an MCP server), Pier blanks the keys and passwords in it before the model gets it. The name stays and the value reads `[hidden by Pier]`:

```
DB_HOST=localhost
DB_PASSWORD=[hidden by Pier]
```

The files do not change, and the commands and programs Pi runs still use the real values. The conversation keeps the hidden text too, so what you see there is what the model got.

Pier hides:

- keys known by their first letters (`sk-ant-`, `ghp_`, `github_pat_`, `AKIA`, `AIza`, `xoxb-` and others), signed tokens (JWT), and private keys (`-----BEGIN … PRIVATE KEY-----`);
- the value after a name in capitals that ends in `KEY`, `TOKEN`, `SECRET`, `PASSWORD` and the like, as in a `.env` file;
- a value with letters and digits after a name such as `password`, `apiKey` or `client_secret`. In a file made for secrets (`.env`, `.npmrc`, `credentials`, `secrets.json`…), any value;
- the password in an address (`postgres://app:password@db`) or a connection string, and what follows `Bearer`.

**This catches the usual forms, not every secret.** A password with a plain name, one in a picture, or one that a command encodes still goes through. Not looked at: what you type or paste yourself, the output of [Check after changes](projects.md#check-after-changes) that Pier sends to Pi, the lines sent for a [review before a commit](git.md#review-the-changes-first), and what was read before you turned this on.

Pi cannot write `[hidden by Pier]` in a file or a command: it would take the place of your real value. To change such a value, do it yourself, or give Pi the new one.

To let Pi see everything, turn off **Hide keys and passwords from the model** in **Settings** > **Approvals**. It holds at once, for what Pi reads from then on.

## Network requests

Requests Pier makes, or starts a program to make:

| What | Address | When |
|---|---|---|
| Update check of Pi and of the browser server | `registry.npmjs.org` | At start, if the last check is older than **Check for updates** says (a week by default); and with **Check now** |
| Update check of your packages, those without a fixed version | `registry.npmjs.org`, or the package's own repository | The same check |
| Update check of Pier, installed | `api.github.com` | The same check |
| Update check of Pier, built from its source | The repository Pier came from, with `git fetch origin main` in the folder it was built from | The same check |
| Pier's update | Installed: `github.com`, the new `pier-setup.exe`. Built from its source: `git pull`, then a build that may download Rust packages | When you click **Update** |
| What is known of a package | `api.npmjs.org`, `registry.npmjs.org`, `pypi.org` or `crates.io`, with the name of the package | When Pi wants to install or run one by name. See [Packages](approvals.md#packages). |
| Pi's update, packages | Pi's own commands (`pi update`, `pi install`, `pi remove`) | When you click |
| The browser server, Playwright MCP | npm, through `npx` | At start, only if an older version than Pier's own is set up; with **Update**; and when Pi first uses the browser, if the copy on disk is missing |
| The catalog of skills | `api.github.com`, `raw.githubusercontent.com` | When you open **Discover** in **Skills**, type a repository there, or install a skill |
| The catalog of MCP servers | `registry.modelcontextprotocol.io` | When you open **Discover** in **MCP servers**, or search there |
| An MCP server at an internet address | The server, and its sign-in page in your web browser, through Pi | When you add it, or click its key in **Installed**. After that, Pi connects to it in your conversations. |
| The catalog of packages, and where each one's picture is | `registry.npmjs.org` | When you open **Discover** in **Packages**, or search there |
| Pictures of the catalogs | `github.com/<owner>.png`, and the address each server or package gives for its picture. That site then sees your IP address. | While the catalogs show |
| Git | The project's remotes | When you click **Fetch**, **Pull**, **Push** or **Publish** |
| The list of your projects | GitHub, through `gh` | When you open **From GitHub…** in the folder menu, and every minute while it shows |
| A project to download | Its host | When you choose it in **From GitHub…** |
| The pull request of the branch | GitHub, through `gh` | Every minute while the **Git** tab of a project hosted there shows, on a branch other than the main one |
| A new pull request: its title, its text and the branch | The project's host | When you click **Create**. On GitLab and Forgejo, or signed out, **Pull request** pushes the branch and opens the host's page. |
| The state of your code host accounts | GitHub, GitLab or your Forgejo server, through `gh`, `glab`, `tea` | Every 20 seconds while the **Accounts** page shows, or the **Git** tab of a project hosted on one of them; and during a sign-in |
| The code hosts' tools | winget | When you click **Install** |
| **Find models** | The address you typed, `http://` only. A key typed there is sent with it, not encrypted; `$VARIABLE` and `!command` are not. Use it for a server you know. | When you click it. It gives up after 3 seconds without a connection, or 5 without an answer. |
| What [dictation](message-box.md#dictate) needs | `github.com`, 492 MB in two files, each checked against its known SHA-256 | Once, when you click **Download** under the microphone |
| Pier's browser | The pages you or Pi open. What you type that is not an address is searched on `duckduckgo.com`. | When a page opens |

The catalogs and the checks of Pi, of the browser server and of an installed Pier are read with Windows' `curl`, over https only. The request gives `Pier` as its program name. It takes 20 seconds and 8 MB at most. The downloads for dictation and for Pier's update go the same way, without these limits.

Pier listens on `127.0.0.1`, so that Pi can drive its browser: one port from the start, and one of WebView2's while a page is open. Other computers cannot reach them. A program that runs on your PC could.

Pi, its extensions and the MCP servers you add make their own requests. Pier does not control or list them.

To stop the check Pier makes by itself on a schedule, set **Settings** > **System** > **Updates** > **Check for updates** to **Never**.

## Keys and accounts

| Secret | Where it is | Who writes it |
|---|---|---|
| The key of a provider | Pi's `auth.json`, in plain text | Pier, when you add the key in **Models** |
| A sign-in (Anthropic, ChatGPT, GitHub Copilot) | Pi's `auth.json` | Pi, in the window that opens |
| The key of a local server | Pi's `models.json`, in plain text. `$VARIABLE` or `!command` keeps the key elsewhere. | Pier |
| The values an MCP server needs | Pi's `mcp.json`, in plain text. `${NAME}` reads an environment variable instead. | Pier |
| GitHub, GitLab and Forgejo accounts | Where `gh`, `glab` and `tea` keep them | Those tools. Pier never asks for your password or token, nor reads them. |

Pier writes no key in its own settings files. In the logs and the bug report, what looks like a secret is blanked: see [Logs](#logs).

Never publish or share `auth.json`, `models.json` or `mcp.json`.

## Files Pier writes

Paste a path into the address bar of the Explorer to open it.

### In `%APPDATA%\pier`

| File or folder | What it holds | When it is deleted |
|---|---|---|
| `settings.json` | [Settings](settings.md#the-settings-file) | Never |
| `projects.json` | The projects of the left column: order, what is folded, pinned conversations, names, icons, colours, checks | Never. **Remove from Pier** keeps the project's name, icon, colour and check, to give them back if you open the folder again. |
| `project-pictures\*.png` | The pictures you chose for projects, 128 pixels wide | When you choose another or remove it |
| `recent.json` | The last folders opened: 40 kept, 10 shown | The oldest leave the list |
| `archived.json` | Which conversations are archived | Never |
| `roles.json` | The models of each role, and the names of your extra accounts (no key) | Never |
| `reviews.jsonl` | What each [review of your changes](git.md#review-the-changes-first) cost: the day, the folder, the model, the price. Not what it said. | Never |
| `schedule.json` | The [requests to start later](conversations.md#do-it-later): their words, folder, model and time. Created with the first one. `schedule.lock`, beside it, is empty. | When you delete them in **Scheduled**, or once they started for those that start once |
| `presets.json` | [Presets](models-and-agents.md#presets). Created when you first open it. | Never |
| `spent\` | What today's conversations cost, in dollars: amounts, and nothing else. For the [day's limit](models-and-agents.md#set-a-limit). | The next day |
| `sites.json` | [Allowed sites](browser.md#allowed-sites) of the browser. Created when you first allow a site for good. | Never |
| `pier-browser.cjs` | What gives Pi its pointer in the browser. Written again at each start. | Never |
| `allowlist.json` | [Allowed commands](approvals.md#allowed-commands). Created when you first open or extend it. | Never |
| `updates.json` | What the last update check found | When Pier relaunches after an update |
| `left.json`, `left.lock` | The text of the messages written and not sent, that of the New conversation page and its folder, and the conversations that were open. Pictures and files you attached are not kept. Saved about a second after you stop typing. | A message leaves the file when you send or erase it |
| `journal\*.jsonl` | [The journal](#journal), one file each time a conversation opens | Never |
| `checkpoints\*.git` | The [restore points](restore-points.md): a git repository per project folder, with copies of its files | A folder's repository unused for longer than **Keep restore points for** is deleted when Pier starts. Older points of a folder still in use leave its history; the space comes back later, as Pier packs a repository once a week and keeps two more weeks of margin. |
| `open\*.lock` | Empty files. They stop two Pier windows from opening the same conversation. | Never |
| `no-folder\` | The folder where Pi works in a conversation without a project | Never |
| `pier-approvals-*.ts`, `pier-agents-*.ts`, `pier-models-*.ts` | The three extensions Pier gives Pi | Never: a new version of Pier adds its own beside the old ones |
| `*.invalid.json` | A copy of `settings`, `projects`, `recent`, `archived` or `left` when Pier found a mistake in it. `roles`, `presets` and `allowlist` are left as they are instead, and Pier shows an error. | Never, but each new broken file replaces the copy |
| `.*.tmp` | A file being written | At once. One can stay after a power cut: you can delete it. |

### In `%LOCALAPPDATA%\pier`

| File or folder | What it holds | When it is deleted |
|---|---|---|
| `logs\pier-YYYY-MM-DD.log` | [The logs](#logs), a file a day | When Pier starts, after the days set in **Keep log files for** (7 by default) |
| `worktrees\` | The copies of projects made for conversations and agents. **They can hold work that is nowhere else.** | When you discard one. A copy in which an agent left nothing is removed by itself. |
| `find\` | The copies made by "Find what broke it", with the files git ignores, such as `.env` | At the end of the search. Leftovers go at the next start. |
| `Browser-<number>\` | The working folder of the browser. Its profile is private: cookies and history are not kept. | The next time a Pier window opens the browser |
| `Browser-files-<number>\` | The same, for the window that shows Word files and PDFs. It is apart from the browser: no site reaches it. | The same |
| `voice\` | What [dictation](message-box.md#dictate) needs, 700 MB. What you say is a file there while it is turned into words. | Never: delete the folder to get the room back, and Pier asks again at the next dictation. Your voice is deleted once the words are written. |
| `fonts\` | JetBrains Mono, if your PC does not have it | Never |
| `frames.csv` | One line per frame drawn, written 120 at a time, only if you start Pier with `PIER_FRAMES` | Never: it grows until you delete it |

An agent's instructions are also written in `%TEMP%\pier-agent-*` and deleted when the agent ends.

In a project's folder, Pier itself writes only what you ask for: a file you edit in Pier, the instructions you write in **Projects**, an add-on you install for that project, what you do in the **Git** tab, and the files a restore puts back or removes. A copy adds a branch named `pier/…` to the project's repository.

## Pi's files that Pier changes

They are in `%USERPROFILE%\.pi\agent`, or in the folder named by `PI_CODING_AGENT_DIR`. Pi uses them without Pier too.

| File | What Pier changes in it |
|---|---|
| `auth.json` | The keys you add, replace or remove |
| `settings.json` | The model and thinking of new conversations (`defaultProvider`, `defaultModel`, `defaultThinkingLevel`), and the skills you turn off (`skills`). Pi itself writes the list of packages when you install or remove one. |
| `models.json` | The servers you add |
| `mcp.json` | The MCP servers you add, and `pier-browser`, the entry that lets Pi drive Pier's browser. Pier adds it or brings it up to date at each start. Turned off, it stays off. |
| `trust.json` | The projects you trust |
| `skills\` | The skills you install or delete. Pier also lists, turns off and deletes those in `%USERPROFILE%\.agents\skills`, which other programs may use. |
| `AGENTS.md`, `SYSTEM.md`, `APPEND_SYSTEM.md` | What you write in **Settings** > **Projects** > **Every project** |
| `sessions\` | The conversations. Pi writes them. Pier moves one to the Recycle Bin when you delete it and confirm. |

A project can have the same kinds of files in its `.pi` folder, and skills in `.agents\skills`.

A conversation is a `.jsonl` file in `sessions\`, in a folder named after the project's path. It holds everything: messages, pictures, commands and what they printed. Pier lists only the conversations in this place. If you moved Pi's sessions elsewhere with Pi's own settings, they do not show.

## Journal

Each time a conversation opens, Pier starts a file in `%APPDATA%\pier\journal`. It records what Pi's own file does not: what was asked and what you decided.

It is a text file with one JSON object a line. Each line has `event` and `ts` (the time, in milliseconds since 1970, written as text). The file's name is such a time too: `<milliseconds>.jsonl`.

| `event` | What it says |
|---|---|
| `tab_opened` | The folder, the preset, the conversation opened again |
| `session_file` | Pi's file for this conversation |
| `run_started`, `run_ended` | A run, and how it ended: `completed`, `stopped`, `failed` |
| `stop_requested` | You pressed Stop |
| `approval_requested` | What was asked: the command, the path or the arguments; the warnings; the size of the change (`+12 -3`); the time limit |
| `approval_decided` | `allowed`, `refused`, `expired` (no answer in time), `dropped` (the run ended first) |
| `auto_decided` | `auto-allowed` or `auto-denied`, and by what (the mode, an allowed command) |
| `checked` | [The project's check](projects.md#check-after-changes): `passed`, `failed` or `unknown` |
| `checkpoint`, `checkpoint_restored` | A restore point made or used |
| `forked`, `pi_exited`, `tab_closed` | A fork, the end of Pi, the conversation closed |

The journal never holds the text of a change, nor the options Pi was started with. It does hold commands and paths, as they were asked: a secret written inside a command is there too. Nothing in the journal is blanked, and no file is ever deleted by Pier. You can delete them while Pier is closed.

## Logs

Pier writes what happens in `%LOCALAPPDATA%\pier\logs`, one text file a day. **Settings** > **System** > **Diagnostics** shows the last lines and sets how much is written.

| **Logs** | What is written |
|---|---|
| **Errors** | Pier's own errors, and the lines of Pi's error output that hold the word "error". A failed tool or a refused model request is **not** written at this level. |
| **Normal** | Errors, failed tools and model errors, and a short line for each event: Pi started and in which folder, a run, a tool and its time, a model's answer and its tokens, an approval with its command, a page's site |
| **Everything** | Also every line exchanged with Pi. **The text of your conversations is then in the log.** What you type in answer to an extension's question is left out. |

Before a line is written, Pier blanks:

- the value that follows a name ending in key, token, secret, password, passwd, authorization, cookie or credential;
- what follows `Bearer`;
- words that start like a known key, of which the first 4 characters stay (`sk-`, `ghp_`, `github_pat_`, `AIza`, `AKIA` and others) and have 16 characters or more;
- the name and password in an address (`https://name:password@…`);
- long blocks of data, 200 characters or more, shown by their size.

This catches common forms, not every secret. For the browser, only the site is written, never the full address.

A line is cut at 2,000 characters. Nothing in the logs leaves your computer. The bug report only copies text to the clipboard: see [Troubleshooting](troubleshooting.md#send-a-bug-report).

## Environment variables

You need none of them to use Pier. To set one for a single start, in PowerShell:

```powershell
$env:PIER_RENDERER = "glow"; .\pier.exe
```

Read by Pier:

| Variable | Effect |
|---|---|
| `PIER_RENDERER=glow` | Draws with OpenGL for this start, whatever the settings say |
| `PIER_FRAMES` (any value) | Shows the frame meter and writes each frame in `%LOCALAPPDATA%\pier\frames.csv` |
| `PIER_TEXT=natural` | With **Sharp text**, draws letters as browsers do instead of as Windows' classic programs do |
| `PIER_ALLOWLIST` | Another file in place of `allowlist.json` |
| `PIER_ROLES` | Another file in place of `roles.json` |
| `PI_CODING_AGENT_DIR` | Pi's folder, in place of `%USERPROFILE%\.pi\agent` |
| `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`, `DEEPSEEK_API_KEY`, `NVIDIA_API_KEY`, `MISTRAL_API_KEY`, `GROQ_API_KEY`, `XAI_API_KEY`, `CEREBRAS_API_KEY`, `TOGETHER_API_KEY`, `FIREWORKS_API_KEY` | A provider's key. Pi uses it; the **Models** page says which variable it comes from. |

Set by Pier for the Pi it starts, and so for the commands Pi runs:

| Variable | Why |
|---|---|
| `PIER_BROWSER` | The local address of Pier's browser |
| `PIER_APPROVALS_EXTENSION`, `PIER_MODELS_EXTENSION` | The extensions each agent must load too |
| `PIER_EXE` | The path of `pier.exe`, which reads and makes documents for Pi |
| `PIER_APPROVAL_TIMEOUT_MS` | The time limit of a request, in milliseconds (`0`: none) |
| `GIT_CONFIG_COUNT`, `GIT_CONFIG_KEY_n`, `GIT_CONFIG_VALUE_n` | Two git settings for safety: `safe.bareRepository=explicit` and `core.fsmonitor=false`. They come after the ones you set, which stay. |

The variables for building and testing are in [Development](development.md#environment-variables-for-development).

## Back up

1. Close Pier.
2. Copy `%APPDATA%\pier`: your settings, projects, restore points and journal.
3. Copy `%USERPROFILE%\.pi\agent`: your conversations, instructions, skills, servers and keys. This copy holds keys in plain text: keep it somewhere safe.
4. Look in `%LOCALAPPDATA%\pier\worktrees`. If a copy holds work, merge it or commit it first. These folders are tied to their repository by git, so a plain copy elsewhere keeps the files but not the link.

To restore, close Pier and put the folders back. Conversations and restore points are tied to the full path of the project's folder: a project that has moved does not find them.

## Reset

Close Pier first.

| To reset | Delete |
|---|---|
| Every setting | `%APPDATA%\pier\settings.json` |
| The allowed commands | `%APPDATA%\pier\allowlist.json`: the default list applies again |
| The allowed sites | `%APPDATA%\pier\sites.json` |
| The roles and extra accounts | `%APPDATA%\pier\roles.json` |
| The names, icons, checks and order of projects | `%APPDATA%\pier\projects.json` |
| The restore points | `%APPDATA%\pier\checkpoints`. They cannot be recovered. |
| The journal and the logs | `%APPDATA%\pier\journal`, `%LOCALAPPDATA%\pier\logs` |

## Remove everything

1. In Pier, merge or discard the copies you no longer need, in the **Git** tab. Discard deletes the copy and its branch. See [Discard a copy](git.md#discard-a-copy).
2. In **Settings** > **Accounts**, sign out if you want the code hosts' tools to forget your accounts.
3. Close every Pier window.
4. Delete `%APPDATA%\pier` and `%LOCALAPPDATA%\pier`. This deletes the restore points, unsent messages and any copy that is left. It cannot be undone.
5. Remove Pier in **Installed apps**, in the settings of Windows. If you built it yourself, delete its source folder, with `pier.exe`.
6. If you keep Pi without Pier, remove the `pier-browser` entry from `%USERPROFILE%\.pi\agent\mcp.json`: it only works when Pier starts Pi.
7. If you do not keep Pi, uninstall it, then delete `%USERPROFILE%\.pi`. This deletes your conversations and keys.

If you deleted a copy's folder by hand, run `git worktree prune` in its project to make git forget it.
