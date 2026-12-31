# Approvals

Pi can write files and run commands on your computer. This page explains when Pier stops Pi to ask you first, how to answer, and what this protects against.

- [What asks and what does not](#what-asks-and-what-does-not)
- [Answer a request](#answer-a-request)
- [Reading a card](#reading-a-card)
- [Modes](#modes)
- [Allowed commands](#allowed-commands)
- [Risky commands](#risky-commands)
- [Outside the project](#outside-the-project)
- [Protected places](#protected-places)
- [Questions from Pi](#questions-from-pi)
- [Requests in other conversations](#requests-in-other-conversations)
- [Unanswered requests](#unanswered-requests)
- [Agents' requests](#agents-requests)
- [What is recorded](#what-is-recorded)
- [What this protects against, and what it does not](#what-this-protects-against-and-what-it-does-not)

## What asks and what does not

In a new conversation, the mode is **Supervised**: every tool that writes or runs something waits for your answer.

| What Pi does | Asks? |
| --- | --- |
| Read a file, search in files, find files, list a folder (Pi's built-in `read`, `grep`, `find`, `ls`) | No |
| The same, on a network path (`\\server\share\...`) | Yes (refused in **Plan**). Touching such a path can send your Windows credentials to that server. |
| Look for one of its own tools (Pi's `tool_search`) | No |
| Look at the page in Pier's browser: page content, screenshot, console messages, network requests, wait for something | No |
| The same, saving the result to a file | Yes (refused in **Plan**) |
| Click, type or open a page in Pier's browser | Yes, except on [allowed sites](browser.md#allowed-sites) |
| Write or edit a file | Yes, except in **Accept edits** (see [Modes](#modes)) |
| Make a document (`make_document`: [Word, Excel, PowerPoint and PDF](files-and-changes.md#word-excel-powerpoint-and-pdf)) | Yes, except in **Accept edits**, when it takes the place of no other file |
| Run a command (`bash` or `powershell`) | Yes, except [allowed commands](#allowed-commands) |
| Use a tool from an MCP server or an extension | Yes |
| Call [agents](models-and-agents.md) | Yes |
| Ask you to sign in to a code host | Yes, with its own card (see [Git](git.md#pi-asks-you-to-sign-in)) |

Pier itself runs one command without asking: the [check](projects.md#check-after-changes) you wrote for the project, if you wrote one. It can run code that Pi has just written.

A tool passes without asking only when it is the real one. If an extension replaces Pi's `read` with its own version, that version asks.

Reads never ask, even outside the project folder. See [the limits](#what-this-protects-against-and-what-it-does-not).

## Answer a request

![A conversation in the light theme. Above the message box, a card says "Run cargo test" with the buttons Deny, Always and Allow.](images/conversation-light.jpg)

The request shows as a card above the message box. It stays there while you scroll, open a file or read the changes. Pi waits.

| Button | Key | What it does |
| --- | --- | --- |
| **Allow** | Alt+Y | Runs it this once. |
| **Always** | Alt+A | Runs it, and adds the start of the command to the [allowed commands](#allowed-commands). Pi no longer asks for commands that start that way, in any project. Shown only for [some commands](#what-the-always-button-adds). |
| **Allow site** | Alt+A | For Pier's browser: Pi clicks and types on this site without asking, in this conversation or always. Alt+A chooses this conversation. See [Allowed sites](browser.md#allowed-sites). |
| **Deny** | Alt+N | Does not run it. Pi is told "The user refused this." and goes on from there. |

When several requests wait, the oldest shows first and the card says how many more there are ("2 more waiting").

Details:

- For the first 400 milliseconds after a card appears, its buttons and keys do nothing. A click or key meant for something else cannot approve it.
- The keys do nothing while a dialog, the search or a full-size picture covers the conversation.
- If you press Allow and Deny at the same moment, Deny wins.
- Stopping the run cancels every request that waits. None of them runs.
- What you approved cannot be changed afterwards: Pier locks the tool's input once you allow it.
- If a file changes while Pi waits to write it whole, the write is not done, even if you allow it. Pi is told to read the file again. An edit still goes through, because it only replaces the text it finds.

## Reading a card

The title says what Pi wants to do: **Run**, **Write**, **Edit** or **Make** (a document), followed by the command or the path. Long ones show **Run a command**, **Write a file** or **Edit a file**, with the text below. An agent's request starts with the agent's name ("worker: Run ..."). A tool from an MCP server names the tool and the server.

The command is always shown in full, however long it is.

A write or an edit comes with a preview of the change: removed lines in red, added lines in green. Some previews are partial, and say so:

| What the preview says | Why |
| --- | --- |
| "file too big for a preview" | The file is over 2,000,000 bytes. |
| "preview skipped: large file" | A whole-file write with more than 2,000 lines before or after. |
| "preview around the changes only" | An edit in a large file. |
| "not previewed", with the number of lines | One of the changes is too long to compare. The others are shown. |
| "approximate preview" | The text to replace was not found exactly as Pi wrote it. |
| "preview cut" | The preview is over 3,000 lines. The number of lines not shown is given. |
| "preview unavailable: network path" | Pier does not read a network path before you allow it. |
| "same content" | The file already has this content. |

A card can also carry these remarks:

- **Risky:** with the reason, in red. See [Risky commands](#risky-commands).
- A line for each package a command installs. See [Packages](#packages).
- **Outside the project:** or **May touch files outside the project:**, with the paths, in red. See [Outside the project](#outside-the-project).
- **Pier cannot see which files this tool touches**, for tools from MCP servers and extensions. Their arguments are shown in full instead.
- **Another request also changes this file. It is not shown here.** Two requests touch the same file: the preview does not include the other one's change.

On the left of the card, a still yellow dot means there is no time limit. A ring that empties means there is one. See [Unanswered requests](#unanswered-requests).

## Modes

The mode decides what passes without asking, in one conversation. To change it:

1. Open the mode menu in the message box, after the **+**. It carries the name of the current mode. In a narrow window it is a shield icon.
2. Pick **Supervised**, **Accept edits** or **Plan**.

![The mode menu of the message box, open, with Supervised, Accept edits, Plan and Edit allowed commands.](images/menu-mode.jpg)

| Mode | Reads | Writes and edits in the project | Commands | Everything else |
| --- | --- | --- | --- | --- |
| **Supervised** | Pass, except on a network path | Ask | Ask, except allowed ones | Ask |
| **Accept edits** | Pass, except on a network path | Pass, except in [protected places](#protected-places) | Ask, except allowed ones | Ask |
| **Plan** | Pass, except on a network path (refused) | Refused | Refused, even allowed ones | Refused, agents included |

In **Plan**, Pi is told that it is read-only and that it should describe the change instead. Two things still work in this mode: looking at the page in Pier's browser, and the card that asks you to sign in to a code host.

In **Accept edits**, making a document in the project passes like an edit if no file has its name, or if Pi made that file earlier in the same session and nobody changed it since. Over any other file it asks.

Details:

- A change of mode applies at once, even in the middle of a run. Agents at work in the conversation change with it.
- The mode belongs to one conversation. A new conversation and a fork start in **Supervised**. You can choose another mode on the New conversation page before you send the first message.
- A mode does not last beyond the session: when Pi starts again, it is back to **Supervised**.
- Pi cannot change its own mode. Only you can, from Pier.

## Allowed commands

Allowed commands run without asking, in every project, in **Supervised** and **Accept edits**. In **Plan** they are refused like the others.

### See or change the list

1. Open the mode menu in the message box and choose **Edit allowed commands…**. The same file opens from **Settings** > **Approvals** > **Allowed commands** > **Edit…**.
2. Add or remove lines, then save the file.

Pier reads the list again at each command, so a change applies at once. There is nothing to restart.

The file is `%APPDATA%\pier\allowlist.json`:

```json
{
  "commands": ["git status", "git diff", "npm test"]
}
```

As long as this file does not exist, these commands are allowed: `ls`, `dir`, `pwd`, `git status`, `git diff`, `git log`, `git show`, `Get-ChildItem`, `Get-Location`. Opening the list from Pier creates the file with them. Deleting the file brings them back.

If the file is broken (a missing comma, for example), no command is allowed: everything asks. Pier does not overwrite a broken file. **Always** then says that the command was not added, and why. The command still runs that one time.

### What the Always button adds

**Always** adds the program and its subcommand, not the whole command: `cargo test --release` adds `cargo test`, and `ls -la` adds `ls`. Its tip names what is added. Pier offers it only for these commands:

| Program | Offered for |
| --- | --- |
| Listing | `ls`, `dir`, `pwd`, `Get-ChildItem`, `gci`, `Get-Location` |
| `git` | `status`, `diff`, `log`, `show`, `blame`, `ls-files`, `rev-parse`, `describe`, `shortlog` |
| `cargo` | `build`, `check`, `test`, `clippy`, `fmt`, `doc`, `bench`, `tree`, `metadata` |
| `npm`, `pnpm` | `test`, `ls`, `outdated` |
| `yarn` | `test` |
| `go` | `build`, `test`, `vet` |
| `dotnet` | `build`, `test` |

It is not offered when the command would not pass by the [matching rules](#the-exact-matching-rules) anyway: a risk, a path outside the project, a quote, a pipe. Nor is it offered for several commands joined by `&&`, or for a program given by its path (`./x`).

You can add any other command to the file by hand. Think before adding one that runs whatever follows it, such as `python`, `node`, `npx` or `npm run`: every command that starts that way would then pass.

Building and testing run the project's own code. If Pi can edit that code without asking, an allowed `npm test` runs what Pi wrote.

### The exact matching rules

A command passes only if every one of these is true. Otherwise it asks.

1. It goes through Pi's own `bash` or `powershell` tool, not one replaced by an extension.
2. It starts with an entry of the list, whole word by whole word, with the same capitals. `git status` allows `git status -s`, but not `git statusx` nor `git stash`.
3. It has no [risk reason](#risky-commands).
4. It contains none of these characters: `;` `|` `&` `<` `>` `` ` `` `$` `(` `)` `%` `!` `{` `}`, nor a line break. The only exception is `&&`, see below.
5. It names no path outside the project.
6. The words after the entry contain only letters without accents, digits, and `_ . , + = @ / -`. So no quotes, no `\`, no `:`. None starts with `/`, and none has a `..` part.
7. None of those words names a [protected place](#protected-places). Options such as `--exclude=...` and `--ignore=...` may.

Several commands joined by `&&` pass if each one passes by itself, for example `cargo test && git status`. They ask if one of them could change what the next one does. This concerns:

- `cd`, `export`, `set`, `alias`, `source`, `printf`, `eval`, `mv`, `ln`, `ren` and the like;
- their PowerShell equivalents, such as `Set-Location`, `Set-Variable` and `Import-Module`;
- a variable set in front (`NAME=value`);
- a word starting with `@`.

So `cd src && git status` asks, even if both `cd` and `git status` are in the list.

| Command, with `git status`, `cargo test` and `ls` allowed | Result |
| --- | --- |
| `git status -s` | Passes |
| `cargo test --release` | Passes |
| `ls src && git status` | Passes |
| `git status \| tee out.txt` | Asks: a pipe |
| `git status > out.txt` | Asks: writes to a file |
| `ls ..` | Asks: outside the project |
| `ls $HOME` | Asks: a variable |
| `cargo test --output=x` | Asks: risk reason |

## Risky commands

Pier looks for known dangerous patterns in a command and shows **Risky:** with the reason, in red. A command with a risk reason always asks, even if it is in the allowed commands.

| Reason shown | Examples |
| --- | --- |
| "deletes recursively" | `rm -r`, `Remove-Item -Recurse`, `del /s`, `rd /s` |
| "runs downloaded or generated code" | `curl ... \| sh`, `iex`, `Invoke-Expression` |
| "rewrites or discards git history" | `git push --force`, `git push origin +main`, `git reset --hard`, `git clean -f` |
| "hidden or direction-changing characters: what runs may differ from what you read" | Invisible characters in the command |
| "elevated" | `sudo`, `runas`, `doas`, `Start-Process -Verb RunAs` |
| "writes to a file or a disk" | `--output`, `dd of=`, `mkfs`, `format` |
| "stops the machine" | `shutdown`, `reboot`, `Restart-Computer`, `Stop-Computer` |
| "runs a program its arguments name" | `find -exec`, `git grep -O`, `go test -exec`, `--config`, `--script-shell` |

A [document](#modes) that Pi makes over an existing file carries the same red remark: "replaces the file that is there".

For a command, this is a hint based on its text, not a guarantee:

- A command without a red remark can still do harm. Read it.
- Some harmless commands are marked too. The word `format` and the option `--config` are enough, so `npm run format`, `git log --format=%h` and `jest --config x` are shown as risky and always ask.

### Packages

A model sometimes invents the name of a package, and someone may have published a harmful one under that name. When Pi wants to install a package, or run one with `npx`, Pier asks the public site about it first: npm, PyPI or crates.io. The card says how many people download it and since when it exists (PyPI does not give the downloads):

> react: 279.7M downloads a week

The remark is red, and the command always asks, even if it is in the allowed commands, when the package:

- is not on the site;
- was first published less than 30 days ago;
- has fewer than 500 downloads a week on npm, or 100 on crates.io;
- was taken down by npm, or has nothing published on PyPI.

A small or a new package can be a good one, and a well-known one can be harmful: this only tells you where to look. What else to know:

- Pier reads the names in the command. It does not see the packages listed in a file, such as `package.json` or `requirements.txt`.
- It waits 4 seconds at most. After that the card says "not checked", and an allowed command runs.
- A package from a private registry is not checked, and its name is not sent. Pier knows it by the command's options, `.npmrc` (in the folder and in your own), `pip.ini` and the usual environment variables.

## Outside the project

Pier compares the paths a tool names with the conversation's folder.

- For a write, an edit or a document to make, Pier knows the file. The card says **Outside the project:** with the path. Links are followed, so a link inside the project that leads elsewhere counts as outside.
- For a command, Pier reads the text and guesses. The card says **May touch files outside the project:**. It recognises `..`, `~`, `$HOME`, `%USERPROFILE%`, drive letters, `/c/...` paths and network paths. A script that builds a path by itself is not noticed.
- For other tools, Pier cannot tell, and says so.

Something outside the project always asks, in **Supervised** and in **Accept edits**. You can allow it.

## Protected places

Some files are run later by git, by Pi or by an ordinary command. Changing one of them would let code run without a request. So a write to these places asks even in **Accept edits**, and an allowed command that names one asks:

- the folders `.git`, `.pi`, `.agents`, `.husky` and `.githooks`;
- the files `.gitattributes`, `.gitmodules` and `.gitconfig`;
- programs that would run in place of the real one: `git`, `gh`, `glab`, `tea`, `node`, `npm`, `npx`, `bun`, `bunx`, `deno`, `uv`, `uvx`, `python`, `python3`, `py`, `docker`, `bash`, `powershell`, `pwsh`, `where` and `taskkill`, with the extension `.exe`, `.com`, `.cmd` or `.bat`. For a write they count in any folder, for a command only at the top of the project;
- Pier's own data folder, which holds the allowed commands;
- a link that Pier cannot follow.

For a write or an edit, these ask too:

- at the top of the project, files named `HEAD`, `config`, `packed-refs`, `commondir` or `gitdir`;
- any file named like a git hook, such as `pre-commit` or `post-checkout`.

The card does not say that this is why it asks.

For the same reason, Pier does not start Pi, nor an agent, in a folder that holds one of these programs at its top (`python`, `python3` and `py` do not count here). It says "this folder holds git.exe, which Windows would run instead of the real one", with the name of the file. Rename or delete the file, then open the folder again.

## Questions from Pi

Some of Pi's extensions ask you something other than a yes or a no. The card then shows the question with a row for each choice, or a text field.

![A card with the question "Which database should the blog use?", three choices one under the other, and a Skip button.](images/question-choice.jpg)

- Click a choice to answer.
- In a text field, type your answer, then **Send**. The field cannot be empty. Enter also sends when the field has one line.
- **Skip** (Alt+N) lets Pi go on without an answer.

An extension that asks a yes or no question shows its own title and text, with **Allow** and **Deny**.

An extension can set a time limit on its question. A ring then empties on the card, and at the end the question is skipped ("No answer in time").

Limits: extensions that draw their own screen in a terminal do not work in Pier, and what an extension adds around the message box or in the window title does not show. A question with choices or a text field asked from inside an agent is cancelled by itself. Only yes or no questions reach you from an agent.

Pi also asks here when a conversation or a day reaches the [spending limit](models-and-agents.md#set-a-limit) you set. This card has no **Skip**: Alt+N stops Pi, as **Stop here** does.

## Requests in other conversations

A conversation that waits for you is marked with a yellow dot on its tab. To find them:

- the tray icon in the rail (**Waiting for you**) shows how many wait. Click it for the list: what Pi asks in each conversation, then those where Pi has finished and you have not looked yet. Click a line to go there;
- the **Overview** tab of the right column lists them under **Waiting for you**, or **Also waiting** when the open conversation has one too. Click the text to go to the conversation;
- the window title says how many wait ("Pier · 2 waiting for approval").

In the **Overview** list, you can answer without leaving the conversation you read. The cross denies the request, or skips the question. The check allows it, but shows only when the request fits on one line and has nothing more to read. When there is a change to preview, a risk, a path outside the project or a tool Pier cannot check, a **Read** button takes its place and brings you to the card. For a question, the button is **Answer**. As on a card, these buttons do nothing for 400 milliseconds after the list changes.

When the conversation that waits is not in sight, the taskbar button flashes. When Pier is not the window in front, Windows also shows a notification: click it to go to that conversation. To turn both off, open **Settings** > **Conversations** and, under **Call me back**, turn off **When a request waits**. It is on by default.

## Unanswered requests

By default, a request waits until you answer, however long that takes.

To have requests denied by themselves:

1. Open **Settings** > **Approvals**.
2. Set **Deny a request left unanswered after** to **30 s**, **1 min**, **2 min** or **Never** (the default), or write your own at the foot of the menu: `45 s`, `5 min`, `1 h`, from 10 seconds to a day. A number alone is minutes.

The choice applies to conversations started from then on. It does not cover the questions that extensions ask, nor **Run the project's own agents?**: those wait for you.

With a limit, a ring empties on the card. In the last 10 seconds it turns red and shows the seconds left. When the time is up, the request is denied, one second before Pi itself would give up. Pi is told that you did not answer, that this is not a refusal, and that it must not work around it but say what it needs and stop.

The computer can go to sleep while Pi waits for you.

## Agents' requests

An [agent](models-and-agents.md) is a separate Pi, started by the first one. It has the same approvals:

- Its requests show in the conversation that called it, with the agent's name in front.
- It works in the conversation's mode, and follows when you change it.
- "Inside the project" means the agent's own folder. When agents work in parallel in their own copies, each copy is that agent's folder.
- If Pi asks for an agent to work in a folder outside the project, the card that starts the agent warns you.
- An agent does not start if its approvals cannot be loaded.
- Agents defined by the project itself (in `.pi/agents`) ask **Run the project's own agents?** first, unless you trust the project. See [Projects](projects.md).

What an agent did without asking (allowed commands, accepted edits) is not listed in the conversation. What was refused is.

## What is recorded

In the conversation, a step that ran carries a mark that says why it could: "allowed by you", "allowed command", "accept edits" or "read-only". What did not run is a line of its own: "Denied", "Denied, no answer in time", "Refused in Plan mode", "Skipped" or "No answer in time". An answered question is "Answered".

Pier also writes every request and every decision in a journal on your computer. See [Data and privacy](data-and-privacy.md).

## What this protects against, and what it does not

What Pier does:

- Pi always starts with Pier's approval extension. Until it has answered, Pier sends nothing ("Not sent: Pi is not ready yet.").
- If anything goes wrong while a request is prepared or shown, the answer is no.
- git started by Pi ignores two settings that a project could use to run a program (`core.fsmonitor`, and repositories hidden inside the project).
- Closing a conversation ends its Pi and everything it started. What is still running after 3 seconds is stopped by force.

What it does not do:

- **It is not a sandbox.** Once you allow a command, it can do everything your Windows account can do: any file, the network, other programs.
- Reading is not limited to the project. Pi can read any file your account can read, and what it reads goes to the model's provider, without [the keys and passwords Pier recognises](data-and-privacy.md#hidden-keys-and-passwords). Only network paths ask.
- The **Risky:** and **May touch files outside the project:** remarks come from the text of the command. They miss what a script does inside.
- An allowed `npm test` or `cargo build` runs the project's code, whatever that code does.
- Other extensions you install run inside Pi with the same rights as Pi. Their tools ask before they run, but the extension's own code does not. Install only what you trust. See [Add-ons](add-ons.md).

To undo what Pi did to your files, see [Restore points](restore-points.md). It covers the project's files only, not what a command did elsewhere.
