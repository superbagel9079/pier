# Git

git keeps the history of a project as a series of commits, on one or several branches. This page explains what you can do with git from Pier: commit, push, pull, open a pull request, change branch, work in a separate copy, and sign in to GitHub, GitLab or Forgejo.

- [The Git tab](#the-git-tab)
- [Start a repository](#start-a-repository)
- [See what is not committed](#see-what-is-not-committed)
- [Commit](#commit)
- [Review the changes first](#review-the-changes-first)
- [Push, pull and publish](#push-pull-and-publish)
- [Open a pull request](#open-a-pull-request)
- [Branches](#branches)
- [History](#history)
- [Conflicts](#conflicts)
- [Work in a separate copy](#work-in-a-separate-copy)
- [Merge a copy back](#merge-a-copy-back)
- [Discard a copy](#discard-a-copy)
- [Sign in to GitHub, GitLab or Forgejo](#sign-in-to-github-gitlab-or-forgejo)
- [What Pier does not do](#what-pier-does-not-do)

You need [git](https://git-scm.com) on your computer. git is not required to talk to Pi, but [restore points](restore-points.md) need it too.

## The Git tab

Open the **Git** tab in the right column. From top to bottom:

- the branch, and how it compares with the server;
- the address of the project on the server, and who is signed in;
- the files not committed, a review of them, and the commit;
- the [pull request](#open-a-pull-request) of the branch, or a button to open one;
- in a separate copy, the buttons to merge or discard it;
- the last commits.

Pier reads the repository again every 4 seconds while the tab shows, and every 30 seconds when Pier is behind another window. It runs one git action at a time and shows its result: "Push: done", or one line with the reason git gives.

The branch also shows at the top of the window, with arrows for the commits to push or pull. Click it for a menu with the branches, **Pull**, **Push** (**Publish the branch** the first time), a link to the project's page and **Show the Git view**. The chip turns red when the last action failed.

Pi can use git too, with commands. Those go through [approvals](approvals.md) like any other command. The buttons on this page are your own actions, and do not ask for approval.

## Start a repository

If the folder has no git repository, the tab says so and offers **Start a repository**. It runs `git init` in the folder. Nothing is committed yet.

If there are repositories in the folders directly inside, they are listed (20 at most) with **Open as a project**, whether or not the folder is a repository itself.

To download a project from GitHub, see [Start from GitHub](conversations.md#start-from-github). When Pi clones a repository, Pier offers to go on in its folder: see [When Pi clones a repository](conversations.md#when-pi-clones-a-repository).

## See what is not committed

**Not committed** lists the files that differ from the last commit, whoever changed them: Pi, a command, or you. From 8 files on, it shows the first 6, and **Show all** for the rest. Click a file to open it. A file without a mark was edited.

| Mark | Meaning |
| --- | --- |
| **new** | git does not know this file yet. A new folder is one row, whatever it holds. |
| **deleted** | The file is gone |
| **renamed** | The file has another name |
| **conflict** | Two versions must be reconciled, see [Conflicts](#conflicts) |

## Commit

1. In the **Git** tab, write what you did in the **What changed** field.
2. Click **Commit**, or press Enter.

The commit takes **all** the files listed, new ones included. You cannot choose some of them in Pier. To commit a part only, ask Pi or use another git program.

**Commit** is not available while Pi works in the folder, nor while a file is in conflict.

If git does not know your name and e-mail address, it refuses the commit. Give them once in a terminal, then commit again:

```
git config --global user.name "Your name"
git config --global user.email "you@example.com"
```

Everyone who can read the project's history sees this name and this address.

## Review the changes first

A model can read what is not committed and tell you what looks wrong, before you commit.

1. In the **Git** tab, above the commit message, click **Find mistakes**. Point at the button to see which model reads.
2. Each remark names a file and a line: click it to open the file there.
3. **Ask Pi to fix** writes the remarks in the message box. Take out those you do not want, then send. Pi checks each one before it changes anything, with the usual approvals.
4. Click **Again** to review the new state, or commit. A review changes no file and never holds a commit back.

Good to know:

- The model is the first of the **Reviewer** role in **Settings** > **Models** that can answer, else the one of the conversation. A cheaper or a different model than the one that wrote the code is a good reviewer.
- It is one request, without tools. The model sees the changed lines and 12 lines around them, not the rest of the project: it can miss a mistake, or be wrong about one.
- Its cost shows under the remarks and counts in the totals of **Settings** > **Spending**. It is not part of a conversation. Once the limit of the day is reached, no review starts.
- Files that may hold passwords or keys, by their name (`.env`, `.pem`, `credentials.json`…), are not sent. The review says that you are about to commit them. A key written in another file is sent with that file: it is not [hidden](data-and-privacy.md#hidden-keys-and-passwords) here.
- Pictures, files written by a program (`package-lock.json`, `.min.js`…), files of more than 60,000 characters and what is over 150,000 characters in all are not read. "not read" names them.
- A model that comes from an extension of Pi cannot review.

## Push, pull and publish

Pier shows only the buttons that are useful at the moment.

| Text beside the branch | Meaning |
| --- | --- |
| "up to date" | Same as on the server, as of the last fetch |
| "2 to push" | You have 2 commits the server does not have |
| "3 to pull" | The server has 3 commits you do not have. Both can show: "2 to push, 3 to pull". |
| "not on a remote" | The branch exists only on your computer |
| "Nothing to push yet: no commit." | Make a first [commit](#commit) |

| Button | What it does | Command |
| --- | --- | --- |
| **Fetch** | Asks the server what is new. Your files do not change. | `git fetch --all --prune` |
| **Pull** | Brings the server's commits into your branch | `git pull --ff-only` |
| **Push** | Sends your commits | `git push` |
| **Publish** | Sends a new branch for the first time | `git push -u origin HEAD` |

**When Pull fails.** Pier pulls only when your branch has no commit of its own that the server lacks. If both sides have new commits, git refuses and nothing is changed. Ask Pi to merge or rebase, or use a terminal.

**When there is no server.** The tab says "No remote yet: add one (origin) to push." Pier cannot add one. Create the project on the site of your host, then run `git remote add origin <address>` in a terminal, or ask Pi to do it.

**When git needs a password.** Pier does not let git open a password prompt, so the action fails. [Sign in](#sign-in-to-github-gitlab-or-forgejo) first.

## Open a pull request

A pull request asks to bring your branch into the main branch of the project. The **Git** tab shows a line for it when your branch has commits that the main branch does not have, such as "2 commits for main".

With an account signed in on GitHub:

1. Click **Pull request**. A title and a text show, made from your commits. If the project has a `pull_request_template.md`, its text is added.
2. Read them, and change what you want.
3. Click **Create**. Pier pushes the branch, then opens the pull request. Everyone who can see the project can read it. **Cancel** drops what you wrote.

The line then shows the number and the title of the pull request. Click it to open its page. To add to it, commit, then click **Push**.

| Text | Meaning |
| --- | --- |
| "Into main" | The branch it goes into: the main one of the project |
| "1 file left out" | This file is not committed, so it does not go into the pull request |
| "open", "merged" | Where it stands, read again every minute. One that was closed without a merge does not show. |

**On GitLab and Forgejo, or when you are not signed in**, the button pushes the branch, then opens the page of your host in your browser, with the branches filled in. You finish there. On GitLab the button says **Merge request**.

**From a fork**, the pull request goes to your fork's own main branch. To send it to the original project, use the page of GitHub.

## Branches

**To change branch**, click the branch name in the **Git** tab and choose another one. A branch marked "in use" is open in another folder (your project, or a copy of it), and git opens a branch in one folder at a time. Point at it to see which folder.

**To create a branch**, click the branch name, type the name in **New branch** and press Enter. It starts from the present state and you are on it at once. A name has no spaces, none of `~ ^ : ? * [ \`, and no `..`. It does not start with `-` or `/`, nor end with `/`, `.` or `.lock`.

If you have changes that are not committed and that the other branch would overwrite, git refuses to switch and nothing changes. Commit them first. Pier does not name the files: they are among those under **Not committed**.

"detached" in place of a branch name means that the folder shows a commit and not a branch. Create a branch to keep the work you do there.

## History

**Commits** shows the last 80 commits of all the branches, those of the server included, with a coloured line for each branch. The names of the branches and tags are beside the commits they point to, two at most for each. Put the pointer on a commit to see its author and its identifier.

**To see what a commit changed**, click it. Its message and its files open in the middle, with the lines added and removed. Click a file to fold it, or a line to leave Pi a note about it: the note goes to the message box and says which commit it is about. The arrow or Escape goes back to the conversation. A merge shows what it brought to its branch.

![A commit open in the middle: its message, a picture folded, and a file with its lines removed in red and added in green. The Git tab is on the right.](images/git-commit-page.jpg)

A commit shows its first 300 files, 2,000 lines of each and 6,000 lines in all.

You cannot undo a commit, or go back to it from there.

## Conflicts

A conflict happens when two branches changed the same lines. The file is marked **conflict**, and **Commit** is not available ("A file is in conflict: settle it first").

Pier has no tool to choose between the two versions. The easiest way is to ask Pi: "Settle the git conflicts, and tell me what you kept."

To do it yourself:

1. Click the file. git has put both versions in it, between the lines `<<<<<<<`, `=======` and `>>>>>>>`.
2. Keep the text you want, delete those three lines, and save.
3. In a terminal, run `git add` with the name of the file. The mark goes away and you can commit.

## Work in a separate copy

A conversation can work in its own copy of the project, on its own branch. Your folder does not change until you merge. This is useful to try something, or to run two conversations at once on the same project. git calls this a worktree.

![The New conversation page with the menu open: This folder, New worktree, and beside it the choice "from main".](images/new-worktree-menu.jpg)

1. Open the New conversation page and choose the project.
2. Open the menu **This folder** and choose **New worktree**.
3. If needed, choose the branch to start from ("from main").
4. Write your message and send it.

The choice shows only for a git repository that has at least one commit.

Details:

- The copy holds the last commit of the branch. **Changes you have not committed are not in it.** Neither are the files git ignores, such as `node_modules` or `.env`: Pi may have to install the packages again.
- The copy is in `%LOCALAPPDATA%\pier\worktrees`, in a folder with the name of the project.
- The branch is named `pier/` followed by the first 4 words of your message, in lowercase and 32 characters at most: "Fix the login page!" gives `pier/fix-the-login-page`. A name of 4 letters or fewer gets `work-` before it, and an empty message gives `pier/work`. A number is added if the name is taken.
- In the sidebar, the conversation is under its project, with the project's other ones. Point at it to see the name of the copy.
- The copy stays after you close the conversation, until you discard it.

Agents that write at the same time get copies of their own. They have their own **Merge**, **Changes** and **Discard** buttons. See [Models and agents](models-and-agents.md).

## Merge a copy back

![The Git tab of a conversation in a copy: "A copy of blog", with the buttons Merge into main and Discard copy, two files not committed, and the commits.](images/git-copy.jpg)

In the conversation that works in the copy, open the **Git** tab. Under "A copy of" and the project's name, click **Merge into** followed by the branch.

Pier then:

1. commits what is not committed in the copy, with the title of the conversation as its message;
2. merges the copy's branch into the branch that your project folder is on now, always with a commit of its own for the merge.

The copy stays, so you can go on and merge again later. When the project has all of its work, "all in" and the branch show in place of the button. Pi must be idle in both the copy and the project folder.

| Message | What to do |
| --- | --- |
| "Merge: done" | Nothing. The changes are in your project folder. |
| "Nothing to merge" | The copy has nothing new. |
| "A file is in conflict: settle it first" | Settle the [conflict](#conflicts) in the copy, then merge again. |
| A message from git that your local changes would be overwritten | Your project folder has uncommitted changes in the same files. Nothing was merged. Commit them there, then merge again. |
| "Not merged: the project has other changes in the same lines" | The merge was undone and your folder is as before. In the copy's conversation, ask Pi to merge your branch into its own and settle the conflicts. Then merge again. |
| "A merge is already under way in your folder: finish it first" | Finish or cancel the merge in the project folder. |

If git repositories inside the copy have changes, Pier does not merge, because they would be lost. It names the repository, to merge by hand. The button is not there when the project folder is on no branch ("detached").

## Discard a copy

1. In the **Git** tab of the copy, click **Discard copy…**.
2. Read what would be lost. "Lost for good:" is followed by the files not committed, the commits not merged, the repositories inside it and the files that git ignores. If there is nothing, it says "Nothing is lost."
3. Click **Discard**, or **Cancel**.

Pier closes the conversations that work in the copy, then deletes the folder and its branch. **This cannot be undone.** The conversations themselves are not deleted.

Pier does not discard:

- while Pi works in the copy, a message is not sent, or a file is not saved;
- if the copy changed after you read the list. Start again to see the new list;
- if a program is open in the folder. Pier tries for about 5 seconds, then names the folder. Close the program, for example a terminal or a development server.

In the last two cases, the conversations of the copy are already closed. The reason shows in the left column. Open one of them again from there to start over.

## Sign in to GitHub, GitLab or Forgejo

Signing in lets git push and pull private projects. Pier uses the official command-line tool of each host. It never sees your password nor your token: the tool keeps them.

| Host | Tool | Server proposed |
| --- | --- | --- |
| GitHub | `gh` | `github.com` |
| GitLab | `glab` | `gitlab.com` |
| Forgejo, Gitea, Codeberg | `tea` | `codeberg.org` |

To sign in:

1. Open **Settings** > **Accounts**.
2. If the tool is missing, click **Install gh**, **Install glab** or **Install tea**. Windows installs it with winget, in a window of its own. If you installed it another way, click **Look again**.
3. Click **Add an account**. In a project whose server is known, **Sign in** in the **Git** tab does the same.
4. For GitHub, Pier shows a code. Click **Copy and open**, then paste the code on the page that opens in your browser and allow the access. For GitLab and Forgejo, answer the questions in the window that opens.
5. Pier says "Signed in as" and the name of the account.

You have 15 minutes, for one sign-in at a time. **Cancel** stops it. After a failure, **Try again** starts over.

On the same page:

| Control | What it does |
| --- | --- |
| **Add an account** | Signs in with a first account, or one more |
| **Another server** | Opens a field for the address of a server of your own, such as `git.example.com`. **Add an account** then signs in there. The × before the field goes back to the public server. |
| **Use this one** | Chooses which account is used, when there are several (GitHub only). The present one is marked "in use". |
| **Sign in again** | Renews a sign-in that no longer works ("Signed out: sign in again") |
| **Sign out** | Removes the account from the tool on this computer, after a question |

Pier recognises the host from the address of `origin`: `github.com`, `codeberg.org`, server names that start with `github.`, and servers with `gitlab`, `forgejo` or `gitea` in their name. For another name, sign in from **Settings** > **Accounts** with **Another server**.

These are accounts for your code. Accounts for the models are a different thing: see [Models and agents](models-and-agents.md).

### Pi asks you to sign in

When Pi needs an account it does not have, it calls Pier's tool `pier_connect`, and a card shows "Sign in to GitHub (github.com)" with the reason. The host's tool must be installed: if it is not, Pi is told so and no card shows. If you allow it, the sign-in starts, and its steps show at the top of the right column. Pi waits for the end, up to 15 minutes. If you deny it, Pi goes on without. This card can show in **Plan** mode too.

## What Pier does not do

These need a terminal, another git program, or Pi:

- commit only some of the files, or change the last commit;
- undo or copy a commit;
- set changes aside (stash);
- merge one branch into another, except a copy into its project;
- rebase, tag, rename or delete a branch;
- add or change a remote;
- review or merge a pull request, or choose another branch for it to go into. **Open on GitHub** in the menu of the branch at the top of the window takes you to the project's page (the name follows your host).
