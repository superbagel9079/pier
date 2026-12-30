# Projects

A project is a folder that Pi works in. This page explains how to add, arrange and remove projects, and how to tell Pi what it must know about each one.

- [Add a project](#add-a-project)
- [Talk without a project](#talk-without-a-project)
- [The list of projects](#the-list-of-projects)
- [Name, icon and colour](#name-icon-and-colour)
- [Tell Pi how to work](#tell-pi-how-to-work)
- [Check after changes](#check-after-changes)
- [Trust](#trust)
- [Remove a project](#remove-a-project)
- [Where this is kept](#where-this-is-kept)
- [If Pi does not start in a folder](#if-pi-does-not-start-in-a-folder)

## Add a project

There is no form to fill in. A folder becomes a project when you open a conversation in it.

In the left column, **Conversations**:

1. Click **+** (**Open a folder…**) at the top.
2. Choose the folder. A conversation opens in it at once.

On the New conversation page:

1. Click the first button above the message box. It shows the current folder.
2. Choose a recent folder, or **Other folder…** (Ctrl+O) for a new one.
3. Write your message and send it.

![The New conversation page, with the folder button above the message box and three projects in the column](images/new-project.jpg)

The second button, **This folder**, lets Pi work in a separate copy of the repository. See [Work in a separate copy](git.md#work-in-a-separate-copy).

Pi can read and change the files of the folder you choose. What it must ask first depends on the [mode](approvals.md). Choose the folder of your project, not your whole user folder.

## Talk without a project

To ask a question that has nothing to do with files, choose **No folder** in the folder menu of the New conversation page.

Pi then works in an empty folder that belongs to Pier, `%APPDATA%\pier\no-folder`. If Pi creates files, they are there. These conversations are listed together in the column, under **No folder** and a speech bubble. The group shows only when it has a conversation. It has no name, icon or instructions to set.

## The list of projects

The left column, **Conversations**, lists your projects, and under each its conversations. It shows every project with an open conversation, and the 10 folders you opened last. An older project comes back when you open its folder again.

| To | Do this |
| --- | --- |
| See a project's conversations | Click the project. Click again to fold it. |
| Start a conversation in it | Point at the project and click the **+** that appears. |
| Change the order | Drag the project up or down. |
| Change its name, icon or instructions | Right-click it, then **Edit project…** |
| Remove it | Right-click it, then **Remove from Pier…** |

- A new project goes to the top. After that, the order is yours: opening or closing conversations never moves a project.
- All projects are folded each time Pier starts.
- When the column is folded, only the marks of the projects show. See [The column folded](conversations.md#the-column-folded).
- When Pier starts, it leaves out the projects whose folder is missing (a USB key taken out, a folder moved). They come back at the next start with the folder there.

Renaming, pinning, archiving and searching conversations is in [Conversations](conversations.md).

### The Projects page

**Settings** > **Projects** lists all of them:

![The Projects page of the settings: Every project first, then two projects with their folders](images/settings-projects.jpg)

- **Every project** comes first. It holds what Pi is told everywhere.
- Each project shows its folder, how many conversations are open in it, and "folder missing" if the folder is not there.
- At the right, it names the instruction files the project has.

Click a project to open its page. The arrow goes back to the list, and the folder button opens the project in Explorer.

## Name, icon and colour

These help you tell projects apart. They are kept in Pier only. The folder on your disk is not renamed, and Pi does not see them.

1. Right-click the project and choose **Edit project…**.
2. Under **Look**, change what you want. It is saved at once.

| Setting | Choices |
| --- | --- |
| **Name** | Any text. Empty, the folder's name is used. |
| **Icon** | **Its first letter**, one of the icons, or a picture of yours. |
| **Colour** | One of 8 colours, or **Auto**: Pier chooses one from the project's name. |

To use a picture, click **Choose a picture…** (**Another picture…** once you have one). It can be a PNG, JPEG, WebP, GIF or BMP file. A square of 128 × 128 pixels or larger is best. Another shape is cut to its middle square. Pier keeps a copy of at most 128 × 128 pixels, so you can delete the original. **Remove the picture** goes back to the icon or letter.

## Tell Pi how to work

Pi can read instructions at the start of every conversation: your conventions, the commands to run, what to avoid. You then do not have to repeat them.

1. Open the project's page (right-click the project, **Edit project…**).
2. Under **How Pi works here**, choose **Instructions**.
3. Write in plain words. For example:

   ```markdown
   This is the blog of a bakery. Texts are in French.
   Run `npm test` after each change.
   Never edit the files in `public/`: they are generated.
   ```

4. Click **Save** (Ctrl+S). **Revert** goes back to what is on disk.

New conversations read the new text. For instructions that apply to all your projects, do the same in **Settings** > **Projects** > **Every project**.

### The three files

| Choice | File in a project | File for every project | What it does |
| --- | --- | --- | --- |
| **Instructions** | `AGENTS.md` | `~\.pi\agent\AGENTS.md` | What Pi must know. This is the one you want in most cases. |
| **Add to the prompt** | `.pi\APPEND_SYSTEM.md` | `~\.pi\agent\APPEND_SYSTEM.md` | Added at the end of Pi's system prompt: rules it holds to more firmly. |
| **Replace the prompt** | `.pi\SYSTEM.md` | `~\.pi\agent\SYSTEM.md` | Replaces Pi's whole system prompt, with the description of its tools. For experts: Pi may work worse without its own. |

`~` is your user folder, `%USERPROFILE%`. If the `PI_CODING_AGENT_DIR` environment variable is set, it replaces `~\.pi\agent`.

How they combine:

- Pi reads the instructions of **Every project** first, then the project's.
- For the two prompt files, the project's file replaces the one of **Every project**.
- The two prompt files of a project count only if the project is [trusted](#trust). Its `AGENTS.md` is read in any case.

Which instructions file Pier edits:

1. `AGENTS.override.md`, if there is one.
2. Else `AGENTS.md`.
3. Else `CLAUDE.md`, if there is one and no `AGENTS.md`.
4. If there is none, saving creates `AGENTS.md`.

### Good to know

- These files are in the project's folder. If you use git, your team gets them with the rest.
- Saving an empty text deletes the file. Pier then says "No file: Pi uses its own".
- If Pi or another program changed the file while you were writing, Pier does not overwrite it. Copy your text, click **Revert**, then put your text back.
- "Can't be read" means the file is locked or is not in UTF-8. Pier then does not save over it.
- Pier asks about text you did not save before it closes.
- These are instructions, not locks. Pi follows them most of the time. To prevent something, use [approvals](approvals.md).

## Check after changes

Pi can say that it is done when the project no longer works. Give the project a command that tells, such as its tests, and Pier runs it by itself each time Pi has changed files. The check uses no tokens. Only a repair does.

It is off until you write a command.

1. In the left column, right-click the project and choose **Edit project…**.
2. Under **How Pi works here**, write the command in **Check after changes**, for example `cargo test` or `npm test`.
3. Click **Save**, or press Enter.

To turn it off, empty the field and save.

### What happens

1. Pi is done, and files changed since your message. Pier runs the command in the project's folder. **Pier checks the project** shows under the answer, with **Stop**.
2. The command ends with exit code 0: **Checked: … passed**. Pi is told nothing.
3. It ends with another code: Pier sends Pi the end of what it printed (60 lines or 3000 bytes at most) and asks it to fix what it broke. The conversation shows **Check failed: … Pier asked Pi to fix it.** Click the line to read what Pi was given. Then the check runs again.
4. Pier asks **twice at most** for one message of yours. If the check still fails, it stops there and shows the end of the output, with **Ask Pi to fix it** and **Check again**.

What you asked still holds during a repair. If you told Pi not to touch the tests and the repair needs it, Pi is told to change nothing and say what is needed. It is an instruction to the model, not a lock: the [mode](approvals.md#modes) decides what Pi can do without asking.

If Pi changes nothing, Pier does not check the same files again.

Pier calls you back once the check is over, not before. The notification says whether it passed.

### Good to know

- **Pier does not ask before it runs this command**, in any mode: you wrote it yourself. It runs in the project's real folder, with the rights of your account. It also runs what Pi has just written, such as a test, even if you would have refused Pi that command. Do not use a command that deploys, sends mail or changes real data.
- What Pi does to fix the project asks as usual, by the [mode](approvals.md#modes).
- When no file changed, or in **Plan**, there is no check. Files that git ignores do not count.
- After **Stop** or an error, there is no check: it comes after Pi's next run.
- If you write to Pi during a check, the check stops, and starts again when Pi is done.
- While another conversation works in the same folder, the check waits.
- The command has 10 minutes. Beyond that Pier says **Not checked**, and tells Pi nothing.
- It runs through `cmd`, without a window, at a lower priority, and cannot ask you anything. Pier sets `CI=false` and `NO_COLOR=1`.
- In a [separate copy](git.md#work-in-a-separate-copy) of the project, Pier uses the project's command. The copy has no `node_modules` and no other file git ignores until something puts them there.
- Without git on the computer, Pier cannot see which files changed. It then checks after each run where Pi used more than its reading tools.

To find what broke a project some messages ago, use [Find what broke it](restore-points.md#find-what-broke-it).

## Trust

A project can contain settings for Pi in a folder named `.pi`: extensions, skills, MCP servers, prompt files, agents. In a project that comes from someone else, those files are theirs. Pi skips them until you trust the project.

If the project has such files, its page shows:

> Pi skips this project's .pi files until you trust it. Its extensions and agents then run without asking.

The line shows only when there is something to trust: in `.pi`, a `settings.json`, `mcp.json`, `SYSTEM.md` or `APPEND_SYSTEM.md` file, or an `extensions`, `skills`, `prompts` or `themes` folder; or an `.agents\skills` folder in the project or a folder above it.

1. Look at what is in the `.pi` folder. An extension is code that runs with your rights.
2. If you trust it, click **Trust**.

Trust applies to new conversations. It also covers the folders inside the project. It does not change what Pi's own tools must ask: that is the mode.

**Pier has no button to take trust back.** To do it by hand, open `%USERPROFILE%\.pi\agent\trust.json`, delete the entry of the folder, and start a new conversation. If Pi's setting `defaultProjectTrust` is `always`, every project is trusted and the line does not show, except for a folder that `trust.json` refuses.

Agents that belong to a project are in [Agents of a project](models-and-agents.md#agents-of-a-project), and its add-ons in [Add-ons](add-ons.md#everywhere-or-in-one-project).

## Remove a project

Removing a project takes it off Pier's list. **It deletes nothing**: the files, the instructions and Pi's conversations stay on your disk.

1. Close the conversations that are open in it.
2. Right-click the project and choose **Remove from Pier…**.
3. Choose **Click again to remove**.

You can also use **Remove** at the bottom of the project's page. It asks once more.

To bring the project back, open its folder again. Its name, icon, colour, check and conversations come back with it. Its pinned conversations are no longer pinned.

## Where this is kept

| File | What it holds |
| --- | --- |
| `%APPDATA%\pier\projects.json` | The order of the projects, their names, icons, colours and checks, and the pinned conversations. |
| `%APPDATA%\pier\project-pictures\` | Copies of the pictures you chose. |
| `%APPDATA%\pier\recent.json` | The last folders you opened, 40 at most. Pier shows 10 of them. |
| `%APPDATA%\pier\no-folder\` | Where Pi works for **No folder** conversations. |

If `projects.json` cannot be read, Pier copies it to `projects.invalid.json` and starts a new one. More in [Data and privacy](data-and-privacy.md).

## If Pi does not start in a folder

Pier refuses to start Pi in a folder that has, at its top, a program with the name of a tool Pi uses, such as `git.exe`, `npx.cmd` or `node.exe`. Windows would run that file instead of the real tool. A folder sent by someone else could use this to run code on your computer.

Pier then says: "this folder holds npx.cmd, which Windows would run instead of the real one. Rename or delete it, then open the folder again".

Other problems are in [Troubleshooting](troubleshooting.md).
