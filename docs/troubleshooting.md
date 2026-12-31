# Troubleshooting

This page helps when something does not work: where to look first, how to report a bug, and what each message of Pier means.

- [Where to look first](#where-to-look-first)
- [Health](#health)
- [Diagnostics](#diagnostics)
- [Send a bug report](#send-a-bug-report)
- Messages, by moment: [starting Pi](#starting-pi), [sending a message](#sending-a-message), [answers and models](#answers-and-models), [agents](#agents), [approvals](#approvals), [restore points](#restore-points), [find what broke it](#find-what-broke-it), [files](#files), [git](#git), [accounts](#accounts), [browser](#browser), [film](#film), [dictation](#dictation), [add-ons](#add-ons), [servers and models](#servers-and-models), [presets](#presets), [updates](#updates), [settings and Pier's files](#settings-and-piers-files)
- [Performance and memory](#performance-and-memory)
- [Known limits](#known-limits)

In the messages below, `…` stands for a name, a path or a number.

## Where to look first

1. Read the red card or the notice in the conversation. **Details** shows the whole text of the provider's answer.
2. Open **Settings** > **System** > **Health**. A red line says what is missing.
3. Open **Settings** > **System** > **Diagnostics** and click **errors only**.
4. If the card says "Pi has quit.", click **Open again** on it. Pi starts again on this conversation, with its history and what you were writing.

## Health

**Settings** > **System** > **Health** says whether what Pier needs is there. The checks run when the page first opens, not when Pier starts. **Check again** runs them again.

The line at the top says **All good**, **Running, with 2 errors to look at** or **1 thing needs you**.

| Card | What it shows | Worry when |
|---|---|---|
| **Pi** | **Ready**, **Idle** (no conversation open) or how many have stopped; the version of Pi | A conversation has stopped |
| **Frames** | The usual time to draw a frame, the frames a second, and how many took more than 16.7 ms | The time is yellow: above 8 ms. A few late frames are normal. |
| **Browser** | **Ready** and the version of WebView2, or **Missing** | Missing |
| **Errors** | How many since Pier started | |

| Check | If it fails |
|---|---|
| **Node** | "Not found on PATH: MCP servers started with npx will not run." Install Node.js, then restart Pier. Pi can still work: its installer brings a Node of its own. |
| **npx** | It comes with Node. Without it, Pier's browser tools for Pi do not start either. |
| **MCP servers** | Each server turned on for all projects, and when it last answered or failed. "Not called since Pier started" is normal: Pi starts a server when one of its tools is used. This page does not start them. |
| **Models** | The last answer of a provider. "No answer yet since Pier started." is normal before the first message. |

The last 5 errors are below, each with **See in Diagnostics**.

## Diagnostics

**Settings** > **System** > **Diagnostics** shows the last 600 lines Pier wrote down, live. Older lines are in the files: **Open the logs folder**.

- Click a source to filter: `pi`, `approval`, `browser`, `mcp`, `frames`, `pier`.
- **errors only** hides the rest.
- The pause button keeps the lines still while you read.

To catch a problem that comes back:

1. Set **Logs** to **Everything**.
2. Make the problem happen.
3. Copy the report, then set **Logs** back to **Normal**.

With **Everything**, the log holds the text of your conversations. See [Logs](data-and-privacy.md#logs) for what each level writes and what is blanked. Do not use **Errors** to look for a problem of a model or a tool: at that level, neither their failures nor their answers are written. **Health** then says "Not called…" and "No answer yet…" whatever happens.

## Send a bug report

1. In **Diagnostics**, click **Copy a bug report**. The text goes to the clipboard. Nothing is sent.
2. Paste it in a text editor and **read it**. Keys and tokens are blanked, but folder names, commands and the path of your backdrop picture can be in it. With **Everything**, so can your messages.
3. Remove what is private.
4. Open an issue in Pier's repository, paste the text, and say what you did, what you expected and what happened.

The report holds the version of Pier and its commit, the versions of Windows and Pi, the log level, your settings, and the last 400 lines.

## Starting Pi

| Message | Cause | What to do |
|---|---|---|
| **Starting Pi…** does not end | Pi is loading, or an extension or an MCP server is slow to start | You can write meanwhile. If it lasts, look in Diagnostics, source `pi`. |
| "Cannot start Pi: …" | Node was not found, or Windows refused to start it | Install Pi with its own installer, then open the conversation again |
| "Pi has quit." right after opening | Pi is not where Pier looks for it, or Pi failed to start | Pier starts `%USERPROFILE%\.pi\agent\bin\pi-launcher.js`, where Pi's installer puts it. Another install of Pi is not found. Read the `pi` lines in Diagnostics. |
| "this folder holds npx.cmd, which Windows would run instead of the real one. Rename or delete it, then open the folder again" | The project has, at its top, a program with the name of one Pi uses (`node`, `npm`, `git`, `gh`, `powershell`, `docker` and others, as `.exe`, `.com`, `.cmd` or `.bat`). Opening the folder would run it without asking. | Check where that file comes from. Rename or delete it. |
| "This conversation is open in another Pier window. Go on there, or close it there and open it here again." | Two Pi writing one conversation would damage it | Close it in the other window |
| "Other Pier windows cannot see that this conversation is open here: …" | Pier could not write in `%APPDATA%\pier\open` | Do not open the same conversation twice |
| "Pier cannot write its log of requests: …. The conversation is not affected." | The [journal](data-and-privacy.md#journal) could not be written: a full disk, or no right to write | Free some space |
| "Extension …: …" | One of Pi's extensions failed. Pi goes on without it. | Update or remove the package it comes from: see [Add-ons](add-ons.md) |
| "Conversation not loaded: …", "Unreadable history message (…)." | Part of the conversation's file could not be read | The rest is shown. The file itself is not changed. |

## Sending a message

The messages that start with "Not sent", and those that put your text back in the box, are in [When a message is not sent](message-box.md#when-a-message-is-not-sent). The others:

| Message | Cause | What to do |
|---|---|---|
| "Cannot send: Pi has quit", "Cannot send: Pi is not running", then "Your message is back in the message box." | Pi stopped | Click **Open again** on the card "Pi has quit.", then send it again |
| "Nothing left to edit: Pi had already read the queue." | The waiting messages were read before you could edit them | Send a new message |
| "No summary made: there is nothing new to shorten yet." | The conversation is short, or was summed up a moment ago | Nothing |
| "No summary made: …" with another reason | The provider refused or failed | Read the reason, then ask again |
| "Summary stopped." | You stopped the run while Pi was making the summary | Ask for it again if you want it |
| "Waiting messages not taken back: …" | Pi refused to give back the messages it had not read | Read the reason. They stay in Pi's queue. |
| "Image not attached: …: … MB, more than 10 MB" | The picture is too big | Make it smaller |
| "Image not attached: not a PNG, JPEG, GIF or WebP image" | Another kind of file | Convert it |
| "File list unavailable for @: …" | The files could not be listed after `@` | Is git installed? You can still add a file with the **+** button. |

## Answers and models

![A red card in a conversation: the provider says too many requests were sent, with Error 429, a Retry button and Details](images/error-card.jpg)

When a provider refuses a request, a red card gives its message, its code and a button.

- **Retry** sends your last message again.
- **Go on** takes its place when Pi had already done part of the work: Pi carries on from where it stopped, so nothing is done twice.
- **Open again** shows when Pi itself has quit.
- **Fix in settings** shows when the cause is a key or a sign-in. It opens **Models**.

| Code or message | Usual cause | What to do |
|---|---|---|
| Error 401 or 403, "No API key found" | A missing, wrong or expired key or sign-in | **Fix in settings**, then open a new conversation: an open one keeps the key it started with |
| "No model selected" | No model is set, or its provider has no key | Choose a model in the message box, or in **Settings** > **Models** |
| Error 402, or a message about credit or quota | No credit left with the provider | Add credit there, or choose another model |
| Error 429 | Too many requests, or a limit of your plan | Wait, or choose another model |
| Error 500, 503, 529 | The provider is down or overloaded | Wait, then **Retry** |
| "No answer: …. Trying again in … s (… of …)." | A passing failure. Pi tries again by itself. | Nothing |
| "The answer was cut: the model reached its length limit." | The model's own limit for one answer | Ask Pi to go on |
| "… hit its limit. Pi goes on with ….", "… has no credit left. …", "… needs a new key or sign-in. …" | A model of the role ran out. The next one of the list took over. The first is left aside for 30 minutes. | Nothing, or fix its account |
| "No model of the … role can answer: choose one, or add a key, in Pier's Settings › Models." | Every model of the role is unknown or has no key | Do what it says |
| "Model not changed: …", "Thinking level not changed: …", "Name not changed: …", "Pi answered with an error: …" | Pi refused what you asked | Read the reason; nothing has changed |

While Pi works on a request, a second subscription (not a key) of the same provider never takes over from the first. See [Backup models](models-and-agents.md#backup-models-when-a-model-runs-out).

## Agents

What went wrong with an agent shows on its line in the conversation, and Pi is told.

| Message | Cause | What to do |
|---|---|---|
| "Unknown agent "…". Agents: …." | Pi named an agent that does not exist | Nothing: Pi is given the list of those that exist. Your own agents are read from [their folder](models-and-agents.md#your-own-agents). |
| "The agent did not start: … holds …, which Windows would run instead of the real one…" | The agent's folder has, at its top, a program such as `npx.cmd` | Check where that file comes from. Rename or delete it. |
| "The agent ended without answering (exit …)" | Its Pi stopped too early | Read the text that follows, and the `pi` lines in Diagnostics |
| "Pier's approval extension was not found: the agent was not started." | The extension's file is gone from `%APPDATA%\pier` | Open a new conversation: Pier writes the file again |
| "Too many parallel tasks (…); at most 8." | Pi asked for more than 8 agents in one call. The line says "Pi's call of agents failed". | Nothing: Pi is told the limit |
| "Not run: the project's agents were not approved." | You refused the project's own agents | See [Agents of a project](models-and-agents.md#agents-of-a-project) |

## Approvals

| Message | Cause | What to do |
|---|---|---|
| "Denied, no answer in time: …", or "No answer in time: …" for a question | The time set in **Deny a request left unanswered after** ran out | Send a message to let Pi try again, or choose **Never** in **Settings** > **Approvals** |
| "Refused in Plan mode: …" | In **Plan**, Pi may only read | Choose another mode in the message box |
| A command you allowed still asks | It joins several commands, holds a variable or a redirection, names a path outside the project, or looks risky | Normal: only plain commands pass. See [Approvals](approvals.md#allowed-commands). |
| Every command asks, even `git status` | `allowlist.json` is broken: a broken file allows nothing | Correct the file, or delete it to get the default list back |
| "Cannot open the allowed commands: …" | The file could not be created or opened | Check that `%APPDATA%\pier` can be written |
| ""…" was not added to the allowed commands: …" | The file could not be written or read | The command ran this time. Check `allowlist.json`. |
| "Another request also changes this file. It is not shown here." | Two changes to one file wait; the preview shows only one | Answer them one by one |
| "Pier cannot see which files this tool touches" | The tool comes from an MCP server or an extension | Read its arguments before you allow it |
| "(preview unavailable: …)", "(preview skipped: large file, …)", "… preview cut: … lines not shown" | The file is over 2 MB, on the network, or longer than 2,000 lines; or the change is over 3,000 lines | See [Reading a card](approvals.md#reading-a-card) |
| The click does nothing for a moment | A new request ignores clicks for 0.4 second, so a double click cannot approve it | Click again |
| Pi says "Not written: the file changed while this waited for the user." | You or a program changed the file meanwhile | Nothing: Pi reads it again |

## Restore points

Restore points need git. How they work: [Restore points](restore-points.md).

| Message | Cause | What to do |
|---|---|---|
| "No restore point: cannot run git (…); is git installed?" | Git is missing | Install Git for Windows, then restart Pier |
| "No restore point: too big to save: … (limits 20000 files, 500 MB); a .gitignore can leave build output out" | The new and changed files are over the limit | Add a `.gitignore` that names the folders made by tools (`node_modules`, `target`, `dist`) |
| "No restore point: folder too big to save (checked a few minutes ago); add a .gitignore" | The same, not tried again for 5 minutes | The same |
| "Not in this restore point, in use by another program: …" | A program holds the file | Close it before the next message if that file matters |
| "Not restored: wait until the run ends.", "Not restored: another tab on this folder is running." | Files would change under a working Pi | Stop the run, or wait |
| "Restore failed: this restore point is gone: it was older than Settings says to keep" | See **Keep restore points for** | It cannot be recovered |
| "Restore failed: the current files could not be saved first: …" | Pier saves your files before it puts old ones back. It could not, so it changed nothing. | Read the reason: disk space, size, git |
| "Left as they are: …" | Some files were not put back; each has its reason: another program uses it, a `.gitignore` changed, a git repository of its own | Close the program, then restore again |
| "Not forked: …" | A run is going, here or in another tab on this folder; Pi no longer has that message; or the files could not be restored | Read the reason |
| "Files restored. Pi does not know: tell it if needed." | Not an error. Pi still thinks the files are as it left them. | Say it in your next message |

The message itself is sent even when no restore point could be made.

## Find what broke it

The answers **It works now**, **It does not work at any point tried**, **No sure answer** and **Search stopped** are explained in [When it names nobody](restore-points.md#when-it-names-nobody). The reasons shown with them:

| Message | Cause | What to do |
|---|---|---|
| "the command names the project's own folder. Leave it out: Pier already runs it in the copy" | The command would test your files, not the copy | Remove the path |
| "the folder … keeps a git history of its own, so restore points do not hold its files" | A repository inside the project | Not supported |
| "no file changed since the first restore point" | There is nothing to compare | |
| "the command did not end after 10 minutes" | The time limit of one try | Use a shorter command |
| "The program stopped by itself. …" | With **I check**: the program closed, often because the project is already open elsewhere | Close it there, then start again |

## Check after changes

| Message | Cause | What to do |
|---|---|---|
| "Not checked: the command did not end after 10 minutes." | The time limit of the [check](projects.md#check-after-changes) | Use a shorter command, one that ends by itself |
| "Not checked: cannot run it…" | Windows could not start the command, or the folder is gone | Check the command in the project's page |
| "Check failed", though the project worked before | The command failed before Pi's changes too, or needs something that is not there (a program, a server) | Run it yourself in the folder |

## Files

| Message | Cause |
|---|---|
| "Too big to open here (… MB)." | A text over 4 MB |
| "Too big to show here." | A picture over 32 MB |
| "Not a text file.", "Not UTF-8 text." | Pier shows text in UTF-8, and pictures. See [What opens, and what does not](files-and-changes.md#what-opens-and-what-does-not). |
| "Cannot read it: …" | Another program holds the file, or you may not read it. Pier tries again. |
| "Not saved: …" | The file could not be written. Your text stays on the page. |
| "Pi or another program changed this file." | It changed while you were editing. Choose which version to keep. |

When you change a Word, Excel or PowerPoint file, Pier can also say:

| Message | What to do |
|---|---|
| "It is signed, and a change would break the signature. Nothing is saved." | Change it in its own program, which removes the signature |
| "Part of a table of contents was deleted. Undo that, or delete all of it" | Press Ctrl+Z, or delete the whole table of contents |
| "What was typed is for the file as it was before: nothing is saved." | Copy what you typed, then read the file again |
| "This formula is not complete, or has a mistake" | Correct it, or press Escape |
| "Excel will work it out as it opens the file" | Nothing. Pier does not know this function, and keeps the last result, pale |
| "Pier knows no function …" | Check its name, in English or in French. Pier would not save a formula that Excel cannot read |
| "Some rows there are hidden", "Some of these rows are hidden" | Show the rows in Excel first, or choose another place |
| "This cell is locked, the sheet is protected" | Remove the protection in Excel |
| "… change it in Excel", "… can only be written in Excel" | Pier shows this kind of cell or formula, and does not change it |

When Pi reads or makes a document ([Word, Excel, PowerPoint and PDF](files-and-changes.md#word-excel-powerpoint-and-pdf)), the step says why it failed:

| Message | What to do |
|---|---|
| "This document could not be read: …" | The reason follows: one of the lines below, or another |
| "Protected with a password, or saved in the format of before 2007.", "Protected with a password." | Open it in its own program and save it without a password, or in the present format |
| "The file is damaged.", "Windows cannot read this PDF: it may be damaged." | Check that it opens in its own program |
| "Too big to open here…" | Pier reads files up to 200 MB. Open this one in its own program |
| "Not written: …. If it is open in another program, close it there." | Close it in Word, Excel, PowerPoint or the PDF reader, then ask Pi again |
| "WebView2 did not start: …", "WebView2 did not print: …" | A PDF is made with WebView2. See [Health](#health). |

## Git

When git itself refuses, Pier shows git's own first error line. Messages about pushing are in [Push, pull and publish](git.md#push-pull-and-publish), those about a copy in [Merge a copy back](git.md#merge-a-copy-back). Others:

| Message | What to do |
|---|---|
| "A file is in conflict: settle it first" | Correct the file, then commit |
| "Not merged: …, a git repository of its own, changed…" | Commit in that repository yourself |
| "Not discarded: the copy has changed meanwhile" | Look again at what would be lost, then discard |
| "Not discarded: a program is open in …. Close it, then try again" | Close the terminal, editor or server that uses the copy |
| "Discarded, but … is still there", "Close what still runs in …, then try again" | The branch is gone and the folder is held. Close the program, then delete the folder. |
| "Too many worktrees with this name" | Discard old copies, or start the message with other words |
| **Not signed in to GitHub**, or a push refused | Sign in: **Settings** > **Accounts** |

## Accounts

| Message | What to do |
|---|---|
| "gh is not installed" (or `glab`, `tea`) | Click **Install gh**. It uses winget, in a window you see. |
| "gh gave no code in 30 s…" | Check the network, then try again |
| "no answer from the browser in 15 minutes", "no account appeared in 15 minutes" | Start again, and finish on the page that opens |
| "signed in, but gh shows no account" | Run `gh auth status` in a terminal to see why |

## Browser

| Message | Cause | What to do |
|---|---|---|
| "The browser could not start: …" | WebView2 is missing or damaged | Install or repair the Microsoft Edge WebView2 Runtime. Then type an address again. |
| "Only web addresses open here: …" | A `file:` address or another kind | Open the file in Pier's **Files**, or serve it on `localhost` |
| "The local network is off in Pier's browser: …" | A machine of your network, such as a router or a NAS | Use your own browser. Only this computer (`localhost`) is reachable. |
| "Downloads are off in Pier's browser: …" | Pier's browser refuses every download | Use **Open in your browser** |
| A site asks you to sign in each time | The profile is forgotten when the last browser tab closes | Normal |
| "no page could take Pi's connection in 20 s: is a conversation open?" (in Diagnostics) | Pi asked for the browser and no page could open | Open a browser pane yourself, then ask Pi again |
| "Pi's browser tools are not set up: …" (in Diagnostics) | Pi's `mcp.json` could not be written, often because it has comments or a mistake | Correct the file, then restart Pier |
| "could not download @playwright/mcp …" (in Diagnostics) | No network, or npm is missing | The version already set up stays in use |
| "Your browser did not open: …" (in Diagnostics) | Windows could not open your own browser | Copy the address by hand |

## Film

| Message | What to do |
|---|---|
| "Windows gave no picture of “…”. A game in full screen may need its windowed mode." | Put the game in a window, then film again. |
| "Cannot film “…”: …" | The window closed or refused. Choose it again. |

A film ends by itself after 1 minute and keeps the last 5 seconds, in 6 pictures at most.

## Dictation

| Message | What to do |
|---|---|
| "No microphone found" | Plug one in, or turn it on in Windows' **Settings** > **System** > **Sound**. |
| "The microphone gave only silence. …" | Check that it is not muted. In Windows' **Settings** > **Privacy & security** > **Microphone**, let desktop apps use it. |
| "Another program is using the microphone" | Close the call or the recorder that has it. |
| "Windows does not give the microphone (error …). …" | Look at the same privacy page. |
| "Too short: click, speak, then click again" | It is not a button to hold: one click starts, another ends. |
| It stops before you are done | It stops after two seconds without a word. Click the microphone again: the next words follow the first. |
| It does not stop by itself | Something near you sounds like a voice, a video for example. Click the microphone. |
| "No words heard" | Speak closer, or choose another microphone in Windows' sound settings. |
| "The download failed: …" | Click the microphone, then **Download**: it goes on from where it was. |
| "What was downloaded is not the expected file: it was deleted. Try again." | Try again. If it comes back, something on your network changes downloads. |
| "The dictation's engine needs Microsoft's Visual C++ Redistributable (x64), …" | Install it from Microsoft's site. |
| "The dictation's engine failed: …" | Read the line in Diagnostics. Delete `%LOCALAPPDATA%\pier\voice` to download it again. |

## Add-ons

| Message | What to do |
|---|---|
| "cannot reach the network: …", "… did not answer" | Check the network. GitHub limits how many anonymous requests an address can make in an hour: wait, then try again. |
| "Some skills could not be read: …" | The others are shown. Try again later. |
| "a skill named … is installed there already" | Delete the installed one first |
| "this skill is too large to install from here" | Over 5 MB or 300 files. Copy its folder by hand into `%USERPROFILE%\.pi\agent\skills`. |
| ""…" is not a server name: letters, digits, _ and - only" | Choose another name |
| "A server named "…" is already there: remove it first" | Remove it, or use another name |
| ""…" is not a GitHub repository (owner/name)" | Type `owner/name` |
| "Pier cannot start this one: it is neither an address nor an npm or PyPI package." | Follow the server's own instructions, then add its command by hand |
| "Pi skips this project's .pi files until you trust it. …" | Click **Trust** only for a project you trust: its extensions and agents then run without asking |
| "Pi could not do it", "cannot run Pi: …" | Run the same thing in a terminal to read the whole answer: `pi install …` |

## Servers and models

In **Settings** > **Models**, for a server on your PC:

| Message | What to do |
|---|---|
| "Nothing answers at …: is the server started?" | Start Ollama, LM Studio or the other server, and check the address |
| "The server answered 404 to …/models." | The address is often missing `/v1` at its end |
| "The server has no model loaded." | Download or load a model in the server |
| "The server's answer is not HTTP.", "The server's list of models is not JSON.", "The server gave no list of models." | Another program answers at this address, or it does not list its models. Check the port, or type the models' names. |
| "Finding models works with a local http:// address; type them instead." | Type the models' names, one a line |
| "The address starts with http:// or https://.", "It needs an id.", "Add at least one model." | Fill in the form |
| "The id takes letters, digits, - _ and . only." | Correct the **Id** |
| "A provider "…" is already in models.json." | Choose another **Id** |
| "…. Pier leaves this file as it is: edit it by hand (it has comments, or a mistake)." | Pi accepts comments in `models.json`, but Pier would lose them, so it does not touch the file |

## Presets

An error in `presets.json` shows where the presets are listed. "Cannot open presets.json: …" shows when the file could not be created or opened.

| Message | What to do |
|---|---|
| "a preset has no name" | Add `name` |
| ""…": unknown thinking level "…"" | Use one of the levels it lists |
| ""…": cwd must be a full path …" | Write the whole path, such as `C:\\work\\blog` (two backslashes in the file) |
| ""…": folder … does not exist" | Correct the path |
| "… is invalid …" | A comma or a quote is wrong, or a key is not known. The keys are in [Presets](models-and-agents.md#the-file). |

## Updates

| Message | What to do |
|---|---|
| "Could not check …" | No network, or npm did not answer. Try **Check now** later. |
| "no version found: check again" | Click **Check now**, then **Update** |
| "… is not a git repository any more" | Pier updates itself from the folder it was built from. That folder was moved or deleted. Get the source again and [build it](development.md#build-and-run). |
| "git pull: …" | The folder has commits or changes of its own that stop a simple update. Settle them with git, then **Try again**. |
| "cargo build: …" | The build failed: Rust is missing or too old, or the disk is full. Run `cargo build --release` in the folder to read the whole error. |
| "the build left no …" | The build ended without `pier.exe`. Often an antivirus: look at its history. |
| "could not download @playwright/mcp …" | npm is missing or has no network |
| "Pi could not update" | Run `pi update --self` in a terminal |
| **Relaunch Pier** closes Pier, which does not come back, and the update is offered again | Pier 0.1.0, 0.1.1 and 0.1.2 cannot update themselves. Download [the last installer](https://github.com/superbagel9079/pier/releases/latest/download/pier-setup.exe) and open it, once. Your settings and conversations stay. |
| **Relaunch Pier** opened the old version | The new build could not be put in place. The old program is put back. Close every Pier window, then update again. |
| "Windows protected your PC", when you open `pier-setup.exe` | The file is not signed. If it comes from [Pier's releases](https://github.com/superbagel9079/pier/releases), click **More info**, then **Run anyway**. |

## Settings and Pier's files

| Message | Meaning |
|---|---|
| "… is invalid, defaults used: …; it was kept as …" | The file had a mistake. Pier started with the defaults and kept a copy named `….invalid.json`. Correct the copy, close Pier, then put it back under its first name. |
| "cannot read …", "settings not saved: …" | Another program holds the file: an antivirus or a sync tool. Pier did not write over it. |
| "Archive list not saved: …", "projects not saved: …" (in Diagnostics) | The same, for the archived conversations, and for the projects of the left column |
| "Not deleted: it is open in another Pier window." | Close the conversation there first |
| "Not deleted: Windows could not move it to the Recycle Bin (code …)" | The file is held or the Recycle Bin is off for that disk. Nothing was deleted. |
| "Could not prevent sleep: …" | Windows refused. Pi's work stops if the PC sleeps. |
| "left.json was not written: …" (in Diagnostics) | What you are writing is not kept if Pier stops. Copy it elsewhere. |

When you close Pier with a file not saved, or with a message that could not be kept, Pier asks first.

## Performance and memory

- **Which memory is Pier's.** In the Task Manager, each open conversation also has a Pi (Node), and the browser has its own WebView2 processes. Pier alone takes about 100 MB at rest with DirectX 12, most of it for the graphics driver. Each conversation's Pi comes on top, about 100 MB, and [goes after 10 minutes without use](conversations.md#conversations-at-rest).
- **To use less**, close the conversations started with a preset and the programs Pi left running: these do not go to rest. Close the browser tabs. **Renderer: OpenGL** also uses less, but froze one PC when its window was resized.
- **If scrolling is not smooth**, turn on **Settings** > **System** > **Diagnostics** > **Frame meter** and look at the number while you scroll. Then, in **Appearance**, turn off **Drift**, choose the backdrop style **Off**, or set **Animations** to **Off**. A frame that takes more than 50 ms is written in the log, source `frames`.
- **If the window is blank, flickers or freezes**, start Pier once with OpenGL. In PowerShell, in the folder of `pier.exe`:

  ```powershell
  $env:PIER_RENDERER = "glow"; .\pier.exe
  ```

  If that helps, set **Renderer** to **OpenGL**, and update your graphics driver.
- **"DirectX 12 did not start (…): OpenGL instead"** in the log: Pier changed by itself. Update the graphics driver.
- **If sending takes long**, "Saving a restore point before sending…" shows. A big folder without a `.gitignore` is slow to save.
- **If the letters look grey or soft**, see **Sharp text** in [Settings](settings.md#text).

- **A program you have just installed is not seen by Pi.** Windows gives its place to programs started afterwards: close Pier and open it again.

## Known limits

- Pier runs on Windows only.
- Pi must be installed by its own installer, for your Windows user.
- Only the conversations in Pi's default folder are listed.
- A moving GIF shows its first picture only.
- Widgets, titles and prefilled editor text that some of Pi's extensions show in a terminal are not shown in Pier.
- The installer is not signed, so Windows warns before it opens it. See [Install Pier](getting-started.md#install-pier).
