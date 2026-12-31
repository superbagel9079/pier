# Settings

This page lists every setting of Pier: what it does, its choices, its default, and its name in the settings file.

- [Open, search and leave Settings](#open-search-and-leave-settings)
- [Appearance](#appearance)
- [Conversations](#conversations)
- [Scheduled](#scheduled)
- [Approvals](#approvals)
- [Projects](#projects)
- [Models](#models)
- [Add-ons](#add-ons)
- [Accounts](#accounts)
- [Spending](#spending)
- [System](#system): Health, Updates, Diagnostics, Advanced
- [The settings file](#the-settings-file)

## Open, search and leave Settings

- To open Settings, press Ctrl+, (comma) or click the gear at the bottom left.
- To find a setting, press `/` or click **Search**, then type a word. Pier shows the settings and the pages that match.
- To leave, press Escape or click **Settings** (with the arrow) at the top left.

Every change is saved at once. There is no Save button, except where you write a text (a project's instructions, a server's address).

In the **Theme** list and in the backdrop **Style** list, the whole window shows the choice under the pointer. Nothing changes until you click.

If a request waits for your answer while Settings is open, the page shows **Pi waits for you** with a **Go to it** button.

A dot beside **System** means something needs you there:

| Dot | Meaning |
|---|---|
| Red | The Pi of an open conversation has stopped, or Node, npx or WebView2 was not found. Those three are looked for when **Health** is first opened, so before that the dot does not tell. |
| Yellow | Errors were written down since you last looked at **Health** |
| The theme's accent colour | An update is available; a click opens **Updates** |

Settings are for the whole of Pier. Only a project's page, and the lists of add-ons for one project, are about a single project.

## Appearance

![The Appearance page: Theme, Dark or light and Accent colour, then the Backdrop, Text and Window sections](images/settings-appearance.jpg)

| Setting | Choices | Default | What it does | Key in the file |
|---|---|---|---|---|
| **Theme** | Pier, Graphite, Paper, Midnight, Nord, Catppuccin, Gruvbox, Tokyo Night, Rosé Pine, Everforest, Solarized, GitHub, Dracula, One, Kanagawa, Ayu, Monokai, Flexoki | Pier | The set of colours. Each has a dark and a light version. | `look` |
| **Dark or light** | **Same as Windows**, **Dark**, **Light** | Same as Windows | Which version of the theme shows. | `theme` |
| **Accent colour** | **Theme**, **Wallpaper**, **Custom** | Theme | The colour of links, file names and what is chosen. **Wallpaper** takes it from the backdrop picture (Windows' wallpaper, or your own picture). | `accent`, `accentFromPicture` |
| **Your colour** | Six colours, or **Any colour** | Blue | Shows only with **Custom**. | `accent` |

With **Wallpaper**, a grey picture gives no colour. Pier then keeps the theme's accent, and a line on the page says so: **No colour in your wallpaper**.

### Backdrop

| Setting | Choices | Default | What it does | Key in the file |
|---|---|---|---|---|
| **Style** | **Off**, **Aurora**, **Mesh**, **Linear**, **Glow**, **Dusk**, **Horizon**, **Halo**, **Corners**, **Dawn**, **Prism**, **Tide**, **Windows' wallpaper**, **Your picture** | Aurora | What lies behind the window's content: a gradient, or a blurred picture. | `backdrop`, `gradient`, `backdropImage` |
| **Intensity** | 5 to 60 % | 21 % | How strongly the gradient or the picture shows. | `gradientIntensity` |
| **Colours** | **Theme**, **Custom** | Theme | The two colours of the gradient. **Custom** shows two buttons, **First colour** and **Second colour**. | `gradientColors` |
| **Dithering** | On, off | On | No visible bands between two shades. | `dither` |
| **Drift** | On, off | On | The light of the gradient moves, very slowly. It moves only when animations are on. | `gradientDrift` |
| **Around the window** | On, off | On | The backdrop also lies behind the columns and the bars. | `gradientAround` |

**Your picture** takes a JPG, PNG, WebP, GIF or BMP file. **Choose…** picks another one. **Colours**, **Dithering** and **Drift** are hidden while a picture is the backdrop.

### Text

| Setting | Choices | Default | What it does | Key in the file |
|---|---|---|---|---|
| **Font** | Segoe UI, Arial, Calibri, Verdana, Tahoma, Trebuchet MS: those your PC has | Segoe UI | The font of the interface and of the conversations. | `uiFont` |
| **Code font** | Cascadia Mono, **Interface font**, JetBrains Mono (comes with Pier), Cascadia Code, Consolas, Lucida Console, Courier New: those your PC has | JetBrains Mono | The font of code, commands and files. | `codeFont` |
| **Text size** | 90 %, 100 %, 110 %, 125 % | 100 % | The size of everything in Pier. | `textSize` |
| **Sharp text** | On, off | On | Letters drawn by Windows, with your ClearType settings. A change applies after you restart Pier. | `subpixelText` |

**Sharp text** needs DirectX 12 and a graphics card that supports it. When it is not possible, the page says: "This graphics card, or OpenGL, cannot draw letters this way: they keep their grey edges."

### Window

| Setting | Choices | Default | What it does | Key in the file |
|---|---|---|---|---|
| **Corners** | **Square**, **Slight**, **Round** | Square | The corners of cards and buttons: 0, 4 or 8 pixels. | `corners` |
| **Animations** | **Same as Windows**, **On**, **Off** | Same as Windows | Whether menus, lists and themes move when they change. | `motion` |
| **Hover help** | **Solid**, **Translucent** | Solid | The labels that say what a button does. | `translucentTips` |
| **Folded conversations** | **List**, **Column** | List | What shows when you point at a project while the left column is folded: that project's list, or the whole column. | `peekColumn` |
| **Material** | **Solid**, **Clear** | Solid | **Clear** shows the desktop through the gradient. A change applies after you restart Pier. | `material` |
| **Opacity** | 20 to 100 % | 80 % | How much of the window's background stays over the desktop. Shows only with **Clear**, and only when Windows' transparency effects are on. | `opacity` |

**Material** shows only while the backdrop is a gradient. **Clear** needs DirectX 12 and Windows' transparency effects (in Windows: Settings, Personalisation, Colours). When these are off, the page says so: turn them on, then restart Pier.

## Conversations

| Setting | Choices | Default | What it does | Key in the file |
|---|---|---|---|---|
| **Fold Pi's steps when it finishes** | On, off | On | The steps of a finished run become one line, such as "Read 2 files, ran 1 command". A click unfolds it. | `foldRuns` |
| **Send with** | **Enter**, **Ctrl+Enter** | Enter | The key that sends your message. The other key makes a new line. | `sendWithCtrlEnter` |
| **Send a dictation when you pause** | On, off | Off | A [dictation](message-box.md#dictate) that stops by itself is sent at once, with the rest of the box. Off, you read it first. | `dictationSends` |
| **Wrap long lines in files** | On, off | On | Long lines of an open file continue below. Off, you scroll sideways. The file view has the same switch. | `wrapFiles` |
| **Keep restore points for** | 7 days, 30 days, 90 days | 30 days | How long Pier keeps the copies of the project's files it saves before each of your messages. See [Restore points](restore-points.md#how-long-they-are-kept). | `restorePointsDays` |

### Call me back

| Setting | Choices | Default | What it does | Key in the file |
|---|---|---|---|---|
| **When Pi finishes** | On, off | On | The taskbar button flashes. A Windows notification shows too when Pier is not in front. | `flashWhenDone` |
| **When a request waits** | On, off | On | The same, when Pi needs an answer from you. | `flashWhenApproval` |
| **Keep the PC awake while Pi works** | On, off | On | Windows does not go to sleep during a run. The screen may still turn off. When all the work waits for your answer, the PC may sleep; while another agent still works, it does not. | `keepAwake` |

## Scheduled

The requests that start by themselves at an hour you chose, with **Run now**, **Pause** and **Delete**. See [Do it later](conversations.md#do-it-later). They are kept in `schedule.json`, not in the settings file.

## Approvals

How approvals work is on its own page: [Approvals](approvals.md).

| Setting | Choices | Default | What it does | Key in the file |
|---|---|---|---|---|
| **Deny a request left unanswered after** | 30 s, 1 min, 2 min, **Never**, or your own, from 10 s to a day | Never | A request nobody answers is refused after this time. Pi is told that you did not answer, not that you refused. It applies to conversations started from now on. | `denyAfterSecs` (seconds, `0` for never) |
| **Allowed commands** | **Edit…** | See [Allowed commands](approvals.md#allowed-commands) | Opens `allowlist.json`: the commands that run without asking, except in Plan. Pier creates the file with its default list the first time. | In `allowlist.json` |
| **Hide keys and passwords from the model** | On, Off | On | In what Pi's tools give back, a key or a password reads `[hidden by Pier]`. See [Hidden keys and passwords](data-and-privacy.md#hidden-keys-and-passwords). | `hideSecrets` |
| **Allowed sites** | A list | None | The sites where Pi clicks and types in Pier's browser without asking, except in Plan. Add one or remove one. See [Allowed sites](browser.md#allowed-sites). | In `sites.json` |
| **Allow all sites** | On, Off | Off | The same, on every site. A page can hold text that tries to give Pi orders: allowing each site is safer. | In `sites.json` |
| **Presets** | **Edit…** | None | Opens `presets.json`: a name for a set of Pi options (model, thinking, tools, folder, instructions). See [Presets](models-and-agents.md#presets). | In `presets.json` |

## Projects

This page lists your projects, and **Every project** first. Click a project to set:

- its **Name**, **Icon** and **Colour** in Pier;
- what Pi is told in it: **Instructions**, **Add to the prompt**, **Replace the prompt**;
- **Check after changes**: a command Pier runs when Pi has changed files (see [Projects](projects.md#check-after-changes));
- whether to trust its `.pi` files;
- **Remove from Pier**, which deletes no file.

**Every project** sets what Pi is told everywhere. The details are in [Projects](projects.md).

None of this is in `settings.json`. The name, icon, colour and check are in `projects.json`. The instructions are files that Pi reads.

## Models

![The Models page: the model and thinking of new conversations, the roles with their fallback models, and the providers with their state](images/settings-models-roles.jpg)

This page sets which model Pi uses and who pays for it. The details are in [Models and agents](models-and-agents.md).

| Setting | Default | What it does | Where it is kept |
|---|---|---|---|
| **Model** | **Pi chooses** | The model new conversations start with. | Pi's `settings.json`: `defaultProvider`, `defaultModel` |
| **Thinking** | **Pi's default** | The thinking level new conversations start with. | Pi's `settings.json`: `defaultThinkingLevel` |
| **Orchestrator** | Not set | The models of the **Auto** choice, in order, up to 4. | `roles.json` |
| **Vision** | Same as the orchestrator | Used by **Auto** for a message with an image. | `roles.json` |
| **Scout**, **Planner**, **Worker**, **Reviewer** | **Same as the conversation** | The models of the agents Pi calls, up to 4 each. | `roles.json` |
| **Providers and accounts** | None | Your keys, sign-ins and servers. **Add a provider** adds one. | Pi's `auth.json` and `models.json` |

Pi reads keys when a conversation starts. Open conversations keep what they had; new ones use the change.

## Add-ons

Three tabs: **Skills**, **MCP servers** and **Packages**. Each lists what is installed, for all projects or for one, and finds more in **Discover**. See [Add-ons](add-ons.md). Everything here is kept in Pi's own files, not in `settings.json`.

## Accounts

Your accounts on GitHub, GitLab and Forgejo (Codeberg, Gitea), which Pi and Pier use for git. See [Sign in](git.md#sign-in-to-github-gitlab-or-forgejo). The code hosts' own tools (`gh`, `glab`, `tea`) keep the accounts. Pier never sees your password or token.

## Spending

What Pi's conversations cost, over **7 days**, **30 days** or **12 months**: by day, by project, by model and by conversation. See [See where it goes](models-and-agents.md#see-where-it-goes).

Under **Limits**:

| Setting | Choices | Default | What it does | Key in the file |
|---|---|---|---|---|
| **Ask when a conversation has cost** | **$0.10** to **$50**, **No limit**, or your own | No limit | At this amount, Pi waits for your answer before it goes on. It applies at once. See [Set a limit](models-and-agents.md#set-a-limit). | `conversationLimit` (dollars, `0` for none) |
| **Ask when a day has cost** | **$0.10** to **$50**, **No limit**, or your own | No limit | The same, for all your conversations of the day. | `dayLimit` (dollars, `0` for none) |

## System

### Health

**Health** has no setting. It checks what Pier needs. See [Troubleshooting](troubleshooting.md#health).

### Updates

| Setting | Choices | Default | What it does | Key in the file |
|---|---|---|---|---|
| **Check for updates** | **Never**, **Daily**, **Weekly** | Weekly | When Pier starts, it looks whether something has a newer version. It only looks: you choose what to update. | `updateCheck` |

The page says when Pier last looked: **Last checked …** or **Never checked**. **Check now** looks at once. **Update** on a line updates that part. **Update all** updates everything that has a newer version.

| Line | What **Update** does | When it applies |
|---|---|---|
| **Pier**, installed | Downloads the new version from GitHub. The line names it, such as "0.2.0 available". | After **Relaunch Pier** |
| **Pier**, built from its source | Gets the new source code and builds Pier. It takes a few minutes. The line counts what is new, such as "3 new commits". | After **Relaunch Pier** |
| **Pi** | Runs `pi update --self`. | In new conversations: open ones keep the Pi they started with |
| **Browser engine · WebView2** | Nothing: Windows keeps it up to date (**By Windows**). | |
| **Browser server · Playwright MCP** | Downloads the newer version of the program Pi drives the browser with. | In new conversations |
| **Packages** | Runs `pi update --extensions`, for the packages installed for all projects. A package installed with a version in its name, such as `git:github.com/acme/tools@v5.4.0`, stays at that one: the line says **Fixed version**. To change it, install it again with another version. | In new conversations |

When something goes wrong here, see [Updates](troubleshooting.md#updates).

### Diagnostics

| Setting | Choices | Default | What it does | Key in the file |
|---|---|---|---|---|
| **Logs** | **Errors**, **Normal**, **Everything** | Normal | How much Pier writes down. See [Logs](data-and-privacy.md#logs). | `logLevel` |
| **Keep log files for** | 1 day, 7 days, 30 days | 7 days | Older log files are deleted when Pier starts. | `logDays` |
| **Frame meter** | On, off | Off | Shows, at the top right of the window, the time to draw a frame, the time since the one before (each with the worst of the last second), and the frames a second. | `frameMeter` |

Below them is the live log, with **Copy a bug report** and **Open the logs folder**. See [Diagnostics](troubleshooting.md#diagnostics).

### Advanced

| Setting | Choices | Default | What it does | Key in the file |
|---|---|---|---|---|
| **Renderer** | **DirectX 12**, **OpenGL** | DirectX 12 | What draws the window. A change applies at the next start. OpenGL uses less memory but froze one PC on resize. With OpenGL, **Sharp text** and **Material: Clear** do not work. | `renderer` |

If DirectX 12 does not start, Pier uses OpenGL by itself for that session.

## The settings file

The file is `%APPDATA%\pier\settings.json`. Pier creates it at the first change. You can edit it by hand while Pier is closed.

- A key that is missing takes its default.
- A key Pier does not know is ignored.
- The file must be in UTF-8. A byte order mark at its start is fine.
- Pier writes only the keys that changed, so two Pier windows do not undo each other's settings.
- To go back to every default, close Pier and delete the file.

All the keys, with the default values:

```json
{
  "look": "pier",
  "theme": "system",
  "textSize": 100,
  "subpixelText": true,
  "corners": "square",
  "translucentTips": false,
  "peekColumn": false,
  "motion": "system",
  "foldRuns": true,
  "wrapFiles": true,
  "sendWithCtrlEnter": false,
  "flashWhenDone": true,
  "flashWhenApproval": true,
  "keepAwake": true,
  "denyAfterSecs": 0,
  "hideSecrets": true,
  "restorePointsDays": 30,
  "renderer": "wgpu",
  "accent": null,
  "accentFromPicture": false,
  "gradient": "aurora",
  "gradientIntensity": 21,
  "gradientColors": null,
  "dither": true,
  "gradientDrift": true,
  "backdrop": "gradient",
  "backdropImage": null,
  "material": "solid",
  "opacity": 80,
  "gradientAround": true,
  "uiFont": "Segoe UI",
  "codeFont": "JetBrains Mono",
  "logLevel": "normal",
  "logDays": 7,
  "frameMeter": false,
  "updateCheck": "week"
}
```

The words each key takes:

| Key | Values |
|---|---|
| `look` | `pier`, `graphite`, `paper`, `midnight`, `nord`, `catppuccin`, `gruvbox`, `tokyoNight`, `rosePine`, `everforest`, `solarized`, `github`, `dracula`, `oneDark`, `kanagawa`, `ayu`, `monokai`, `flexoki` |
| `theme` | `system`, `dark`, `light` |
| `corners` | `square`, `slight`, `round` |
| `motion` | `system`, `on`, `off` |
| `renderer` | `wgpu` (DirectX 12), `openGl` |
| `accent` | `null`, or a colour: `[76, 141, 255]` |
| `gradient` | `off`, `aurora`, `mesh`, `linear`, `glow`, `dusk`, `horizon`, `halo`, `corners`, `dawn`, `prism`, `tide` |
| `gradientColors` | `null`, or two colours: `[[155, 123, 255], [76, 141, 255]]` |
| `backdrop` | `gradient`, `picture` |
| `backdropImage` | `null` for Windows' wallpaper, or the path of a picture |
| `material` | `solid`, `clear`. The older `mica`, `micaAlt` and `acrylic` are read as `solid`. |
| `logLevel` | `errors`, `normal`, `everything` |
| `updateCheck` | `never`, `day`, `week` |

The numbers (`textSize`, `denyAfterSecs`, `restorePointsDays`, `logDays`) may hold values the page does not offer.

**If the file is broken**, or if one key holds a value Pier does not know, the whole file is set aside. Pier starts with the defaults, copies the file to `settings.invalid.json` beside it and says so on the Settings page. Restore points are not cleaned during that session, because the number of days you chose is not known. The next change writes a new file.

**If another program holds the file**, Pier does not write over it. A change then shows "settings not saved: …". When this happens as Pier starts, that session uses the defaults, and restore points are not cleaned.
