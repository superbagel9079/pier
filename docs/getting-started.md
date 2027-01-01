# Getting started

This page explains what Pier is, how to install it and start it, and how to go through a first conversation from start to end.

- [What Pier is](#what-pier-is)
- [What you need](#what-you-need)
- [Install Pier](#install-pier)
- [Build Pier yourself](#build-pier-yourself)
- [The first launch](#the-first-launch)
- [Give Pi a model](#give-pi-a-model)
- [Your first conversation](#your-first-conversation)
- [The parts of the window](#the-parts-of-the-window)
- [Words used in these pages](#words-used-in-these-pages)
- [Graphics: DirectX 12 or OpenGL](#graphics-directx-12-or-opengl)
- [If something does not start](#if-something-does-not-start)

## What Pier is

[Pi](https://www.npmjs.com/package/@earendil-works/pi-coding-agent) is a coding agent: a program that talks to an AI model, reads the files of a folder, changes them and runs commands to do what you ask. On its own, Pi runs in a terminal.

Pier is a Windows application that drives Pi for you:

- Each conversation is a tab, with its own Pi behind it. Several can work at the same time.
- Pier starts Pi, shows what it does step by step, and stops it when you ask.
- By default, every tool that writes or runs something waits for your approval. See [Approvals](approvals.md).
- Before each of your messages, Pier saves the files of the folder, so you can put them back. See [Restore points](restore-points.md).

Pier contains no AI model and does not replace Pi. You need Pi on the computer, and a model Pi can use: a key or a sign-in with a provider, or a model server on your own computer. What the provider charges is between you and the provider.

## What you need

| What | What for | Required |
|---|---|---|
| Windows 10 or 11 | Pier uses functions of Windows that other systems do not have | Yes |
| Pi, installed with its managed installer | The agent itself. Pier looks for it at `%USERPROFILE%\.pi\agent\bin\pi-launcher.js` | Yes |
| Node | Runs Pi. Pier uses `%LOCALAPPDATA%\pi-node\current\node.exe` when it exists, otherwise the `node` found through the PATH | Yes |
| A recent stable Rust (edition 2024) | To build Pier from its source code | Only to [build Pier yourself](#build-pier-yourself) |
| git | [Restore points](restore-points.md), the list of files behind `@`, [worktrees and the Git tab](git.md) | Recommended |
| WebView2, part of Windows 11 | The [browser pane](browser.md) | Only for the browser |
| npx, which comes with Node | [MCP servers](add-ons.md) started with npx | Only for those servers |

Another install layout of Pi is not supported: there is no setting for its place.

## Install Pier

1. Install Pi first, with its own installer, if it is not there yet.
2. Download [pier-setup.exe](https://github.com/superbagel9079/pier/releases/latest/download/pier-setup.exe). All the versions are on the [releases page](https://github.com/superbagel9079/pier/releases).
3. Open the file. Windows may show **Windows protected your PC**: the file is not signed, so Windows does not know who made it. If you downloaded it from the address above, click **More info**, then **Run anyway**.
4. Follow the steps. Pier goes in `%LOCALAPPDATA%\Programs\Pier`, for your account only: no administrator is needed. It is then in the Start menu.

When a newer version is out, [Updates](settings.md#updates) says so and installs it. To remove Pier, use **Installed apps** in the settings of Windows. Your settings, conversations and restore points stay: see [Remove everything](data-and-privacy.md#remove-everything).

## Build Pier yourself

1. Open PowerShell in the folder of the Pier repository.
2. Run:

   ```powershell
   cargo run --release
   ```

The first build takes much longer than the next ones. The program is then `target\release\pier.exe`, and you can start it directly.

Everything written after `--` goes to every Pi that Pier starts. For example, to choose a model for all of them:

```powershell
cargo run --release -- --model openrouter/deepseek/deepseek-v4.1-flash
```

With the program itself, there is no `--`:

```powershell
pier.exe --model openrouter/deepseek/deepseek-v4.1-flash
```

To build a version for development, run the tests, or read how the code is laid out, see [Development](development.md).

## The first launch

Pier opens on the **New conversation** page. No conversation is open and no Pi is started yet.

Before your first message, two things are worth a check:

1. Click **Settings (Ctrl+,)** at the bottom left, then **System**. The **Health** page looks for Node, npx and WebView2, and shows in red what is missing. It looks for Node in the PATH only: if Node is red there but came with Pi, Pi still runs.
2. Go to **Models** and check that Pi has a provider. The next section says how.

Pier follows the light or dark theme of Windows. To change the theme, the font or the text size, see [Settings](settings.md).

## Give Pi a model

Pi needs a provider: a company that runs AI models, or a model server on your computer.

1. Open **Settings** > **Models** (Ctrl+, opens the settings).
2. Under **Providers and accounts**, click **Add a provider** and pick one in the list.
3. Depending on the provider:
   - with a key, paste it in the field **Paste the key**, then click **Save**;
   - with a ChatGPT or GitHub Copilot subscription, a window of Pi opens: type `/login` there and follow it;
   - for **Anthropic** (Claude), choose **Add key**, or **Sign in…** which opens the same window of Pi;
   - for a server on your computer (Ollama, LM Studio and others, under **Servers**), fill in the form and click **Save**.
4. Under **New conversations**, choose the **Model** that new conversations start with, or leave **Pi chooses**.

Conversations already open keep the keys they started with. A change is for the conversations started after it.

Every provider, account and role is explained in [Models and agents](models-and-agents.md).

## Your first conversation

![The New conversation page: the folder button, the "This folder" button, the message box, and two ideas under it](images/new-project.jpg)

1. **Open the page.** **New conversation** is there when Pier starts. Later, press Ctrl+T or click **New conversation (Ctrl+T)** at the top left.
2. **Choose a folder.** Click **Choose a folder**, then **Other folder…** (or press Ctrl+O), and pick the folder of your project, for example `C:\work\blog`. If it is only on GitHub, click [**From GitHub…**](conversations.md#start-from-github). Pi will work in this folder. To talk without any folder, pick **No folder**. The next times, the project you used last is already chosen.
3. **Say what you want** in the box **What should Pi do?**. For a first try, ask something that changes nothing, such as "Explain how this project is organised".
4. **Press Enter.** The conversation opens in a tab. **Starting Pi…** shows at the bottom of the message box for a moment, then your message goes.
5. **Watch Pi work.** Each step takes a line: what it thought, the files it read, the commands it ran. The line above the message box says what it does now, how many steps it took and for how long.
6. **Answer its requests.** When Pi wants to write a file or run a command, a card appears above the message box. Read it, then click **Allow** or **Deny**. Pi waits for as long as you need, unless you set a time limit in the settings. See [Approvals](approvals.md).
7. **Read the answer.** When Pi is done, its steps fold into one line and the answer stays. If Pi wrote or edited files, the line under the answer says how many, with **Show changes** and **Undo**.
8. **Go on.** Write the next message in the same box. Pi remembers what was said in this conversation.

To stop Pi at any time, press Escape or click the square at the right of the message box.

To close the conversation, click the × of its tab. Nothing is lost: it is saved, and you find it again in the left column. See [Saved conversations](conversations.md#saved-conversations).

## The parts of the window

![A conversation in Pier: the rail and the conversations on the left, the tabs at the top, the conversation in the middle with a request card, and the Overview on the right](images/conversation-light.jpg)

From left to right:

| Part | What it holds |
|---|---|
| The rail, the thin strip of icons | **New conversation (Ctrl+T)**, **Conversations** (shows or hides the left column), **Search (Ctrl+K)**, **Waiting for you** (counts the conversations that wait for your answer; a click lists them), and **Settings (Ctrl+,)** at the bottom |
| The left column, **Conversations** | Your projects, and under each its conversations, open and saved. Some of Pier's messages call it the sidebar. See [The left column](conversations.md#the-left-column) |
| The tabs, at the top of the middle | Open conversations, open files and browser pages. Then **+** for a new conversation and, once a conversation is open, a globe for a [browser page](browser.md) |
| At the right of the tabs | The git branch, when git follows the project and there is room. A red **Failed** or **Pi has quit** when that is the case. Then the button that hides or shows the right column, and **Layout** when several conversations are open. See [Panes](conversations.md#panes-several-conversations-at-once) |
| The conversation | Your messages on the right, what Pi does and answers on the left |
| The request card | What Pi asks to do now, above the message box. See [Approvals](approvals.md) |
| The message box | Where you write, with the **+** menu, the mode, the model and the context ring. See [The message box](message-box.md) |
| The right column | Five tabs: **Overview** (requests that wait, agents, context and cost), **Changes**, **Files**, **Restore** and **Git** |

The right column belongs to the conversation shown. In a window narrower than 1100 points, it shows only when you ask for it. Its tabs are explained in [Files and changes](files-and-changes.md), [Restore points](restore-points.md) and [Git](git.md).

To make more room:

- Click **Conversations** in the rail to fold the left column. The projects stay as small marks in the rail.
- Click **Hide the right side** at the right of the tabs. **Show the right side**, at the same place, brings it back.
- Drag the inner edge of either column to resize it.

Pier draws its own title bar. Drag the top of the window to move it, double-click it to maximize, and drag an edge to resize. The window cannot be smaller than 640 by 420 points.

The left column folds by itself when the window is narrower than 760 points. It still comes when you ask for it.

## Words used in these pages

| Word | Meaning |
|---|---|
| Project | A folder you opened in Pier |
| Conversation | What you and Pi say about a task, saved in one file |
| Run | What Pi does between your message and its last answer |
| Step | One thing Pi does in a run: read a file, change one, run a command |
| Tool | What Pi uses for a step: `read`, `edit`, `bash` and others |
| Mode | What Pi may do without asking, in this conversation |
| Restore point | The files of the folder as they were before one of your messages |
| Worktree | A copy of the project on a git branch of its own |
| Context | What the model can keep in mind at once. It is limited |
| Provider | Who runs the model: a company, or a server on your computer |

## Graphics: DirectX 12 or OpenGL

Pier draws its window with DirectX 12. If DirectX 12 does not start, Pier uses OpenGL (2.0 or later) instead and writes it in its log.

To use OpenGL every time:

- open **Settings** > **System** > **Advanced**, set **Renderer** to **OpenGL**, and start Pier again; or
- set the environment variable `PIER_RENDERER` to `glow` before starting Pier.

| | DirectX 12 | OpenGL |
|---|---|---|
| Memory at rest, from the project's README | About 215 MB | About 90 MB |
| Letters drawn by Windows (**Sharp text**) | Yes, when the graphics card allows it | No |
| Window that lets the desktop show through (**Clear**) | Yes | No |
| Known problem | None recorded | Froze a whole computer when its window was resized, with an Intel Arc graphics card |

## If something does not start

| What you see | What to do |
|---|---|
| **Cannot start Pi: …** in the conversation | Check that Pi is installed where Pier looks for it, and that Node is there. See [What you need](#what-you-need) |
| "this folder holds node.exe, which Windows would run instead of the real one", or the name of another program such as `git.exe` or `npm.cmd` | Pier refuses to start Pi there, for your safety. Rename or delete that file, then open the folder again |
| **Starting Pi…** does not go away | Pier sends nothing before Pier's own approval extension answers. See [Troubleshooting](troubleshooting.md) |
| **No model yet** in the model menu, or an error with **Fix in settings** | Pi has no key or sign-in. See [Give Pi a model](#give-pi-a-model) |
| **No restore point: …** in the conversation | Often, git is not installed. Your message is sent all the same |

More cases are in [Troubleshooting](troubleshooting.md).
