# Restore points

Pier saves the project's files before each message you send, so you can put them back as they were. This page also covers **Find what broke it**, which uses these saved states to find the message after which something stopped working.

- [Go back](#go-back)
- [Undo a restore](#undo-a-restore)
- [When it is not available](#when-it-is-not-available)
- [Files left as they are](#files-left-as-they-are)
- [What is saved, and what is not](#what-is-saved-and-what-is-not)
- [Limits](#limits)
- [How long they are kept](#how-long-they-are-kept)
- [Find what broke it](#find-what-broke-it)

Restore points need [git](https://git-scm.com) to be installed. The project does not need to be a git repository. If it is one, its own history, branches and index are never touched.

When Pi's work changed a Word, Excel, PowerPoint or PDF file, Pier also saves the files once it ends, to show [what changed in it](files-and-changes.md#what-changed-in-a-document). This save is not in the list of the **Restore** tab.

## Go back

There are three places to start from.

**Under an answer.** When Pi changed files, the end of its answer says how many and how long it took. **Show changes** unfolds them there. **Undo** on the last answer, or **Undo from here** on an earlier one, puts the files back as they were before your message.

**On your message.** Put the pointer over one of your messages. Icons show on its left, with these names as their tips:

- **Restore files…** puts the files back as they were before that message;
- **Fork with files as they were** also starts a new conversation from that point, with your message back in the message box;
- **Fork from here** starts the new conversation and leaves the files alone.

Both forks keep the first conversation. See [Conversations](conversations.md#fork-a-conversation).

**In the right column.** Open the **Restore** tab. Under **Go back to before…**, your messages are listed, newest first. Click one.

Then:

1. Pier asks: "Put the folder's files back as they were at this point?" It reminds you that everything changed since is undone, your own edits included, that files created since are deleted, and that you can undo.
2. Choose **Restore**, or **Cancel**.

Pier first saves the files as they are now. If it cannot, for example because the folder is over the [limits](#limits), nothing is restored: "Restore failed: the current files could not be saved first", with the reason. Settle that, then try again.

**The conversation is not rewound.** Pi still believes its changes are there. Pier says so: "Files restored. Pi does not know: tell it if needed."

## Undo a restore

Each restore adds an entry named **Files before the restore** to the **Restore** tab. Click it to get back the files you had just before. The entry is there as long as the conversation stays open: once you close it, it is gone.

## When it is not available

A restore needs the folder to be quiet. It is not possible while:

- Pi works in this conversation;
- Pi works in another conversation on the same folder, or on a folder inside or around it.

While this conversation works, the rows of the **Restore** tab are greyed out ("Available once the run has ended") and the buttons on the messages and answers do not show. Wait for the run to end, or stop it.

If you close Pier during a restore, it waits for the restore to finish.

## Files left as they are

Some files cannot be put back safely. Pier leaves them alone and lists them after "Left as they are:", with the reason:

- the file was in use by another program when the point was saved, or is now;
- a `.gitignore` in the folder or above it changed since, so Pier cannot tell whether the file was left out on purpose;
- a link leads out of the project;
- something else stands in its place;
- the folder has become a git repository of its own since.

## What is saved, and what is not

Saved: every file of the project folder, exactly as it is, whether Pi or you changed it.

Not saved:

- what git ignores: the files named in `.gitignore`, in `.git/info/exclude`, in your own global git ignore file, and in a `.gitignore` above the folder in the same repository. This is usually `node_modules`, build output and `.env`. They are neither put back nor deleted;
- git repositories inside the folder;
- anything outside the folder, such as a database, a file in another folder, or what a command sent over the network;
- files that another program holds at that moment. A notice names them ("Not in this restore point, in use by another program: ...").

A restore point is made before a message sent from Pier. Pier waits for it before it sends the message. A message sent to the same conversation from another program has none. If you press Stop before the message has left, its point stays in the list as **Files saved (message not sent)**.

The points are kept in `%APPDATA%\pier\checkpoints`, one store per project folder, shared by all its conversations. See [Data and privacy](data-and-privacy.md).

## Limits

| Limit | Value |
| --- | --- |
| New or changed files in one point | 20,000 |
| Size of the new or changed files in one point | 500 MB |

Beyond that, Pier makes no point and says "No restore point: too big to save", with the number of files, their size and the limits. The message is sent all the same. For the next 5 minutes Pier does not look again and says "folder too big to save (checked a few minutes ago)". The usual cause is build output or a large data folder: add it to a `.gitignore`.

For any other failure, Pier shows "No restore point:" with the reason, and the message still goes.

## How long they are kept

To change it, open **Settings** > **Conversations** and set **Keep restore points for** to 7, 30 or 90 days. The default is 30.

The cleaning is not immediate. When Pier starts, the store of a project not used for longer than that is deleted. In the other stores, old points leave with a cleanup made about once a week, and can stay a few weeks more.

Clicking a point that was cleaned gives "this restore point is gone: it was older than Settings says to keep".

Restore points are a safety net for recent work. They do not replace commits (see [Git](git.md)) nor a backup.

## Find what broke it

Something worked, and no longer does, and several messages have passed since. **Find what broke it** tries the project as it was before each message, and names the one after which it stopped working.

It works in a copy. Your files are not changed. No model is asked, so it uses no tokens.

It needs at least one restore point in the conversation. Like a restore, it cannot start while Pi works in this folder, in this conversation or in another one.

### Start a search

![The Restore tab with Find what broke it open: an explanation, a field for a command, the choice Pier checks, and the Find button. Below, the list Go back to before.](images/find-ask.jpg)

1. Open the **Restore** tab in the right column.
2. Click **Find what broke it**.
3. Write the command that shows the problem. Pier fills in one when it recognises the project (see the table below).
4. Choose who judges: **Pier checks** or **I check**.
5. Click **Find**, or press Enter.

| The project has | Command proposed |
| --- | --- |
| `Cargo.toml` | `cargo test` |
| `package.json` with a `test` script | `npm test` |
| `package.json` with a `build` script | `npm run build` |
| `go.mod` | `go test ./...` |
| `pyproject.toml`, `pytest.ini` or `setup.py` | `python -m pytest` |

### Pier checks

Choose this for a command that fails now, such as `npm test`.

- A try works when the command ends with exit code 0. It is broken with any other code.
- Pier first runs the command on the files as they are now. If it does not fail, the search stops there: **It works now**.
- A try can last 10 minutes at most. Beyond that the search stops.
- Before it names a message, Pier runs both sides again, in the other order, to be sure of the result.

### I check

Choose this for a problem that only you can see, such as a page that shows wrong. The command is one that opens the project, such as `npm run dev`.

1. Pier runs the command on an earlier state of the project.
2. Look at what it opens. Before you start, close the project if it is already running: both may want the same port.
3. Answer "Does it work?" with **It works** or **It is broken**. Pier goes on to the next state.

Pier takes it for granted that the present state is broken, and does not ask about it. There is no time limit.

If the program ends by itself with an error, Pier says "The program stopped by itself. If the project is already open elsewhere, close it there, then start again." You can still answer.

### While it searches

The tab shows the number of the try, the message it is about ("Try 2 · before “Add a login page”"), and the last 4 lines of the command's output. **Stop** ends the search.

Pier goes back in growing steps until it finds a state that works, then halves the gap. States with the same files are tried once. When the files came back to an earlier state, after a restore for example, what happened in between is skipped. If none of the states tried works, Pier tries up to 8 of the ones it jumped over.

Only the points still kept can be tried: see [How long they are kept](#how-long-they-are-kept).

### The answer

![The result: "It worked before this message, and not after", the message, two files with the lines added and removed, the end of the test's output, and the buttons Ask Pi to fix it, Go back and Close.](images/find-found.jpg)

When Pier finds the message, it shows "It worked before this message, and not after:" with:

- the message. Click it to go to it in the conversation;
- the files that changed between the two states, 6 at most, with the lines added and removed. Click one to open it;
- with **Pier checks**, the end of the command's output.

Everything that changed between the two states is a suspect, not only what Pi did for that message. Pier says it: "Something else done meanwhile may be the cause: an earlier message, another conversation, or you."

| Button | What it does |
| --- | --- |
| **Ask Pi to fix it** | Adds a message for Pi to what is in the message box. You read it and send it yourself. |
| **Go back…** | Opens the confirmation of a [restore](#go-back) to before that message. |
| **Close** | Closes the result. Nothing is changed. |

### When it names nobody

| Answer | Meaning |
| --- | --- |
| **It works now** | The command does not fail on the files as they are. Check the command, or use **I check**. |
| **It does not work at any point tried** | It was broken before the first message, or it needs something the copy does not have. |
| **No sure answer** | The same files worked once and failed once, or the project's packages changed on the way. |
| **Search stopped** | The search could not go on. The reason is given. |

About packages: installed packages are copied as they are now, not as they were then. If a file that lists them has changed since the message found, the older files may have failed because of the packages and not because of the code. So Pier does not name the message, and says "The packages changed on the way" with the file. This concerns:

- JavaScript: `package-lock.json`, `npm-shrinkwrap.json`, `pnpm-lock.yaml`, `yarn.lock`, `bun.lock`, `bun.lockb`, and `package.json` when there is none of these;
- Python: `pyproject.toml`, `uv.lock`, `poetry.lock`, `Pipfile.lock` and `requirements*.txt`;
- PHP and Ruby: `composer.lock` and `Gemfile.lock`.

A search stops when:

- the command names the project's own folder by its full path, since it would then run on your files and not on the copy;
- the project contains another git repository, as restore points do not hold it;
- no file has changed since the first restore point;
- the command lasts more than 10 minutes (**Pier checks** only);
- the present files could not be saved.

### What is copied

The copy is made in `%LOCALAPPDATA%\pier\find` and deleted at the end. If Pier is closed abruptly, what is left is deleted at its next start.

- It contains the files of the restore point.
- It also contains the files git ignores, such as `node_modules` and `.env`, up to 3 GB in all. An item that does not fit is left out whole.
- Build folders that git ignores are left out, so that each state is built again: `target`, `dist`, `build`, `out`, `bin`, `obj`, `coverage`, `.next`, `.nuxt`, `.turbo`, `.cache`, `.parcel-cache`, `.svelte-kit`, `.gradle`, `.vs`, `__pycache__`, `.pytest_cache`, `.mypy_cache`.
- A link inside the project leads to the copy. A link that leaves the project is left out.
- It has no git history (no `.git` folder): a command that needs it fails there.

What did not fit and the links left out are named after "Left out of the copy:", when a message is found or when nothing tried works.

Between two tries, Pier puts the project's files back and deletes what the command made, build folders included. Only `target` is kept, since `cargo` checks it by itself; in a Maven project it is deleted too. The files copied because git ignores them are not reset. If the command writes to a local database that git ignores, the next try finds it as the last one left it.

### What the command can still reach

**The copy is not a sandbox.** The command runs with the rights of your account, and Pier asks for no approval, since you wrote it yourself. It can still reach everything that is not in the project folder: a database server, the network, a port in use, any file named by its full path.

Do not use a command that sends mail, deploys, or changes real data: it would do it at each try.

The command runs in the background through `cmd`, at a lower priority, without a window, and cannot ask you anything. Pier sets `CI=false`, `NO_COLOR=1`, `PYTHONDONTWRITEBYTECODE=1` and a `PYTHONPATH` that leads to the copy. At the end of each try, Pier stops everything the command started.
