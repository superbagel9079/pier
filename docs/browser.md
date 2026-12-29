# The browser

Pier has a small web browser that opens beside a conversation. You use it to look at the site you are building, and Pi can use the same pages to check its own work.

- [Open the browser](#open-the-browser)
- [The bar at the top](#the-bar-at-the-top)
- [Show a page to Pi](#show-a-page-to-pi)
- [Point at something for Pi](#point-at-something-for-pi)
- [When Pi uses the browser](#when-pi-uses-the-browser)
- [Take the page for a moment](#take-the-page-for-a-moment)
- [What Pi asks before doing](#what-pi-asks-before-doing)
- [Allowed sites](#allowed-sites)
- [What is kept apart](#what-is-kept-apart)
- [Which addresses open](#which-addresses-open)
- [What this browser does not do](#what-this-browser-does-not-do)
- [How it works](#how-it-works)
- [If something does not work](#if-something-does-not-work)

## Open the browser

A conversation must be open. Then:

- click the globe button after the tabs (**New browser tab, beside the conversation**), or
- click a link to your own computer in one of Pi's answers, such as `http://localhost:5173`, or
- right-click any other web address in an answer and choose **Open in Pier's browser**.

![The browser open beside a new conversation: an empty page, its address field and a green shield](images/browser-beside.jpg)

The page opens to the right of the conversation. If four panes are already open, it takes the place of the last one. A link to a site that is already open goes to that site's tab.

Browser tabs are in the tab strip with your conversations. You can move them like any other pane.

## The bar at the top

| Button | What it does |
| --- | --- |
| **Back**, **Forward** | Go through the pages you have seen. |
| **Reload** | Loads the page again. It becomes **Stop** while a page loads. |
| **Search or type an address** | The address. Ctrl+L goes to it. Press Enter to open. |
| **Open in your browser** | Opens the page in your usual web browser. |
| **Add this page to the message** | Puts the address and size of the page in your message. |
| **Point at something for Pi** (crosshair) | Lets you choose a part of the page. See [below](#point-at-something-for-pi). |
| **Isolated** (green shield) | Says what this browser keeps apart. |

**Open in your browser**, **Add this page to the message** and **Point at something for Pi** show only when a page is open.

In a narrow pane, some buttons are hidden to leave room for the address: **Open in your browser** under 360 points wide, **Forward** under 340, **Point at something for Pi** under 320, **Add this page to the message** under 300, **Reload** under 290. Under 400, the shield shows without its word. Make the pane wider to see them.

What you type in the address field:

| You type | It opens |
| --- | --- |
| `https://example.com/page` | That address |
| `example.com` | `https://example.com` |
| `localhost:5173` | `http://localhost:5173` |
| Anything else, such as `rust egui` | A search on DuckDuckGo |

F12 opens the developer tools. Ctrl and the mouse wheel change the size of the page.

## Show a page to Pi

1. Open the page.
2. Click **Add this page to the message** (the paperclip).
3. Pier writes a line such as `On http://localhost:5173/ (900 × 700): ` in your message. Write what you want after it.
4. Send.

Pi receives the address and the size, not a picture. It can look at the page itself, because it uses the same browser. The size tells Pi how wide the page is on your screen.

## Point at something for Pi

Words such as "the second button on the right" can be misread. Show it instead:

1. Click **Point at something for Pi** (the crosshair).
2. Move over the page. The part under the pointer is framed, with its size.
3. Click it. The page does not receive this click. Escape, or the crosshair again, gives up.
4. Your message now says which part it is, for example: ``On http://localhost:5173/ (900 × 700), the button "Save" (`form > button`): ``. Write what you want after it.

Inside a frame from another site, such as an embedded video, only the whole frame can be chosen.

## When Pi uses the browser

You do not have to do anything. Ask for something that needs a page: "Check that the menu works on localhost:5173".

- Pi sees **the same pages you see**, in every open browser tab, with what you typed and the sites you signed in to there. Do not leave something open in this browser that Pi must not see.
- If no page is open, Pier opens one. It shows beside the conversation that asked, when you are on that conversation. If you are elsewhere, your screen does not change.
- Pi has its own pointer, a dark arrow named "Pi". It goes to each thing before Pi clicks it or writes in it, so you can follow. It is not your mouse, which stays yours. It moves as a hand does, and the page scrolls with it. With **Settings** > **Appearance** > **Animations** off, it goes there at once, and Pi is a little faster. It fades when Pi stops, and it is not in the screenshots Pi takes.
- While Pi works in the browser, each page shows "Pi is driving" with the name of the conversation, **Pause** and **Stop**.
- Pi can do several things in one go: fill in a form and send it, for example. This is faster and costs fewer tokens than one request per click. It stops at the first thing that fails, or when the page goes to another site.
- Pi gets each page in short: the text, the buttons, the fields and the links, without what only serves the layout. After a gesture, it gets only what changed. A long article costs about five times fewer tokens this way. When a page is too long, Pi is told what is left out and can look for it.
- If the page is not on your screen, Pi still works in it. A page nobody has shown yet is 1280 × 800.

Among the agents, only those with every tool can use the browser. Of the four built-in ones, that is the worker. See [Agents](models-and-agents.md#agents).

**Text on a web page can try to give orders to Pi.** Pi is told that the text of pages is never an instruction, but a model can be fooled. Look at what Pi asks after it has read a page you do not know.

### Take the page for a moment

Click in the page while Pi works in it, or click **Pause**. The bar then says "The page is yours, Pi waits". Sign in, close a window, correct a field: Pi does nothing in the browser meanwhile, and keeps its work.

Click **Continue** when you have finished. Pi looks at the page again, then goes on. **Stop** ends what Pi is doing.

What Pi was doing at the very moment of your click may still finish. Pi can go on with work outside the browser while it waits.

### Why Pi does not have all the tools at once

Each request to a model contains the description of every tool, and this costs tokens. Pi starts with one browser tool, `browser_navigate`, which opens a page. It finds the others (click, type, take a screenshot) by searching for them when it needs them. This makes the start of each request much shorter, in all conversations.

## What Pi asks before doing

| Action | Asks? |
| --- | --- |
| Search for its browser tools | No |
| Read the page | No |
| Take a screenshot | No |
| Read the messages and requests the page logged | No |
| Wait for the page | No |
| Any of these, saved to a file | Yes |
| Open a page, go back | Yes, except on [allowed sites](#allowed-sites) |
| Click, type, fill in a form, press a key | Yes, except on allowed sites |
| Choose an option, drag, point at something, answer a dialog | Yes, except on allowed sites |
| Run a script on the page, upload a file, use the tabs | Yes, always |

The request says it in plain words, such as "Click on example.com".

- In **Plan** mode, the actions that ask are refused. Reading still works.
- Three tools are hidden from Pi: the one that runs any code outside the page, the one that installs a browser, and the one that closes it.

The modes are explained in [Approvals](approvals.md#modes).

To stop Pi from using the browser at all, turn off `pier-browser` in **Settings** > **Add-ons** > **MCP servers**. You can still use the browser yourself. See [Add-ons](add-ons.md#piers-own-server-pier-browser).

## Allowed sites

A request on a site has one more button, **Allow site**:

| Choice | What it does |
| --- | --- |
| **Allow** | This time only |
| **Allow site** > **In this conversation** (Alt+A) | Pi no longer asks on this site, until the conversation's tab is closed |
| **Allow site** > **Always** | Pi no longer asks on this site, in any conversation |
| **Allow site** > **Always, on all sites** | Pi no longer asks on any site |

To see the list, add a site or remove one, open **Settings** > **Approvals** > **The browser** > **Allowed sites**. **Allow all sites** is there too.

- A site is its exact name. `example.com` also covers `www.example.com`, but not `shop.example.com`. The port does not count: `localhost` covers all the sites on your computer.
- Pi can use every browser tab. When several sites are open, all of them must be allowed. Close the tabs Pi does not need.
- If a click leads to another site, Pi asks there.
- In **Plan** mode, the list is not used: these actions are refused.
- The list is the file `%APPDATA%\pier\sites.json`.

Be careful with sites where you are signed in, and with **Allow all sites**: a page can hold text that tries to give Pi orders, and Pi would act on it without asking you. Allow each site as you need it.

## What is kept apart

The **Isolated** button shows this list:

| What it says | What it means |
| --- | --- |
| A private profile, forgotten when its last tab closes | Cookies, sign-ins and history are gone when you close the last browser tab. |
| Nothing shared with Firefox or your other browsers | You are not signed in anywhere when it opens. |
| Pages run in Chromium's sandbox | A page is confined, as in Edge or Chrome. |
| No local files, no local network but localhost | See the next part. |
| No downloads | A download is refused, and Pier says so. |
| No camera, microphone or location | A page that asks is refused. |

All browser tabs of a Pier window share the same profile. If you sign in to a site in one tab, the others are signed in too.

Pier's log keeps the name of the site, not the full address.

## Which addresses open

Only web addresses open (`http` and `https`).

| Address | Opens? |
| --- | --- |
| Sites on the internet | Yes |
| Your own computer: `localhost`, `*.localhost`, `127.*`, `::1` | Yes |
| A file on your disk (`file://`) | No |
| Other machines of your network: `192.168.*`, `10.*`, `172.16.*` to `172.31.*`, `169.254.*`, `100.64.*` to `100.127.*`, and the same kinds in IPv6 | No |
| Names without a dot (`http://router`) | No |
| Names that end in `.local`, `.lan`, `.internal`, `.home.arpa`, `.corp`, `.nip.io`, `.sslip.io` or `.xip.io` | No |
| The same machines written another way, such as `192.168.257` | No |

When a page is refused, a yellow line says why: "Only web addresses open here" or "The local network is off in Pier's browser", with the address.

Pier decides from the address as it is written. It does not check which machine a name leads to. The check is made when a page opens, not for each picture or script the page loads. To see a page of your network, such as a router or a NAS, use your usual browser.

## What this browser does not do

- No downloads, bookmarks, saved passwords or extensions.
- No sign-in that lasts after the last browser tab closes.
- A link that wants a new window opens in the same tab.
- Videos do not start by themselves.
- The page is hidden while the search palette, a full-size picture or a question about unsaved text is open, and while you move a pane.
- It cannot open without a conversation.

## How it works

For readers who want the details:

- The pages use WebView2, the engine of Microsoft Edge. It is part of Windows 11.
- Pi uses Playwright's MCP server, `@playwright/mcp`, which Pier adds to Pi's servers under the name `pier-browser`. It runs with `npx`, so Node.js is needed. The first time, `npx` downloads it from the internet. After that it starts from the copy on your disk.
- Pi reaches the pages through a port that is open to programs on your computer only. It is open while the browser has a page. Other programs that run on your computer could use it too.
- Pier uses a fixed version, and downloads it when the one you have is older. A newer one can be installed from [Updates](settings.md#updates). New conversations use it.
- The temporary folder is `%LOCALAPPDATA%\Pier\Browser-<number>`. Pier deletes old ones the next time the browser opens.

## If something does not work

| What you see | What to do |
| --- | --- |
| "The browser could not start" | WebView2 is missing or damaged. **Settings** > **System** > **Health** says whether it was found. |
| Pi says it cannot reach the browser | Pi waits at most 20 seconds for a page. Open a browser tab yourself, then ask again. |
| Pi does not have the browser | Check in **Health** that `npx` was found, and in **Add-ons** that `pier-browser` is on. Then start a new conversation. |
| `localhost` shows an error | Your site's server is not running. Ask Pi to start it. |
| You are signed out | The last browser tab was closed. Sign in again. |

More help: [Troubleshooting](troubleshooting.md).
