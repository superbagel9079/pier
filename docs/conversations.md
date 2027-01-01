# Conversations

This page covers a conversation from its start to its end: starting one, reading it, finding it again, and setting it aside. What you write and how you send it is in [The message box](message-box.md).

- [The New conversation page](#the-new-conversation-page)
- [Do it later](#do-it-later)
- [Conversations at rest](#conversations-at-rest)
- [Tabs](#tabs)
- [Panes: several conversations at once](#panes-several-conversations-at-once)
- [The left column](#the-left-column)
- [Saved conversations](#saved-conversations)
- [Search everywhere (Ctrl+K)](#search-everywhere-ctrlk)
- [Find in a conversation (Ctrl+F)](#find-in-a-conversation-ctrlf)
- [Reading a conversation](#reading-a-conversation)
- [Answers: copy, links, tables, images](#answers-copy-links-tables-images)
- [Move in a long conversation](#move-in-a-long-conversation)
- [Stop a run](#stop-a-run)
- [Errors, and trying again](#errors-and-trying-again)
- [Undo from here](#undo-from-here)
- [Fork a conversation](#fork-a-conversation)
- [Long conversations and summaries](#long-conversations-and-summaries)
- [Being called back](#being-called-back)
- [Closing, and coming back later](#closing-and-coming-back-later)
- [When Pi clones a repository](#when-pi-clones-a-repository)
- [Limits](#limits)

## The New conversation page

Open it with Ctrl+T, with **New conversation (Ctrl+T)** in the rail, or with the **+** after the tabs. It is also what Pier shows when it starts, with the project you used last already chosen.

![The New conversation page with its "New worktree" menu open: "This folder", "New worktree", and the note "A copy of the last commit, on its own branch"](images/new-worktree-menu.jpg)

To start a conversation:

1. Choose where Pi works.
2. Write your message in **What should Pi do?**.
3. Press Enter, or click the arrow.

You can send with an empty box: the conversation then opens and waits for your first message. The arrow is off while no folder is chosen (**Choose a folder first**).

### Choose the folder

The first button names the folder. Its menu holds:

| Choice | What it does |
|---|---|
| **No folder** (just talk) | A conversation about no project. Pi runs in an empty folder of Pier's own, `%APPDATA%\pier\no-folder` |
| **Recent** | Your recent folders, 10 at most. A folder that is not there now (an unplugged drive) is left out until it is back. With more than 8, a field **Filter folders** appears |
| **Other folder…** (Ctrl+O) | Opens the Windows folder picker |
| **From GitHub…** | Downloads a project, then chooses its folder. See [Start from GitHub](#start-from-github) |

### Start from GitHub

1. Open the folder menu and click **From GitHub…**. Your projects show, the ones changed last first, with those of your teams. The list holds 100.
2. Click one, or type a part of its name and press Enter. For any other project, paste its address. An address on GitLab, Forgejo or another git server works too.
3. **Downloading…** shows in the box. You can write your message meanwhile. The arrow comes on when the project is there.

The last row, **Into** and a folder, says where the project goes: beside the project you used last. Click it to choose another place, kept until you close Pier. The project gets a folder of its own there. If you have it there already, Pier opens it and downloads nothing. A folder of the same name that holds something else is not touched, and the reason shows in red.

The list needs `gh` and an account signed in. Without them, **Sign in to see your projects** opens the [accounts](git.md#sign-in-to-github-gitlab-or-forgejo). An address of a public project works without an account.

### This folder, or a worktree

When git follows the folder, a second button appears:

| Choice | What it does |
|---|---|
| **This folder** | Pi works right in your files. This is the default |
| **New worktree** | Pier makes a copy of the last commit, on a branch of its own. Pi works in the copy and your files do not move |

With **New worktree**, a third button, **from** and a branch name, chooses the branch the copy starts from.

**Compare**, at the end of the line, gives your message to two models, each in its own copy. See [Compare two models](models-and-agents.md#compare-two-models).

- What you have not committed is not in the copy, nor what git ignores.
- **Making the worktree…** shows meanwhile. You can leave the page: the conversation then starts by itself, without coming in front.
- If git fails, the reason shows in red under your message, and nothing is started.

Where the copy is, how its branch is named, how to bring the work back into your project and how to throw the copy away: see [Work in a separate copy](git.md#work-in-a-separate-copy).

### Mode, model and preset

- The mode button says what Pi may do without asking. It starts on **Supervised**. The three modes are in [Approvals](approvals.md).
- The model button says **Default model**: the one set in **Settings** > **Models**. Its menu holds your presets, then the models, then the **Thinking** level.

A **preset** is a model, a thinking level, tools, a folder and instructions under one name. Pick one under **Presets** to set them all; click it again to take it off. If you then pick another model, the button shows both names, and that model wins. **Write one…** creates the file of presets with an example, and **Edit presets…** opens it. The fields of that file are in [Models and agents](models-and-agents.md).

### Ideas under the box

While the box is empty, Pier proposes what makes sense at that moment:

| Idea | When it shows | What it does |
|---|---|---|
| **Open the N conversations from last time** | More than one conversation was open when Pier closed | Opens them all |
| **Work in** and a project | No folder is chosen. Up to 4 projects, each with its git state | Chooses that folder |
| **Open a folder…** (Ctrl+O) | No folder is chosen | Opens the folder picker |
| **Go on with** and a title | The folder has a saved conversation | Opens the last one |
| **Review what is not committed** | The project has files not committed | Writes a message to that effect in the box |
| **Explain the last commit** | Everything is committed | The same |
| **Explain how this project is organised** | The folder has no saved conversation | The same |
| **N scheduled requests** | [Requests wait for their hour](#do-it-later) | Opens their list |

An idea that writes a message does not send it: you can change it first.

### Leave the page

Press Escape, press Ctrl+W, or click another tab. The page closes only if a conversation is open to go back to. What you wrote and what you chose come back the next time you open the page. After a restart of Pier, only the text and the folder do.

## Do it later

A request can start by itself at an hour you choose, once or again and again.

1. Write the request, on the New conversation page or in an open conversation.
2. Click the clock beside the microphone (**Do it later**).
3. Write the time (`18:00`, `18h30` or `9`) and pick **Once**, **Every day**, **Monday to Friday** or **Every week**. For **Once** and **Every week**, pick the day too.
4. Click **Schedule**. The menu says when it starts first.

**Settings** > **Scheduled** lists them. There you can start one now, pause it or delete it. To change one, delete it and schedule it again.

When the time comes, Pier starts a new conversation behind the one you read, with the folder, the model and the mode of the box you wrote in. You are called back when it ends, as for any other.

Good to know:

- **Pier must be open and the PC on.** Pier does not wake the PC. A request up to an hour late still starts; later than that, it does not, and **Scheduled** says so. One that repeats goes on at its next time.
- Each start is a request paid as if you had sent it. A [spending limit](models-and-agents.md#set-a-limit) holds there too.
- The mode you chose applies. In **Supervised**, what needs your approval waits for you: for work while you are away, **Plan** reads without changing anything.
- Only words can wait: not pictures, added files or a new worktree.
- The time is the one on your PC's clock: 9:00 stays 9:00 when summer time comes.

## Conversations at rest

A conversation you have not looked at for 10 minutes, and where Pi has nothing to do, gives back the memory of its Pi: about 100 MB, more with MCP servers. Nothing changes on screen. When you come back to it, Pi starts again in about a second, with the same model, mode and history. You can write meanwhile.

Pier leaves Pi running when stopping it would lose something:

- it works, waits for an answer from you, or a check or a search is under way;
- a program that a command started still runs, a web server for instance;
- the conversation is not saved yet, or was started with a [preset](models-and-agents.md#presets).

## Tabs

Each tab is a conversation, an open file or a browser page. A conversation whose tab is not in front goes on working.

| Sign on a tab | Meaning |
|---|---|
| Coloured square with a letter or a picture | The project |
| Turning ring | Pi works |
| Yellow dot | Pi waits for your answer |
| Red dot | The run failed, or Pi has quit |
| Dot in the place of the × | A file with changes not saved |

When there are too many tabs, those in the background show only their square. Point at one to read its title. If they still do not fit, turn the mouse wheel over them.

| To | Do |
|---|---|
| Go to a tab | Click it, or press Ctrl+1 to Ctrl+8. Ctrl+9 is the last one |
| Go to the next or previous conversation | Ctrl+Tab, Ctrl+Shift+Tab |
| Close a tab | Click its ×, or press Ctrl+W |
| Open again the last one closed | Ctrl+Shift+T |
| Rename a conversation | Right-click its tab, **Rename**, type, then **Save** or Enter. 80 characters at most |
| Show it beside another | See [Panes](#panes-several-conversations-at-once) |

Closing a tab stops its Pi and everything that Pi started. The conversation stays saved. When you close the one in front, the nearest one of the same project takes its place.

- **Pi still works.** The × asks **Stop "title"?**, with **Stop and close** and **Keep it**. Ctrl+W does nothing on a conversation that works or waits for you.
- **Something not sent would be lost.** The × asks **Close "title"?**, with **Close without sending** and **Keep it**. This is the case with images or files added to the message, or with text in a conversation that has no file yet.
- **Text not sent, in a conversation Pi has saved.** Pier does not ask: it keeps the text and puts it back when you open the conversation again.

Ctrl+Shift+T only knows the conversations closed since Pier started.

## Panes: several conversations at once

![Three panes: a conversation that waits for an approval on the left, a finished one at the top right, and one that starts below it](images/panes-three.jpg)

Up to four conversations, files or browser pages can show side by side.

To open a pane:

- drag a tab onto a conversation: to an edge to open it there, to the middle to take its place; or
- right-click the tab of another conversation, then **Open on the right** or **Open below** (not offered once four panes show); or
- click **Layout** at the top right of the middle column and pick an arrangement.

**Layout** shows once at least two conversations are open. It offers those possible with the number you have:

| Arrangement | Conversations |
|---|---|
| **One conversation** | 1 |
| **Side by side** | 2 |
| **One above the other** | 2 |
| **One large, two stacked** | 3 |
| **Four** | 4 |

Each pane has a line at its top:

- Click its title to show something else there (**Show here**).
- Drag it to move the pane.
- Click its × to close the pane. The conversation stays open in its tab.
- With a right-click on its tab, **Close its pane** does the same, except for the active conversation.

Drag the line between two panes to resize them: each keeps at least 340 by 220 points. When the window becomes too small for all of them, one pane shows alone. Click its title to choose another. They all come back with the room.

Click in a pane to make it the active one: shortcuts, pasted images and the right column are for it. At least one conversation always stays in sight.

## The left column

The column lists your projects, and under each its conversations. Click **Conversations** in the rail to fold it or bring it back, and drag its right edge to make it 200 to 420 points wide.

At its top:

- **Open a folder…** (the **+**) picks a folder and opens a conversation in it at once.
- **Show the archived conversations (n)** shows those you archived. The button is there only if there are some.

### Projects

Click a project to see or hide its conversations. Point at it and click its **+** to start one there. Projects are folded when Pier starts, and starting a conversation in one unfolds it. A group **No folder** shows when you have conversations without a project.

Which projects show, how to order, name, mark or remove them: see [Projects](projects.md#the-list-of-projects).

### Conversations in the list

The open ones come first, then the saved ones, the most recent first. The first 5 saved ones show, **N more** shows the rest, and **Show fewer** hides them again. A fork sits under the conversation it came from, with a branch sign.

The end of the line says how the conversation is:

| Sign | Meaning |
|---|---|
| Turning ring | Pi works. The current step shows after the title |
| **asks** | Pi waits for you. The question shows after the title |
| **failed** | The run ended on an error, or Pi quit |
| **stopped** | You stopped the run |
| Dot | It ended and you have not looked at it yet. Red if it failed |
| An age | When it was last used |

| To | Do |
|---|---|
| Open a conversation | Click it |
| Close an open one | Point at it and click its × |
| Rename it | Right-click, **Rename** |
| Keep it at the top of the column | Right-click, **Pin to the top**. It goes under **PINNED**, whatever its project. **Unpin** takes it out |

### The column folded

Each project keeps its square in the rail. A yellow dot on it means something waits there.

- Click a square to go to the last conversation you looked at in this project, or to start one.
- Point at it for a quarter of a second to see its conversations beside it. In **Settings** > **Appearance**, **Folded conversations** set to **Column** brings the whole column instead. **Keep the conversations open** then leaves it in place.
- Drag a square to change the order.

## Saved conversations

Pi saves every conversation in a file, in its own session folder. Pier lists those of Pi's default folder and writes none of them itself. Opening a saved conversation starts a Pi on it and brings back what was said.

**Archive** and **Delete…** are for conversations that are not open: close the tab first.

| To | Do |
|---|---|
| Rename | Right-click, **Rename**. The conversation opens, since only Pi writes its file. Without a name of yours, the title is the start of your first message. The list shows 60 characters at most |
| Hide without deleting | Right-click, **Archive**. Pi's file is not touched. **Unarchive** brings it back |
| Delete | Right-click, **Delete…**, then **Delete** or Enter. The file goes to the Recycle Bin of Windows, and you can restore it from there |

- A conversation can be open in one Pier window at a time. In a second window, Pier says "This conversation is open in another Pier window. Go on there, or close it there and open it here again." It also refuses to delete it.
- An archived conversation does not show in Ctrl+K.
- A pinned conversation whose file is gone stays in the list, dim, until you unpin it.

## Search everywhere (Ctrl+K)

Press Ctrl+K, or click **Search (Ctrl+K)** in the rail. Type a few letters, move with the up and down arrows, and press Enter. Escape or Ctrl+K closes it.

| Group | What it finds |
|---|---|
| Tabs | The open conversations, by title |
| Conversations | The saved ones, by title: the 8 most recent before you type, 30 at most after |
| Folders | A project, to start a conversation there |
| Actions | **New conversation**, **Close this tab**, **Show or hide the conversations**, **Show or hide the right side**, **See the changes**, **Find in this conversation**. Only once you type |
| Settings | The pages of the settings |
| Messages | **Search the messages for "…"** looks for your words in what you and Pi wrote, in the conversations of every project |

The search in messages starts when you ask for it. It shows the words around the first match in each conversation. Choosing one opens the conversation at that place, with the find bar open. Your words must be there exactly as typed, in capitals or not. Pi's thoughts and the output of commands are not searched.

## Find in a conversation (Ctrl+F)

Press Ctrl+F and type. The bar shows which match you are on and how many there are, or **none**. A match is a message, an answer or a step that holds your words, however many times. It starts from the last one, the nearest to the end.

- Enter goes to the next match, Shift+Enter to the previous one.
- Escape closes the bar.

It looks in your messages, the answers, Pi's thoughts, the text of the steps, the notices and the errors. It does not look in what commands printed. Upper and lower case are the same. If a match is inside a folded run, the run opens.

With several panes, the bar opens in the pane under the pointer. In an open file, Ctrl+F searches the file.

## Reading a conversation

Your messages are on the right. What Pi does and says is on the left.

### Steps

While Pi works, each step is a line with a sign, what it did and on what: **Read** `CHANGELOG.md`, **Ran** `cargo test`, **Edited** `src/main.rs` with the lines added and removed. A step that needed a permission has a small tag that says what let it run: **allowed by you**, **allowed command**, or the name of the mode. A step the mode refused has a line of its own, for example "Refused in Plan mode: …".

- Click a step to open it: what Pi asked, what came back, or the difference for a changed file. Click again to close it.
- A step that failed opens by itself on its last 6 lines. Click the line above them to see the rest. A step you or the mode refused stays closed.
- A long command or text given to a tool shows its first 24 lines, and says how many more there are. A long output shows its end: click the line above it for the rest.
- **Thought** shows about how many sentences Pi wrote for itself. Click it to read the first 6 lines, then **Show all**.

When Pi is done, its steps fold into one line, for example "Thought once, read 1 file, edited 1, ran 2 commands, 1 failed". Click it to see them again. If you had scrolled up to read, the run stays open.

To keep the steps in sight every time, turn off **Fold Pi's steps when it finishes** in **Settings** > **Conversations**.

The card of the agents Pi called never folds away. See [Models and agents](models-and-agents.md).

### Under an answer

| Item | What it does |
|---|---|
| **Copy the answer** | Copies it as Pi wrote it, in Markdown |
| "2 files +24 −6 · 1 min 12 s" | The files Pi wrote or edited in this run, and how long it took. Point at it for their names |
| **Show changes** | Opens this run's steps, on what they changed |
| **Undo**, or **Undo from here** | Puts the files back. See [Undo from here](#undo-from-here) |
| A model's name | Which model answered, when the conversation is on **Auto** |

The line of files, **Show changes** and **Undo** show only when Pi wrote or edited files with its own tools. A file changed by a command it ran is not counted there. To put such a file back, point at your message and click **Restore files…**.

When the right column is hidden, and in the panes that are not active, a chip above the message box counts the files changed in the whole conversation. Click it to open the page of [changes](files-and-changes.md). Another chip says how many agents are at work.

## Answers: copy, links, tables, images

| To | Do |
|---|---|
| Copy a part of an answer | Select it with the mouse, then Ctrl+C |
| Copy a block of code | Point at the block and click **Copy** at its top right |
| Copy a table | Point at the table and click **Copy**. Paste it in a spreadsheet: cells are separated by tabs |
| Open a file Pi names | Click its name. It opens in Pier, at the line if one is given (`src/main.rs:12`) |
| Open a page on your own computer (`http://localhost:5173`) | Click it. It opens in Pier's [browser](browser.md) |
| Open another web address | Right-click it, then **Open in Pier's browser** or **Copy address**. The first is missing for an address this browser refuses, such as another machine of your local network |

- A click never opens a web page that is not on your computer. Point at a link to read its real address, which can differ from its words.
- A file name is a link only when the file exists inside the project.
- Pier does not show the emoji and check marks of the answers, except in a table cell that holds nothing else. **Copy the answer** keeps them.
- A table too wide for the column scrolls sideways.
- Code is coloured for Rust, Python, JavaScript, TypeScript, shell, JSON, TOML, YAML, SQL, C and C++.

Images you sent, and the screenshots Pi took of its browser, show as small pictures. Click one to see it full size: the wheel zooms, dragging moves it, a double-click switches to the actual size, and Escape closes it. Of a moving GIF, the first picture shows.

## Move in a long conversation

- Page Up and Page Down move by a page, less two lines.
- Alt+Up goes to your previous message, Alt+Down to the next one. After the last one, Alt+Down goes to the end.
- Beside the scroll bar, small dashes stand for your messages. Rest the pointer on them for a moment to see the list, and click a message to go to it.

![The list of your messages, open beside the scroll bar](images/asked-open.jpg)

The dashes show from two messages on, when the conversation is long enough to scroll. There are 24 at most; the list holds all your messages.

While Pi writes, the view follows the end. Scroll up and it stays where you are. Your next message takes it back to the end.

## Stop a run

Press Escape in the message box, or click the square at its right (**Stop (Escape)**).

- Messages that waited and that Pi had not read come back in the message box.
- Requests on screen are dropped.
- What Pi already changed stays changed. To take it back, use [Undo from here](#undo-from-here).
- Pi can take a moment to stop. For up to 10 seconds, a new message can be refused with "Not sent yet: Pi is still stopping. Send again in a moment."

Escape first closes what is open over the conversation: a menu, the find bar, a list. The full order is in [Keyboard and mouse](keyboard.md#what-escape-does).

## Errors, and trying again

When a model or Pi fails, a red card says what happened in a sentence. **Details** shows the raw text, and the card gives the provider's error code when there is one.

| Button | When | What it does |
|---|---|---|
| **Retry** | Pi had done nothing yet | Sends your last message again |
| **Go on** | Pi had already done a part | Pi carries on from where it stopped |
| **Open again** | Pi has quit | Starts Pi again on this conversation. What you were writing stays |
| **Fix in settings** | The key or the sign-in is missing or refused, or no model is chosen | Opens **Models** in the settings |

For some failures, such as a provider that is overloaded, Pi waits and tries again by itself. A notice then says so, for example "No answer: Overloaded. Trying again in 4 s (2 of 3)."

When you read "The answer was cut: the model reached its length limit.", ask Pi to go on.

If Pi has quit, the messages it had not read are back in the message box.

## Undo from here

Before each of your messages, Pier saves the files of the folder. To go back:

1. Under an answer, click **Undo** (the last run) or **Undo from here** (an earlier one). Or point at one of your messages and click **Restore files…**.
2. Read the question, then click **Restore**.

Everything changed since that moment is undone, your own edits too, and files created since are deleted. You can undo this as well. The conversation itself does not go back, and Pi does not know: tell it if it matters.

The buttons are not there while Pi works in this folder, in this tab or another. What is saved, for how long, and what is left out is in [Restore points](restore-points.md).

## Fork a conversation

A fork is a new conversation that goes on from before one of your messages, to try something else.

1. Wait until Pi is done.
2. Point at your message. Buttons appear at its left.
3. Click one of them:

| Button | What it does |
|---|---|
| **Fork from here** | A new conversation goes on from before this message, with its text back in the message box |
| **Fork with files as they were** | The same, and the files of the folder go back to what they were before this message |

The fork takes the place of the conversation in the tab. The first one stays in the left column, and the fork is listed under it. A fork starts in **Supervised**, whatever the mode was.

If the files cannot be put back, the fork is not made, and an error says why.

## Long conversations and summaries

A model can keep only so much in mind. Near the limit, Pi makes a summary of the conversation by itself and goes on from it. Two notices tell you: "The conversation is long: Pi is making a summary of it to go on from…", then "Summary made: Pi goes on from it." What you see in Pier is not erased, but Pi may forget details.

You can ask for a summary yourself, and see how full the context is. See [Context and cost](message-box.md#context-and-cost).

## Being called back

You do not have to watch. When a conversation you are not looking at needs you, the taskbar flashes. If Pier is not in front, a Windows notification also says which conversation and why: a request that waits, or a run that is done, stopped, or failed. If the project has a [check](projects.md#check-after-changes), you are called once it is over. Click the notification to go there.

The title of the window, in the taskbar, says how many conversations wait for an approval. **Waiting for you** in the rail counts them too: click it to see what each one asks, and go to it.

In **Settings** > **Conversations**, under **Call me back**:

| Setting | Default |
|---|---|
| **When Pi finishes** | On |
| **When a request waits** | On |
| **Keep the PC awake while Pi works** | On |

With the last one, Windows does not go to sleep during a run. The screen can still turn off. While Pi only waits for your answer, the computer may sleep. **Keeping the PC awake** shows at the bottom of the left column meanwhile.

## Closing, and coming back later

When you close Pier, every Pi stops, with all it started.

Pier asks first only when something would be lost:

| Question | When | Choices |
|---|---|---|
| **Save the changes to "x" before closing Pier?** With several files, their number | A file or a project's instructions are edited and not saved | **Save all**, **Don't save**, **Cancel** |
| **Close Pier?** | Pi is working. The conversations are saved and you can open them again, but the work of the current step is lost | **Stop and close**, **Cancel** |
| **Close Pier?** | A message not sent has images or files, or cannot be kept, or a worktree is being made | **Close Pier**, **Cancel** |

If a file cannot be saved, Pier stays open. If files are being put back at that moment, Pier waits for the end, then closes.

Pier keeps for the next start:

- the text you had not sent, in each conversation, and the messages Pi had not read yet;
- the text and the folder of the New conversation page;
- which conversations were open.

It does not reopen them by itself. On the New conversation page, click **Open the N conversations from last time**. This idea goes away once you open any conversation, and leaves out those you deleted, archived, or have open in another window. With a single one, choose its folder: **Go on with** and its title is there when it is the last one used in it. You can also open any of them from the left column.

After a crash of Pier or of Windows, the same is kept, up to about the last second of what you wrote.

## When Pi clones a repository

If Pi runs a command that clones a git repository, the **Overview** tab on the right says **Pi cloned** and its name, and asks **Go on in this folder?**.

| Button | What it does |
|---|---|
| **Continue there** | A fork of the conversation goes on in the cloned folder. The first one closes and stays in the list of its project. What you were writing goes along |
| **New conversation there** | Starts a new conversation in the cloned folder |
| **Stay here** | Nothing changes, and the question goes away |

## Limits

- Pier shows only the conversations of Pi's default session folder.
- A conversation cannot be moved to another project, except into a repository Pi cloned (see [above](#when-pi-clones-a-repository)).
- A fork starts at one of your messages, not in the middle of an answer.
- Four panes at most.
