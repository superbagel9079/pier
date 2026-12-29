# Models and agents

This page explains how to connect Pier to AI models, choose which model answers, save your favourite setups as presets, and let Pi hand work to agents.

Pier does not come with a model. You need a key, a plan you sign in to, or a model server on your own computer.

- [Words used here](#words-used-here)
- [Connect a provider](#connect-a-provider)
- [Several accounts of one provider](#several-accounts-of-one-provider)
- [Local servers and other endpoints](#local-servers-and-other-endpoints)
- [Choose the model](#choose-the-model)
- [Thinking](#thinking)
- [Roles and Auto](#roles-and-auto)
- [Backup models: when a model runs out](#backup-models-when-a-model-runs-out)
- [Presets](#presets)
- [Compare two models](#compare-two-models)
- [Agents](#agents)
- [Your own agents](#your-own-agents)
- [Cost](#cost)
- [Where all this is kept](#where-all-this-is-kept)

## Words used here

| Word | Meaning |
| --- | --- |
| Model | The AI that reads your messages and answers. |
| Provider | The company or program that runs the model: Anthropic, OpenAI, a server on your PC. |
| Key | A secret text a provider gives you. It says who pays. |
| Sign-in | Using a plan you already pay for, without a key. |
| Role | A job (answering you, reading images, reviewing) that you give a model to. |
| Agent | A second Pi that the first one starts for one task. |

## Connect a provider

Everything here is in **Settings** > **Models**, part **Providers and accounts**.

![The Models page of the settings: the default model, the six roles, and three accounts](images/settings-models-roles.jpg)

### With a key

1. Create a key on the provider's website (see the table below).
2. Click **Add a provider** and choose the provider. The box **Search providers** filters the list.
3. If Pier shows **Add key**, click it. A provider that works only with a key goes straight to the field.
4. Paste the key in **Paste the key**. You can also fill in **Name (optional)**.
5. Click **Save**, or press Enter. Escape cancels.

The line then says **Key saved**.

| Provider | Where to get a key | Environment variable |
| --- | --- | --- |
| Anthropic | console.anthropic.com | `ANTHROPIC_API_KEY` |
| OpenAI | platform.openai.com | `OPENAI_API_KEY` |
| Google Gemini | aistudio.google.com | `GEMINI_API_KEY` |
| OpenRouter (hundreds of models with one key) | openrouter.ai | `OPENROUTER_API_KEY` |
| DeepSeek | platform.deepseek.com | `DEEPSEEK_API_KEY` |
| NVIDIA NIM | build.nvidia.com | `NVIDIA_API_KEY` |
| Mistral | console.mistral.ai | `MISTRAL_API_KEY` |
| Groq | console.groq.com | `GROQ_API_KEY` |
| xAI | console.x.ai | `XAI_API_KEY` |
| Cerebras | cloud.cerebras.ai | `CEREBRAS_API_KEY` |
| Together AI | api.together.ai | `TOGETHER_API_KEY` |
| Fireworks | fireworks.ai | `FIREWORKS_API_KEY` |

If one of these variables is already set in Windows, the provider appears by itself with a line such as **From ANTHROPIC_API_KEY**. Pier cannot remove a key that comes from the environment. **Replace the key…** saves another one in Pi's file.

### By signing in

You can sign in instead of using a key with:

| Provider | What you need |
| --- | --- |
| Anthropic | An Anthropic account (a key works too). |
| **ChatGPT (Codex)** | ChatGPT Plus or Pro. Pi uses your plan. |
| **GitHub Copilot** | A Copilot plan. |

1. Click **Add a provider** and choose the provider. For ChatGPT and GitHub Copilot, Pi opens at once in a window of its own.
2. For Anthropic, click **Sign in…** to open that window.
3. In the window, type `/login`, press Enter, and choose the provider.
4. Follow the steps in your web browser.

When Pi has saved the sign-in, the line in Pier says **Signed in**. You can close the window. If you closed it too early, click **Sign in…** to open it again.

This is different from the **Accounts** page of the settings, which is for GitHub, GitLab and Forgejo. See [Git](git.md#sign-in-to-github-gitlab-or-forgejo).

### Another provider

Pi knows more providers than the ones above. Choose **Another one, in Pi…** at the end of the **Add a provider** menu, then type `/login` in the window that opens. A provider added this way shows in Pier, sometimes under the id Pi gives it. You can rename and remove it there, but not add a second account of it.

### Change or remove a provider

Click the **…** button at the end of its line:

| Choice | What it does | Shown for |
| --- | --- | --- |
| **Rename…** | Changes the name Pier shows. | Every connected provider |
| **Replace the key…** | Puts another key in place of the old one. | Keys, also those of the environment |
| **Sign in again…** | Opens Pi's window for a new `/login`. | Sign-ins |
| **Add another account…** | Adds a second key or sign-in. See below. | Providers Pier lists |
| **Remove…** | Asks once more: **Remove it** or **Cancel**. | Saved keys and sign-ins, and every account you added |

If the default model used what you removed, the default goes back to **Pi chooses**.

### When a change takes effect

Pi reads keys when a conversation starts. Open conversations keep what they had. New conversations use the change.

## Several accounts of one provider

You can have, for example, a personal and a work account of Anthropic, each with its own key or sign-in.

1. On the provider's line, click **…**, then **Add another account…**.
2. Type a name (`work`, `personal`) and click **Add**.
3. Click **Add key** or **Sign in…** on the new line. If the provider works only with a key, the key field opens by itself. For a sign-in, choose the account's name in Pi's `/login` list.

Details:

- The new account is shown as "Anthropic (work)". Pi knows it as `anthropic~work`. Renaming it does not change that id.
- In the model lists, the account's name is added when several accounts have the same model.
- Removing an added account removes its key or sign-in and takes its models out of the roles.

## Local servers and other endpoints

You can use models that run on your PC, or any server that speaks one of the four supported APIs.

1. Start the server, and load a model in it.
2. Click **Add a provider**. Under **Servers**, choose one.
3. Check the **Address**.
4. Click **Find models**. Pier asks the server for its list and fills in **Models**. It then says how many it found. Delete the lines you do not want.
5. Click **Save**.

| Choice | Address filled in |
| --- | --- |
| Ollama | `http://localhost:11434/v1` |
| LM Studio | `http://localhost:1234/v1` |
| llama.cpp server | `http://localhost:9931/v1` |
| vLLM | `http://localhost:8000/v1` |
| Other endpoint | `https://` (complete it yourself) |

The fields:

| Field | Meaning |
| --- | --- |
| **Name** | What Pier shows. |
| **Id** | How Pi names it, as in `provider/model`. Letters, digits, `-`, `_` and `.` only. Two providers cannot have the same one: a second Ollama gets `ollama-2`. |
| **Address** | Starts with `http://` or `https://`. |
| **API** | **OpenAI compatible (chat completions)** (the default), **OpenAI responses**, **Anthropic compatible** or **Google compatible**. |
| **Key** | A key, `$VARIABLE` (an environment variable) or `!command` (a command that prints the key). A local server ignores it, but Pi needs one to list the models. |
| **Models** | One model id a line, such as `qwen2.5-coder:7b`. At least one. |

**Find models** works only for addresses that start with `http://`. For an `https://` address, type the model ids yourself. It sends the key only if you typed the key itself, not a `$VARIABLE` or a `!command`. It waits 3 seconds for a connection and 5 seconds for the answer. If nothing answers, Pier asks "is the server started?". If the server answers with an empty list, Pier says "The server has no model loaded."

The line of a server says how many models it has. Its **…** menu has **Edit…** and **Remove…**.

These servers are kept in Pi's `models.json`. Settings in that file that Pier has no field for (headers, context size) are kept when you edit a server. If the file has comments or a mistake, Pier does not change it and asks you to edit it by hand.

## Choose the model

### For all new conversations

In **Settings** > **Models**, part **New conversations**:

- **Model**: the default model. Not set, it says **Pi chooses**.
- **Thinking**: the default thinking level. Not set, it says **Pi's default**.

These two are written in Pi's own `settings.json`. Pi started in a terminal uses them too.

### For one conversation

- Before it starts: use the model button of the message box on the New conversation page. **Default model** means the one set in the settings.
- Once it is open: use the model button in the message box, at any time.

The menu can be searched. Each model shows what it can do, such as "Thinks before it answers, reads images" or "Text only". On the New conversation page and in the settings, it also shows its context size (how much text it can hold). A menu shows at most 200 models at once in an open conversation, 300 elsewhere. Type in the search to find another. **Providers and accounts…** at the bottom opens the settings.

If the list is empty, Pier says "No model yet. Add a key or sign in first." and offers **Set up a provider…**. If Pi did not send its models, Pier tries again by itself. See [Troubleshooting](troubleshooting.md).

## Thinking

Some models can think before they answer. More thinking is often better for hard tasks. It is also slower and costs more.

The levels are **Off**, **Minimal**, **Low**, **Medium**, **High**, **Extra high** and **Max**. In an open conversation, Pier shows only the levels its model accepts, and no choice if there is only one. On the New conversation page and in the settings, all levels show, and Pi lowers your choice to what the model accepts.

## Roles and Auto

A role gives a job to a model. With roles, a strong model can answer you while a cheaper one searches the code.

Set them in **Settings** > **Models**, part **Roles**.

| Role | What it is for | When not set |
| --- | --- | --- |
| **Orchestrator** | The model behind Auto: it answers you and calls the agents. | **Not set**: there is no Auto |
| **Vision** | Used only for messages with an image. | **Same as the orchestrator** |
| **Scout** | The agent that reads and searches the code. | **Same as the conversation** |
| **Planner** | The agent that plans a change. | **Same as the conversation** |
| **Worker** | The agent that makes changes. | **Same as the conversation** |
| **Reviewer** | The agent that reviews changes. | **Same as the conversation** |

To empty a role, open its menu and choose the first entry, which is the text of the last column. If the role has [backups](#backup-models-when-a-model-runs-out), remove them first with **Remove**.

### Auto

Once **Orchestrator** has a model, the model lists have one more entry under **Pier**: **Auto** in an open conversation, `auto` on the New conversation page and in the settings. Choose it, and Pier picks the model for each request: Vision's for a message with an image, the orchestrator's for the rest.

- If you had no default model, setting the orchestrator makes Auto the default for new conversations. If you had one, it stays. If you empty the orchestrator while Auto is the default, the default goes back to **Pi chooses**.
- With Auto, the model button also shows which model answered, such as "Auto → claude-sonnet-4-5".
- **Orchestrator** and **Vision** work only through Auto. If you pick a model yourself, that model answers everything, images included.
- The roles of the agents work in every conversation, with or without Auto.
- Vision's model gives the first answer to your message with the image. If Pi then uses tools, the steps after it go to the orchestrator's model, unless Vision's model is also one of the orchestrator's. So choose an orchestrator that can read images if a task needs the image all along.
- If no Vision model has a key or sign-in, the orchestrator's is used.

If you change the models of a role, open conversations follow at their next request. A role you set for the first time is known only to conversations started after that.

## Backup models: when a model runs out

Each role can have up to 4 models: the first one, and 3 backups in order.

1. Next to the role's model, click **+** ("Add a backup model, used when the one before cannot answer").
2. Choose the model.
3. To remove a backup, open its menu and choose **Remove**.

Pier goes on to the next model in three cases:

| What happened | What Pier says |
| --- | --- |
| No money or quota left | "has no credit left" |
| A rate or usage limit | "hit its limit" |
| A key or sign-in refused or expired | "needs a new key or sign-in" |

You then see a line such as "Anthropic (work) › claude-sonnet-4-5 hit its limit. Pi goes on with OpenAI › gpt-5.6-sol." The work continues from where it was.

The rules:

- The model that ran out is passed over for 30 minutes in that conversation. If all models of the role have run out, the first one is tried again.
- Other failures, such as a lost connection, do not change the model. Pi tries the same one again.
- While Pi works on a request, Pier does not go from one signed-in plan to another signed-in plan of the same provider. It does go from a plan to a key, or to another provider. At your next message, Pier takes the first model of the role that has not run out, whatever its account.
- If all Vision models have run out, the orchestrator's models take over.
- If you press Stop, nothing continues.
- Backups exist only for roles. A model you picked yourself has none.
- If no model of a role has a key or sign-in, Pi stops with "No model of the … role can answer: choose one, or add a key, in Pier's Settings › Models."

## Presets

A preset saves a model, a thinking level, tools, a folder and instructions under one name. You pick it when you start a conversation. A preset does not change a conversation that is already open.

There is no form for presets. They are written in a file, `%APPDATA%\pier\presets.json`.

### Write a preset

1. Open the New conversation page and click the model button.
2. Under **Presets**, choose **Write one…**. It says **Edit presets…** once you have some.
3. The file opens in your default editor. The first time, Pier creates it with two examples.
4. Change it and save.
5. Open the model menu again. Pier reads the file each time the menu opens.

You can also open the file from **Settings** > **Approvals**, line **Presets**, button **Edit…**.

### Use a preset

Open the model button on the New conversation page and choose the preset. Pier fills in its model, thinking level and folder. Without a `cwd`, the folder does not change. You can still change them before you send. Choose the same preset again to take it off: this also clears the model and the thinking level.

### The file

The file is a list. Each preset has these keys:

| Key | Needed | Value |
| --- | --- | --- |
| `name` | Yes | What the menu shows. |
| `model` | No | `provider/model`, such as `anthropic/claude-sonnet-4-5`. |
| `thinking` | No | `off`, `minimal`, `low`, `medium`, `high`, `xhigh` or `max`. |
| `tools` | No | The tools Pi may use. A list (`read,grep,find,ls`), or changes to the usual set (`+codemode,-write`). |
| `cwd` | No | The full path of a folder that exists. |
| `appendSystemPrompt` | No | Instructions added to Pi's own prompt: text, or the path of a text file. |

An example:

```json
[
  {
    "name": "Quick answers",
    "model": "openrouter/deepseek/deepseek-v4.1-flash",
    "thinking": "low"
  },
  {
    "name": "Read-only review",
    "tools": "read,grep,find,ls",
    "appendSystemPrompt": "Review the code without changing anything and list the problems, most serious first."
  },
  {
    "name": "Blog",
    "cwd": "C:\\work\\blog",
    "model": "anthropic/claude-sonnet-4-5",
    "thinking": "medium"
  }
]
```

In JSON, write each `\` of a path twice.

If the file has a mistake, no preset loads and the menu says what is wrong. Mistakes are: text that is not valid JSON, an unknown key, an unknown thinking level, an empty name, a folder that is not a full path or does not exist.

A preset is not a safety limit. To control what Pi may do, use the [modes](approvals.md#modes).

## Compare two models

Two models get the same request. You see both side by side, with what each cost, and keep one.

1. On the New conversation page, choose the project and click **Compare**.
2. Choose the two models, left and right of "or". The same model with two thinking levels works too.
3. Write your message and send it. Two conversations open side by side.
4. Over each one, a line gives its model, its cost and the time it worked. When both are done, click **Keep this one** over the one you prefer.

What **Keep this one** does depends on how they worked:

| They worked | When | Keep this one |
| --- | --- | --- |
| Each in its own copy | The project is a git repository with a commit | Pier says what is lost with the other, then asks. **Merge into** and the branch: the changes go into your project, as with [Merge a copy back](git.md#merge-a-copy-back). **Keep in its copy**: you go on there, and merge later. The other conversation closes and its copy is deleted. |
| Both in your folder, in **Plan** | You chose Plan, or the folder has no git | The other conversation closes. It stays in the list. |

Good to know:

- You pay for two answers.
- The copies hold the last commit. Changes you have not committed are not in them, nor the files git ignores. To ask about those changes, choose **Plan**: both then read your folder as it is.
- You can write to both and go on before you choose. If one pane is closed, **Show both** brings the two back.
- If the merge fails, both stay as they are, and the reason shows over the conversation.
- If you close one of them, or Pier, the comparison ends. The conversations and their copies stay: merge or discard each in its [Git tab](git.md#work-in-a-separate-copy).

## Agents

An agent is a separate Pi that the conversation's Pi starts for one task. It has its own context, so the main conversation does not fill up with every file the agent read. It reports back when it has finished.

Pi calls an agent with a tool named `subagent`, and decides when. You can also ask in your message: "Have the change reviewed by the reviewer agent".

### The four agents

| Agent | What it does | Tools |
| --- | --- | --- |
| **scout** | Finds what matters in the code for a task. | `read`, `grep`, `find`, `ls`, `bash` |
| **planner** | Turns findings into a plan of small steps. | `read`, `grep`, `find`, `ls` |
| **worker** | Does a task. | Every tool |
| **reviewer** | Looks for bugs, security problems and unclear code. | `read`, `grep`, `find`, `ls`, `bash` |

The scout and the reviewer are told to use `bash` only to read. This is an instruction, not a lock. Their commands go through the same approvals as any other.

The scout, planner and reviewer do not have MCP servers or the browser. The worker does.

### What agents may do

- Pi asks you before it calls agents. In **Plan** mode it cannot call them.
- An agent follows the mode of its conversation. If you change the mode while it works, it follows.
- What it asks shows in the conversation, with the agent's name on the request. See [Agents' requests](approvals.md#agents-requests).
- It uses the thinking level of the conversation, unless its own file names a model.
- If you press Stop, every agent stops.
- Its conversation is not saved. You see its task and its last answer. An answer over 50 KB is cut for the main Pi, but you can read it whole in Pier.
- If an add-on inside an agent asks something other than yes or no, the question is cancelled. Nobody is asked.

### How they work together

| Way | What happens |
| --- | --- |
| One | One agent does one task. |
| In parallel | Up to 8 tasks in one call, at most 4 at the same time. |
| One after the other | Each agent gets the answer of the one before. The chain stops at the first failure. |

### Follow the agents

![A conversation where Pi called three agents: the scout has finished, the worker is running, the reviewer failed](images/agents.jpg)

The conversation shows a line such as "Pi called 3 agents", and one button for each agent with its state and model. The line says when they work "in parallel" or "one after the other", and how many are running.

| Sign | The agent |
| --- | --- |
| Turning ring | Works |
| Yellow dot | Waits for your answer |
| Empty circle | Waits for the one before |
| Green check | Has finished |
| Red cross | Failed. Point at it to read why |

Click an agent to see:

- what it was asked, and what it answered;
- how many turns it took, the size of its context, and its model;
- its copy of the repository, if it has one.

While an agent runs, or while its copy waits for you, it also shows under **Agents** in the right column, tab **Overview**. A line there counts the agents called earlier in the conversation, with their cost.

### Agents that write at the same time

When agents run in parallel, each one that can write files gets its own copy of the repository (a git worktree). They cannot overwrite each other. Your own folder does not change until you merge.

Under the agent, choose:

| Button | What it does |
| --- | --- |
| **Changes** | Shows what the agent changed. Only if it changed something. |
| **Merge** | Commits its changes with the agent's name and the first line of its task as the message, such as "worker: Fix the parser", and merges them into your current branch. Then the copy is removed. Only if it changed something. |
| **Discard** | Asks **Discard? Click again**, then deletes the copy and its changes. |

Good to know:

- The copy starts from your last commit. Changes you have not committed are not in it.
- Outside a git repository, or before its first commit, there are no copies. The agents then all work in the same folder.
- An agent on its own, or in a chain, works directly in your folder.
- Only agents with the `write` or `edit` tool, or with every tool, get a copy.
- If your folder has other changes in the same lines, the merge is undone and Pier says why. If a merge is already under way in your folder, finish it first.
- A merge is also refused if the agent changed another git repository inside the copy.
- A copy with no change is removed by itself. It stays if it holds files that git ignores.
- Copies are kept in `%LOCALAPPDATA%\pier\worktrees`, on branches named `pier/<agent>-…`.

## Your own agents

An agent is a text file that ends in `.md`. Put it in `%USERPROFILE%\.pi\agent\agents` to use it in every project.

```markdown
---
name: translator
description: Translates the texts of the site and keeps the formatting
tools: read, grep, find, ls, edit
model: anthropic/claude-haiku-4-5
---

You translate the site's texts into French.
Keep the Markdown formatting as it is. Report each file you changed.
```

| Key | Needed | Meaning |
| --- | --- | --- |
| `name` | Yes | What Pi calls it. |
| `description` | Yes | Tells Pi when to use it. |
| `tools` | No | A list with commas. Left out, the agent has every tool. |
| `model` | No | `provider/model`. Left out, the model of its role is used, else the conversation's. |

The text under the second `---` is the agent's instructions.

- A file without a `name` or a `description` is ignored, with no message.
- A file with the name of a built-in agent replaces it. A replaced scout, planner, worker or reviewer still uses its role's model, unless the file names one.
- Agents with other names have no role in the settings.
- Pier does not start an agent in a folder that holds a program such as `git.exe` or `npx.cmd`. See [Projects](projects.md#if-pi-does-not-start-in-a-folder).

### Agents of a project

A project can have its own agents in `.pi\agents`, in its folder or in one above it. Pi must ask for them, so say in your message that you want the project's agents. Before they run, Pier asks "Run the project's own agents?", because they are written by whoever made the repository. It does not ask if you have [trusted the project](projects.md#trust).

## Cost

The money shown is what Pi reports, from the prices it knows. Your provider's bill is what counts.

- Point at the ring next to the send button to see how full the context is and what the conversation has cost. In a narrow pane the ring is hidden.
- **Overview**, in the right column, shows the same under **Context**.
- What agents cost shows at the right of the line "Pi called 3 agents", and is part of the conversation's total. Point at an agent to see its own cost.

### See where it goes

Open **Settings**, then **Spending**. Or click the ring, then **See what everything cost**.

1. Choose **7 days**, **30 days** or **12 months**. Each bar is a day, or a month. Point at one for its amount.
2. Below are the **Projects**, the **Models** and the **Conversations** it went to, the dearest first. Click a conversation to open it.

Good to know:

- The reviews of your changes are in the totals, the projects and the models, not in the list of conversations.
- Pier counts from the conversations Pi keeps on your computer: those from before are there too, and no model is asked. A conversation you deleted is no longer counted.
- A fork holds a copy of the conversation it comes from. That part is counted once, for the first one.
- What agents cost is counted for the conversation that called them, and for the model each one used.
- Work done in a [separate copy](git.md#work-in-a-separate-copy) counts for its project while the copy exists.
- The amounts are Pi's. With a subscription, they are what the same use would cost with a key. A model whose price Pi does not know shows $0, with its tokens.

### Set a limit

Pi can ask you before it spends more than you want.

1. Open **Settings**, then **Spending**.
2. Under **Limits**, choose an amount for **Ask when a conversation has cost**, for **Ask when a day has cost**, or for both. For another amount, write it at the foot of the menu, such as `7.50`, then press Enter. There is no limit until you choose one.

The change holds at once, in the conversations already open too.

- **Near the limit**, from 80 % of it, a line in the conversation says so, once.
- **At the limit**, Pi waits before its next request to the model, and a card asks: "This conversation has cost $5.02. Your limit is $5.00." Nothing is spent while it waits, however long that is.
- **Go on, up to $10.02** lets Pi spend the same amount again, then it asks again. For the day, this holds for all your conversations.
- **Stop here** stops Pi. The conversation stays, and Pi asks again at your next message.

Good to know:

- A [review of your changes](git.md#review-the-changes-first) counts in the day, and does not start once the day's limit is reached. The limit of a conversation does not see it.
- The request under way always ends, so the cost can go a little past the limit. With several agents at work, each may end its own.
- The agents' cost counts, and they wait too. One card asks for all of them.
- The day is your computer's, from midnight. It counts what Pi's conversations in Pier cost, not Pi in a terminal.
- With a subscription, you do not pay by the request. The amount is what the same use would cost with a key: a way to measure, not your bill.
- A model whose price Pi does not know counts as $0: the limit does not see it.
- When you close Pier or open the conversation again, Pi forgets that you let it go past the conversation's limit, and asks at your next message.
- The limit is Pier's own. For a real cap on the bill, set one on your provider's website too.

### Spend less

Give **Scout** a cheaper model, lower the thinking level, and start a new conversation for a new subject.

## Where all this is kept

| File | What it holds |
| --- | --- |
| `%USERPROFILE%\.pi\agent\auth.json` | Keys and sign-ins. Pi's file. Do not share it. |
| `%USERPROFILE%\.pi\agent\settings.json` | The default model and thinking level. Pi's file. |
| `%USERPROFILE%\.pi\agent\models.json` | Local servers and other endpoints. Pi's file. |
| `%USERPROFILE%\.pi\agent\agents\` | Your own agents. |
| `%APPDATA%\pier\roles.json` | The models of each role and the names of your accounts. No keys. |
| `%APPDATA%\pier\presets.json` | Presets. |

If the `PI_CODING_AGENT_DIR` environment variable is set, Pi's files are in that folder instead.

`roles.json` looks like this:

```json
{
  "accounts": [
    { "id": "anthropic~work", "base": "anthropic", "name": "Anthropic (work)" }
  ],
  "roles": {
    "orchestrator": ["anthropic/claude-sonnet-4-5", "anthropic~work/claude-sonnet-4-5"]
  }
}
```

If this file has a mistake, the **Models** page shows the error, and Pi works as if no role or added account were set.

More on what is kept and what is sent: [Data and privacy](data-and-privacy.md).
