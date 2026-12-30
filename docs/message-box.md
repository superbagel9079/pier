# The message box

This page covers the box where you write to Pi: sending, writing while Pi works, dictating, adding files, images, a film of a window or a browser page, and choosing the mode and the model.

- [Write and send](#write-and-send)
- [Write while Pi works](#write-while-pi-works)
- [Change the waiting messages](#change-the-waiting-messages)
- [Name a file with @](#name-a-file-with-)
- [Commands with /](#commands-with-)
- [The + menu](#the--menu)
- [Images](#images)
- [Files and folders](#files-and-folders)
- [Film a window](#film-a-window)
- [Dictate](#dictate)
- [Do it later](#do-it-later)
- [Add a browser page](#add-a-browser-page)
- [Mode](#mode)
- [Model and thinking](#model-and-thinking)
- [Context and cost](#context-and-cost)
- [When a message is not sent](#when-a-message-is-not-sent)
- [Limits](#limits)

## Write and send

1. Click in the box **Message Pi** and write.
2. Press Enter, or click the arrow at its right.

Shift+Enter starts a new line. To exchange the two, open **Settings** > **Conversations** and set **Send with** to **Ctrl+Enter**: then Enter starts a new line. The default is **Enter**.

The box grows with your text, up to a third of the window (240 points at most), then it scrolls.

What happens when you send:

1. Pier saves the files of the folder, to be able to put them back. If this takes more than a second and a half, the line **Saving a restore point before sending…** shows. See [Restore points](restore-points.md).
2. The message goes to Pi.
3. While Pi works, a line above the box says what it does now, how many steps it has done, and for how long.

You can write while **Starting Pi…** shows, and send once it is gone. Pier sends nothing before its own approval extension has answered.

Text you have not sent is kept when you change tab, close the conversation, or close Pier. See [Closing, and coming back later](conversations.md#closing-and-coming-back-later).

## Write while Pi works

You do not have to wait. The box then says **Pi reads it at its next step**, and you have two ways to send:

| To | Do | When Pi reads it |
|---|---|---|
| Correct or guide what it is doing | Enter, or the arrow | At its next step, after the tools running now |
| Give it something for later | **Queue**, or Alt+Enter | Once it is done with everything else |

When the box is empty, the square at its right is **Stop (Escape)**: it ends the run. When you write, it becomes the arrow again. Escape still stops the run. See [Stop a run](conversations.md#stop-a-run).

## Change the waiting messages

A message Pi has not read yet shows above the box, with **next step** or **when done**.

To change what waits:

1. Click the pencil at the end of the first line. Pi gives the messages back, and reads none of them until you send them again.
2. In each line, change the text, or choose **next step** or **when done** in its menu.
3. Use **Sooner** and **Later** to change the order, and **Drop this message** to remove one. A message left empty is dropped too.
4. Click **Send back**. **Discard** throws them all away.

- Only the text comes back. The images of a waiting message are lost when you click the pencil: its tip says so first.
- If Pi has finished meanwhile, the first message starts a new run.
- If Pi had already read everything, a notice says so: "Nothing left to edit: Pi had already read the queue."

## Name a file with @

Type `@` and a part of the name of a file. A list of the project's files opens above the box.

- The up and down arrows move in the list. Tab or Enter takes the line. You can also click it.
- Names that start with your letters come first, then paths that contain them.
- 8 files show at once. Go on typing to find another.
- Escape closes the list until the text changes.

Only the path goes in the message: Pi reads the file itself, if it needs to. A path with a space is put between quotes.

Limits:

- It works at the end of your text only, not in the middle of it.
- The files git ignores are not in the list, and the header says so when nothing matches: **No matching file (ignored files are not listed)**. You can still write such a path by hand.
- The list holds 20,000 files at most. It is read again each time you type a new `@`.

## Commands with /

![The list of Pi's commands above the message box, after typing /re](images/composer-slash.jpg)

Type `/` as the first letter of the message. The list shows Pi's commands, your prompt templates and your skills, with what each one does. It works like the list of files: arrows, Tab, Enter, Escape. If the name is written in full, Enter sends it.

After the name, a space closes the list and you can write what the command needs.

`/compact` is Pi's own command to make a summary. Add words to say what it must keep: `/compact keep the list of failing tests`. See [Context and cost](#context-and-cost).

To add templates and skills, see [Add-ons](add-ons.md). Commands of Pi that only its terminal has, such as `/login`, are done in the settings: see [Models and agents](models-and-agents.md).

## The + menu

![The + menu, with Files or images…, Folder…, Film a window…, Name a file and Commands](images/composer-plus.jpg)

| Entry | What it does |
|---|---|
| **Files or images…** | Opens the Windows file picker. You can pick several |
| **Folder…** | Names a folder to Pi |
| **Film a window…** | See [Film a window](#film-a-window) |
| **Name a file** | Types `@` for you |
| **Commands** | Types `/` for you. Only while the box is empty |

The New conversation page has the first three.

You can also drop files, folders and images on Pier's window, or paste an image with Ctrl+V. They go to the active conversation.

## Images

To show Pi an image, drop it, pick it, or copy it and press Ctrl+V. A screenshot from Windows works.

- PNG, JPEG, GIF and WebP are accepted. Pier looks at the content of the file, not only at its name.
- 10 MB at most for each image. A file refused leaves a line in the conversation, for example "Image not attached: photo.png: 14 MB, more than 10 MB".
- A small picture of it shows above your text. Point at it to see it larger, click it to see it full size, click its × (**Remove this image**) to take it off. Of a moving GIF, the first picture shows.
- The model must read images. If it does not, Pier refuses to send and keeps your message. The model menu says which ones read images.

An image counts in the context of the model, and in the cost.

## Files and folders

Any other file, and any folder, shows as a label above your text. Click the label to remove it.

Pier does not send their content. When you send, it puts their paths first in the message, as `@src/main.rs`, and Pi reads what it needs. In the project, the path is relative to it. Outside the project, the whole path is given.

Files of Word, Excel, PowerPoint and PDF are treated the same way: Pier gives the path, and Pi reads their text. See [Word, Excel, PowerPoint and PDF](files-and-changes.md#word-excel-powerpoint-and-pdf).

## Film a window

For a problem that a still image cannot show: something that jumps, blinks, or shows for an instant.

1. Click **+**, then **Film a window…**.
2. Pick the window in the list. Pier brings it to the front, and filming starts. Windows draws a yellow edge around it.
3. Show the problem.
4. Come back to Pier right away. The film stops by itself when you leave the window or close it. You can also click **Stop** in the line that starts with **Filming**, or × (**Give up this film**) to throw it away.
5. The pictures appear above your text. Write your question and send.

![Pictures of a film sent to Pi, each with its time under it, and the question "Why does the snake jump?"](images/film-sent.jpg)

What Pi gets:

- 6 pictures at most, from the last 5 seconds before the last change;
- only moments where something changed in the window: a still window gives fewer pictures;
- the title of the window, and the time of each picture.

Limits:

- A film ends after 1 minute.
- It has no sound. The mouse pointer is not in it, except on older versions of Windows that cannot leave it out.
- Only that window is filmed, not the rest of the screen. Its content is sent to the provider of your model: check what it shows.
- The pictures are JPEG, 1200 pixels on their longer side at most. The code counts about 1,000 tokens for each.
- The windows in the list are those of the taskbar, without Pier's own. When there is none, the menu says **No other window is open.**
- Some games in full screen give no picture. Pier then says so and suggests the windowed mode of the game.

The model must read images, as for any image.

## Dictate

1. Click the microphone, beside the arrow that sends. The line above your text says **Listening until you pause**, and its bar moves with your voice.
2. Speak. Two seconds after your last word, it stops listening by itself.
3. After a few seconds, the words are in the box, where your cursor was. Nothing is sent: read them, correct them, then send.

Click the microphone again to stop sooner. To say more, click it once the words are there: the next ones follow.

To send without a click, turn on **Send a dictation when you pause** in **Settings** > **Conversations**. When you pause, the words are written and sent, with everything else in the box. You do not see them first, so a word misheard goes to Pi too. Click the microphone, while you speak or while it writes, and that one is not sent. A dictation cut at 2 minutes, or because you went elsewhere, is not sent either.

Escape, or × (**Give up**), throws the dictation away.

The first time, Pier asks before it downloads what it needs: 492 MB, then 700 MB on the disk. Click **Download**, and go on working in the meantime. If you stop the download, the next one starts where it was.

Good to know:

- Your voice stays on your PC. It is turned into words there, by a model named Parakeet v3, and costs nothing. The sound is deleted right after.
- It finds the language by itself, among 25 of Europe, English and French included. The commas and the capitals come with the words.
- The two seconds count from your last word: a shorter pause does not stop it, and it waits as long as you have said nothing. Keys and a fan are not taken for a voice. A video or someone speaking near you can be: click the microphone to stop. A whisper is written too, but does not stop by itself.
- A dictation also ends after 2 minutes, and when you go to another conversation or page, or minimize Pier. What you said is written.
- The writing takes 3 seconds for a sentence and about 13 for 2 minutes on a recent PC. It uses 1 to 2 GB of memory during that time, and none the rest of the time.
- The microphone is the one chosen in Windows' sound settings.

If a message shows instead of your words, see [Dictation](troubleshooting.md#dictation).

## Do it later

The clock beside the microphone starts what you wrote at an hour you choose, in a new conversation. See [Do it later](conversations.md#do-it-later). In a very narrow box it is hidden.

## Add a browser page

When a page is open in Pier's browser, click **Add this page to the message** in its bar (the paper clip). Its address and its size go in the box of the active conversation, after what you had written. Write your remark after them. The crosshair beside it adds one part of the page, that you click. See [Show a page to Pi](browser.md#show-a-page-to-pi).

## Mode

The first button at the bottom of the box, after the **+**, says what Pi may do without asking, in this conversation only.

| Mode | Its explanation in the menu |
|---|---|
| **Supervised** | Every tool that writes or runs waits for your approval. |
| **Accept edits** | Edits in the folder pass; anything else asks. |
| **Plan** | Read-only: whatever writes or runs is refused. |

A change applies at once, even during a run. A new conversation starts in **Supervised**, unless you choose another mode on its page. A fork always starts in **Supervised**. The model cannot change the mode.

**Edit allowed commands…** opens the list of the commands that run without asking. Everything about modes and that list is in [Approvals](approvals.md#allowed-commands).

## Model and thinking

The button at the right names the model, and the thinking level when there is one. Click it to change either:

- **Search models** finds a model by its name. They are sorted by provider, and the foot of the menu says what the model can do, for example "Thinks before it answers, reads images". 200 are listed at most: type to find the others.
- **Thinking** sets how much the model thinks before it answers. Only the levels this model accepts show. They are, from the least to the most: **Off**, **Minimal**, **Low**, **Medium**, **High**, **Extra high** and **Max**. More thinking takes longer and costs more.
- **Providers and accounts…** opens the settings of the models.

The change is for this conversation, from the next call to the model. To choose the model of new conversations, see [Settings](settings.md).

With no model available, the button may say **Choose a model**, and the menu says **No model yet** and offers **Set up a provider…**. With **Auto**, the button shows which model answers: `Auto → model`. **Auto**, roles and backup models are explained in [Models and agents](models-and-agents.md).

## Context and cost

The small ring beside the arrow shows how full the context is: how much of what the model can keep in mind is used.

| Ring | Meaning |
|---|---|
| Grey | Less than 80 % |
| Yellow | 80 % or more |
| Red | 95 % or more |

Point at it for the numbers: the share, the tokens used and possible, and the cost of the conversation so far, in dollars. The cost is the one Pi gives. You can [set a limit](models-and-agents.md#set-a-limit), and [see where it all went](models-and-agents.md#see-where-it-goes). Right after a summary, the share is unknown for a moment and shows as "?".

Near the limit, Pi makes a summary by itself and goes on from it. To make one now:

1. Wait until Pi is done.
2. Click the ring, then **Make a summary now**. Or send `/compact`, with what to keep if you wish.

Pi has more room afterwards, and forgets some details. While it makes the summary, you can write but not send. If there is nothing to shorten, a notice says "No summary made: there is nothing new to shorten yet."

The same numbers are in the **Overview** tab on the right.

## When a message is not sent

Pier keeps your message in the box and says why:

| What it says | What to do |
|---|---|
| **Not sent: Pi is not ready yet.** | Wait until **Starting Pi…** is gone |
| **Not sent yet: an image is still being prepared. Send again in a moment.** | Wait, or stop the film in progress |
| **Not sent yet: a dictation is going on. Click the microphone to end it.** | End it, read what was written, then send |
| **Not sent yet: Pi is making a summary. Send again when it is done.** | Wait for the notice "Summary made" |
| **Not sent yet: Pi is still stopping. Send again in a moment.** | Send again. This lasts 10 seconds at most after Stop |
| **Not sent:** and a model, **does not read images. Remove them or pick another model.** | Do one or the other, or set a **Vision** role and use [Auto](models-and-agents.md#roles-and-auto) |
| **No summary made: wait until Pi is done.** | You sent `/compact` during a run. Send it again after |
| **Not sent: your message is back in the message box.** | Pi refused it. The red card above says why |
| **Stopped before Pi read your message: it is back in the message box.** | Send it again if you still want it |
| **Messages Pi had not read are back in the message box.** | Pi has quit. Click **Open again** on the red card, then send |

The arrow is dim when the box is empty or Pi is not ready.

If the model or its provider fails after the message was sent, see [Errors, and trying again](conversations.md#errors-and-trying-again).

## Limits

- 10 MB for each image. There is no limit in Pier on how many you add, but your model has one.
- Images that wait to be sent are lost if you close Pier. It asks first.
- There is no history of your past messages in the box. To take a message again, use [Fork from here](conversations.md#fork-a-conversation).
- In a narrow window, the box hides first the ring, then the small arrows of its buttons, the thinking level, and the word of the mode: a shield stays in its place.
