# Add-ons

Add-ons give Pi new abilities. This page explains the three kinds, and how to find, install, turn off and remove them safely.

- [The three kinds](#the-three-kinds)
- [Before you install: safety](#before-you-install-safety)
- [Find and install](#find-and-install)
- [Add one by hand](#add-one-by-hand)
- [Everywhere or in one project](#everywhere-or-in-one-project)
- [Turn off or remove](#turn-off-or-remove)
- [Trust](#trust)
- [Pier's own server: pier-browser](#piers-own-server-pier-browser)
- [Where add-ons are kept](#where-add-ons-are-kept)
- [Limits](#limits)
- [If something does not work](#if-something-does-not-work)

## The three kinds

| Kind | What it is | Example |
| --- | --- | --- |
| **Skills** | Instructions Pi loads when a task fits them. A folder with a `SKILL.md` file. | How to fill in a PDF form |
| **MCP servers** | Tools and data from other programs and services. | Read your Notion pages |
| **Packages** | Extensions, skills, prompts and themes shared as one, from npm or git. | A set of new commands for Pi |

They are in **Settings** > **Add-ons**. Each kind has a tab, with two views: **Installed** and **Discover**.

Pier uses Pi's own files. What you install in Pier is also there when you use Pi in a terminal, and the other way round.

**Every change applies to new conversations.** Conversations that are already open do not change.

## Before you install: safety

Nobody reviews most add-ons. Read who made one before you install it.

| Kind | What it can do | What protects you |
| --- | --- | --- |
| Skill | It is text that Pi follows. It can tell Pi to run commands. | Pi's commands go through the [approvals](approvals.md). Read the skill first. |
| MCP server that is a program | It runs on your computer, with your rights, from the moment Pi starts it. | Its tools ask before they run. The program itself is not confined. |
| MCP server on the internet | What Pi gives its tools is sent there. | Its tools ask before they run. |
| Package | Its extensions are code that runs with your rights in every conversation. | Its tools ask before they run. The rest of its code does not ask. Install only what you trust. |

In **Plan** mode, tools of MCP servers and extensions are refused. In the other modes they ask each time, because Pier cannot tell what they will touch. The exception is Pier's own browser: [reading a page does not ask](browser.md#what-pi-asks-before-doing).

## Find and install

![The Add-ons page, tab MCP servers, view Discover: a search field, then servers grouped by what they are for](images/addons-discover.jpg)

1. Open **Settings** > **Add-ons** and choose a tab: **Skills**, **MCP servers** or **Packages**.
2. Choose **Discover**.
3. Type in the search field. The search starts when you stop typing, or when you press Enter. Before you type, a few suggestions show. For MCP servers, they are grouped by what they are for, and each one comes from the maker of the service.
4. Click a result. Its page opens. Nothing is installed yet.
5. Read the page: where it comes from, the warning, and **What it adds**.
6. If there is a part **What it needs**, fill it in. This is often a key for the service. **Install** stays off until the fields marked "required" are filled.
7. Next to **Install for**, choose **Everywhere** or **One project**.
8. Click **Install**.

**Back** or Escape returns to the list. Links such as **On GitHub**, **On skills.sh**, **Website**, **Repository** and **On npm** open the source in your web browser.

### Where the results come from

| Tab | Source | Good to know |
| --- | --- | --- |
| **Skills** | GitHub: `anthropics/skills`, `badlogic/pi-skills` and `obra/superpowers`, or a repository you type as `owner/repository` | A word searches the names and descriptions of those three. GitHub answers 60 requests an hour. |
| **MCP servers** | The official registry, registry.modelcontextprotocol.io | At most 60 results. The registry checks who owns a name. It does not review the servers. |
| **Packages** | npm, packages marked `pi-package` | At most 30 results. Anyone can publish one. |

### What a server needs

- What you type under **What it needs** is kept in `mcp.json` in plain text. With **One project**, that file is inside the project, so your key can reach everyone who gets the repository. To avoid this, put the secret in an environment variable of Windows and type `${NAME}` in the field.
- A server from npm runs with `npx`, which comes with Node.js.
- A server from PyPI runs with `uvx`, which comes with uv. You must install uv yourself.
- If a server has both a package and an internet address, Pier uses the package, unless the package requires a key.
- GitHub's server needs a personal access token, which you create in GitHub's settings. Paste it in **Authorization**.

### Sign in to a service

Servers such as Linear, Notion or Supabase work with your account. When you install one, Pier connects to it, and your web browser opens on the service's own sign-in page. Accept there, then come back to Pier: it says how many tools the server has. **Stop** gives up, and Pier gives up by itself after 3 minutes. The server stays installed.

To sign in later or again, click the key at the end of its row in **Installed** (**Connect or sign in**). Pi keeps the sign-in, not Pier. Some services accept only the programs they have approved: the message then says why.

## Add one by hand

At the bottom of **Installed**:

| Tab | Field | What to type | Button |
| --- | --- | --- | --- |
| **Skills** | **Skills of a GitHub repository** | `owner/repository`, or its `https://github.com/` address | **Look** |
| **MCP servers** | **Add a server** | A command (`npx -y some-mcp-server`) or an address (`https://…/mcp`) | **Add** |
| **Packages** | **Install a package** | `npm:@scope/name`, `git:github.com/user/repo`, or a folder | **Install** |

- **Look** shows the skills of the repository in **Discover**. You then choose which to install.
- A server's **name** is optional. Without one, Pier makes a name from the command or the address. A name has letters, digits, `_` and `-` only, and must not exist already.
- In a command, put quotes around a part that has spaces.

You can also copy a folder that has a `SKILL.md` file into `%USERPROFILE%\.pi\agent\skills`. It shows in the list.

## Everywhere or in one project

The button above the **Installed** list chooses what you see: **Everywhere**, or one of your projects.

- **Everywhere**: in every conversation, whatever the folder.
- A project: only in conversations opened in that folder. The files are inside the project, so other people who use the same repository can get them too.

A project's add-ons work only if you [trust](#trust) the project.

If a project has its own entry for a server that is also installed everywhere, the row says "Installed for all projects. This switch is for this project only." Pier shows this when the entry exists. It does not create one.

## Turn off or remove

| Kind | Turn off | Remove |
| --- | --- | --- |
| Skill | Its switch | Deletes the skill's folder |
| MCP server | Its switch | Deletes its entry in `mcp.json`, with the keys typed in it |
| Package | Not possible | Pi uninstalls it |

To remove: click the bin at the end of the row (**Remove**), then **Remove** again. **Keep** cancels.

**A removed skill is deleted for good.** It does not go to the Recycle Bin. If you changed the skill yourself, turn it off instead or copy its folder first.

A skill that is off keeps its files. An MCP server that is off keeps its settings.

## Trust

A project can bring its own add-ons, in a folder named `.pi`. When you open a project that someone else made, those files are theirs. Pi therefore skips them until you say that you trust the project.

A line then says so, with a **Trust** button. You find it here when you choose the project, on the page of an add-on you install for one project, and on the project's page. Read the `.pi` folder before you click it.

What trust covers, and how to take it back: see [Trust](projects.md#trust).

## Pier's own server: pier-browser

The list of MCP servers has one called `pier-browser`. Pier adds it, and updates it each time Pier starts. It lets Pi use [Pier's browser](browser.md).

- Turn it off if you do not want Pi to use the browser. It stays off.
- If you remove it, Pier adds it again at the next start, turned on.

## Where add-ons are kept

`~` is your user folder, `%USERPROFILE%`.

| Kind | Everywhere | In a project |
| --- | --- | --- |
| Skills | `~\.pi\agent\skills` and `~\.agents\skills` | `.pi\skills` and `.agents\skills` |
| MCP servers | `~\.pi\agent\mcp.json` | `.pi\mcp.json` |
| Packages | The `packages` list in `~\.pi\agent\settings.json` | The `packages` list in `.pi\settings.json` |

- Pier installs skills in the first folder of each cell. It lists both.
- A skill that is off is written as `-<folder>` in the `skills` list of `settings.json`. A server that is off has `"enabled": false` in `mcp.json`.
- Pier finds skills up to 4 folders deep. It skips hidden folders and `node_modules`.
- If the `PI_CODING_AGENT_DIR` environment variable is set, it replaces `~\.pi\agent`.

## Limits

- A skill can have at most 300 files and 5 MB in total.
- A skill with the same name as an installed one is refused. Remove the old one first.
- Pier does not update skills. Remove the skill and install it again. For packages, see [Updates](settings.md#updates).
- Pier makes one change at a time. **Install** waits until the other change has finished.
- Downloads use `https` only, and stop after 20 seconds or 8 MB for each file.
- An MCP server from the registry is listed only if it has an internet address Pi can use, or an npm or PyPI package.

## If something does not work

| What you see | What to do |
| --- | --- |
| A search fails | Click **Try again**. For skills, GitHub's limit of 60 requests an hour may be reached: wait. |
| The add-on is installed but Pi does not use it | Start a new conversation. If it is in a project, check that the project is trusted. |
| "is added, but not connected" | Click the key at the end of its row in **Installed** to try again. In a project, [trust](#trust) it first. |
| An MCP server does not answer | Open **Settings** > **System** > **Health**. It says whether Node and `npx` were found, and what each server last answered. "Not called since Pier started" is normal: Pi starts a server when it first uses one of its tools. |

More help: [Troubleshooting](troubleshooting.md).
